//! `check`, the offline publish gate, and `codegen`.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{bail, Result};
use colored::Colorize;
use rbx_assets::batching::FixedBatches;
use rbx_assets::codegen::{holds_local_ids, LocalIds};
use rbx_assets::kind::Kinds;
use rbx_assets::lock::LockStore;
use rbx_assets::plan::{self, Action, PlanCreator, PlanOptions, Target};
use rbx_assets::refresh::refresh;
use rbx_assets::ModerationState;
use rbx_core::generated::{compare, Drift};
use rbx_core::output::{OutputFormat, SCHEMA_VERSION};
use serde::Serialize;

use super::{client, load, render_modules, shown, store, today, who, write_modules, Modules};
use crate::{Global, TargetArg};

#[derive(Debug, Default, Serialize)]
struct Findings {
    schema_version: u32,
    /// Files with no id under this run's lock section.
    not_uploaded: Vec<String>,
    /// Files that cannot be sent as they are.
    blocked: Vec<String>,
    /// `(path, id, state)` of used entries not `Approved`.
    not_approved: Vec<(String, u64, String)>,
    /// Modules that differ from what the lock gives.
    stale_modules: Vec<String>,
    /// Modules, or scanned files, holding a local Studio id.
    local_ids: Vec<String>,
    /// Source ids the lock names and the config does not describe.
    dangling_sources: Vec<String>,
    /// Under `--live`, ids that could not be read: their entries stay as
    /// last recorded, so they show under `not_approved` too.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unreadable: Vec<(u64, String)>,
    /// `existing` ids written into modules. This tool did not upload them,
    /// so it takes them as approved by declaration and never reads them.
    declared: usize,
}

impl Findings {
    fn is_clean(&self) -> bool {
        self.not_uploaded.is_empty()
            && self.blocked.is_empty()
            && self.not_approved.is_empty()
            && self.stale_modules.is_empty()
            && self.local_ids.is_empty()
            && self.dangling_sources.is_empty()
    }
}

pub async fn check(g: &Global, format: OutputFormat, live: bool) -> Result<()> {
    let loaded = load(g)?;
    let resolved = who(g, &loaded)?;
    let label = resolved.label.as_str();
    let project = loaded.project()?;
    let store = store(&loaded);
    let mut unreadable = Vec::new();
    let lock = if live {
        // Only the contents the project uses: an orphan cannot block a
        // publish, and after an import there are hundreds.
        let used: BTreeSet<String> = project.index()?.into_keys().collect();
        let refreshed = refresh(&client(g)?, &store, label, Some(&used), &today()).await?;
        unreadable = refreshed.unreadable.into_iter().collect();
        refreshed.lock
    } else {
        store.load()?
    };

    let plan = plan::build(
        &project,
        &lock,
        &Kinds::builtin(),
        &loaded.naming()?,
        &FixedBatches,
        &PlanOptions {
            target: Target::Cloud,
            creator: PlanCreator {
                label: label.to_string(),
                kind: None,
            },
            uploader: None,
            policy: loaded.policy(None),
            only: vec![],
        },
    )?;

    let mut f = Findings {
        schema_version: SCHEMA_VERSION,
        unreadable,
        declared: loaded
            .config
            .inputs
            .values()
            .filter(|i| i.codegen.is_some())
            .map(|i| i.existing.len())
            .sum(),
        ..Findings::default()
    };
    for item in &plan.items {
        match &item.action {
            Action::Upload { .. } => f.not_uploaded.push(item.path().to_string()),
            Action::Blocked { why } => f.blocked.push(format!("{}: {why}", item.path())),
            Action::Rejected { id } => f.blocked.push(format!(
                "{}: asset {id} was rejected by moderation; replace the file, then `rbx-assets \
                 forget {}`",
                item.path(),
                item.hash
            )),
            Action::Unchanged { id, moderation } => {
                if moderation.as_ref() != Some(&ModerationState::Approved) {
                    let state = moderation
                        .as_ref()
                        .map(|m| m.to_string())
                        .unwrap_or_else(|| "unknown".into());
                    f.not_approved.push((item.path().to_string(), *id, state));
                }
            }
            Action::CopyLocal => {}
        }
    }

    let modules: Vec<_> = render_modules(&loaded, &project, &lock, label, None)?
        .into_iter()
        .map(|m| m.file)
        .collect();
    for module in &modules {
        if let Ok(text) = std::fs::read_to_string(&module.path) {
            if holds_local_ids(&text) {
                f.local_ids.push(shown(&loaded.root, &module.path));
            }
        }
        if compare(&module.content, &module.path)?.is_drift() {
            f.stale_modules.push(shown(&loaded.root, &module.path));
        }
    }
    if let Some(local) = &loaded.config.local {
        let roots: Vec<_> = local.scan.iter().map(|p| loaded.root.join(p)).collect();
        for hit in rbx_assets::scan::scan(&roots)? {
            let where_ = format!("{}:{}", shown(&loaded.root, &hit.path), hit.line);
            if !f.local_ids.iter().any(|m| where_.starts_with(m.as_str())) {
                f.local_ids.push(where_);
            }
        }
    }
    for entries in lock.creators.values() {
        for entry in entries.values() {
            if let Some(source) = &entry.source {
                if !loaded.config.sources.contains_key(source)
                    && !f.dangling_sources.contains(source)
                {
                    f.dangling_sources.push(source.clone());
                }
            }
        }
    }

    if format.is_json() {
        rbx_core::output::emit(&f)?;
    } else {
        report(&f);
    }
    if f.is_clean() {
        Ok(())
    } else {
        Err(Drift::new("rbx-assets check found something to act on (see above)").into())
    }
}

fn report(f: &Findings) {
    if f.declared > 0 {
        println!(
            "{} existing id(s) taken as approved: declared in `existing`, not uploaded here.",
            f.declared
        );
    }
    if f.is_clean() {
        println!(
            "{} every file is uploaded and approved, every module is current.",
            "✓".green()
        );
        return;
    }
    let list = |title: &str, items: Vec<String>| {
        if !items.is_empty() {
            println!("{} {title} ({}):", "✗".red(), items.len());
            for item in items.iter().take(20) {
                println!("    {item}");
            }
            if items.len() > 20 {
                println!("    ... and {} more", items.len() - 20);
            }
        }
    };
    list(
        "not uploaded: run `rbx-assets sync`",
        f.not_uploaded.clone(),
    );
    list("blocked", f.blocked.clone());
    list(
        "could not be read again, kept as last recorded",
        f.unreadable
            .iter()
            .map(|(id, why)| format!("{id}: {why}"))
            .collect(),
    );
    list(
        "not approved: run `rbx-assets moderation`, or `check --live`",
        f.not_approved
            .iter()
            .map(|(p, id, s)| format!("{p}  id {id}  {s}"))
            .collect(),
    );
    list(
        "stale modules: run `rbx-assets codegen`",
        f.stale_modules.clone(),
    );
    list(
        "local Studio ids present: run `rbx-assets sync` and regenerate",
        f.local_ids.clone(),
    );
    list(
        "lock entries naming a source rbxassets.toml does not describe: add its [sources] entry back",
        f.dangling_sources.clone(),
    );
}

pub fn codegen(
    g: &Global,
    format: OutputFormat,
    check: bool,
    target: TargetArg,
    content_dir: Option<&Path>,
) -> Result<()> {
    let loaded = load(g)?;
    let resolved = who(g, &loaded)?;
    let project = loaded.project()?;
    let lock = store(&loaded).load()?;
    let local = match target {
        TargetArg::Cloud => None,
        TargetArg::Local => {
            let settings = loaded.local()?;
            Some(LocalIds {
                content: super::content_dir(&loaded, settings, content_dir)?,
                project: settings.project.clone(),
            })
        }
    };
    if loaded.codegen_inputs().is_empty() {
        format.note("No input has a `codegen` table: nothing to write.");
        return Ok(());
    }
    if !check {
        write_modules(
            &loaded,
            &project,
            &lock,
            &resolved.label,
            local.as_ref(),
            format,
            Modules::All,
        )?;
        return Ok(());
    }
    let mut modules = Vec::new();
    let mut missing = Vec::new();
    for module in render_modules(&loaded, &project, &lock, &resolved.label, local.as_ref())? {
        modules.push(module.file);
        missing.extend(module.missing);
    }
    let mut stale = Vec::new();
    for module in &modules {
        if compare(&module.content, &module.path)?.is_drift() {
            stale.push(shown(&loaded.root, &module.path));
        }
    }
    #[derive(Serialize)]
    struct Doc<'a> {
        schema_version: u32,
        stale: &'a [String],
        not_uploaded: &'a [String],
    }
    if format.is_json() {
        rbx_core::output::emit(&Doc {
            schema_version: SCHEMA_VERSION,
            stale: &stale,
            not_uploaded: &missing,
        })?;
    } else {
        for module in &modules {
            let path = shown(&loaded.root, &module.path);
            if stale.contains(&path) {
                println!("{} {path}", "✗".red());
            } else {
                println!("{} {path}", "✓".green());
            }
        }
        if !missing.is_empty() {
            println!(
                "{} {} file(s) have no id yet: run `rbx-assets sync`",
                "✗".red(),
                missing.len()
            );
        }
    }
    if !stale.is_empty() || !missing.is_empty() {
        return Err(Drift::new(format!(
            "{} module(s) stale, {} file(s) without an id: run `rbx-assets codegen` after \
             `rbx-assets sync`",
            stale.len(),
            missing.len()
        ))
        .into());
    }
    if modules.is_empty() {
        bail!("no module to compare");
    }
    Ok(())
}
