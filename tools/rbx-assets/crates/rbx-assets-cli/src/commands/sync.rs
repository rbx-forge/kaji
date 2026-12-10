//! `sync`: build the plan, print it, ask, send, regenerate the modules.

use std::io::Read;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use colored::Colorize;
use rbx_assets::batching::FixedBatches;
use rbx_assets::codegen::LocalIds;
use rbx_assets::engine::Engine;
use rbx_assets::kind::Kinds;
use rbx_assets::plan::{self, Action, CreatorError, Plan, PlanCreator, PlanOptions, Target};
use rbx_assets::sync::{Event, Outcome, Report, Sync};
use rbx_core::output::{OutputFormat, SCHEMA_VERSION};
use serde::Serialize;

use super::{client, content_dir, load, lock_of, store, today, who, write_modules, Modules};
use crate::config::Loaded;
use crate::context::Resolved;
use crate::print;
use crate::Global;

#[derive(Debug)]
pub struct SyncArgs {
    pub dry_run: bool,
    pub batch: Option<usize>,
    pub only: Vec<String>,
    /// `--only-from`: files listing paths, `-` for stdin.
    pub only_from: Vec<PathBuf>,
    pub plan_out: Option<PathBuf>,
    pub plan: Option<PathBuf>,
    pub yes: bool,
    pub content_dir: Option<PathBuf>,
}

#[derive(Serialize)]
struct Document<'a> {
    schema_version: u32,
    dry_run: bool,
    plan: &'a Plan,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<&'a Report>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    modules: Vec<String>,
}

fn build_plan(
    loaded: &Loaded,
    resolved: &Resolved,
    args: &SyncArgs,
    target: Target,
) -> Result<Plan> {
    let project = loaded.project()?;
    let lock = lock_of(loaded)?;
    let options = PlanOptions {
        target,
        creator: PlanCreator {
            label: resolved.label.clone(),
            kind: match target {
                Target::Cloud => resolved.creator.map(|c| c.kind().to_string()),
                Target::Local => None,
            },
        },
        uploader: match target {
            Target::Cloud => resolved.creator,
            Target::Local => None,
        },
        policy: loaded.policy(args.batch),
        only: args.only.clone(),
    };
    plan::build(
        &project,
        &lock,
        &Kinds::builtin(),
        &loaded.naming()?,
        &FixedBatches,
        &options,
    )
    .map_err(|error| match error.downcast_ref::<CreatorError>() {
        Some(refused) => resolved.word(*refused),
        None => error,
    })
}

/// The paths of `--only-from`: one per line, blank lines and `#` comments
/// ignored. Written for a selection too long for the command line.
pub(crate) fn parse_path_list(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// `--only` and every `--only-from` file together, in that order and
/// without repeats. `-` reads stdin. An unreadable file stops the run; a
/// path that matches nothing is the plan's warning, as for `--only`.
fn selection(only: &[String], from: &[PathBuf]) -> Result<Vec<String>> {
    let mut all: Vec<String> = Vec::new();
    let mut add = |value: String| {
        if !all.contains(&value) {
            all.push(value);
        }
    };
    only.iter().cloned().for_each(&mut add);
    for file in from {
        let text = if file.as_os_str() == "-" {
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .context("reading the --only-from list from stdin")?;
            text
        } else {
            std::fs::read_to_string(file)
                .with_context(|| format!("reading --only-from {}", file.display()))?
        };
        parse_path_list(&text).into_iter().for_each(&mut add);
    }
    // An empty selection would mean every file, the opposite of what a list
    // that came out empty was written for.
    if all.is_empty() && !from.is_empty() {
        bail!(
            "--only-from lists no path (blank lines and `#` comments do not count), and an \
             empty selection would send every file"
        );
    }
    Ok(all)
}

pub async fn cloud(g: &Global, format: OutputFormat, mut args: SyncArgs) -> Result<()> {
    args.only = selection(&args.only, &args.only_from)?;
    let loaded = load(g)?;
    let resolved = who(g, &loaded)?;
    let plan = match &args.plan {
        Some(path) => {
            let plan = Plan::load(path)?;
            if plan.creator.label != resolved.label {
                bail!(
                    "{} was made for lock section `{}`, and this run writes `{}`",
                    path.display(),
                    plan.creator.label,
                    resolved.label
                );
            }
            plan
        }
        None => build_plan(&loaded, &resolved, &args, Target::Cloud)?,
    };
    if let Some(out) = &args.plan_out {
        std::fs::write(out, serde_json::to_string_pretty(&plan)? + "\n")
            .with_context(|| format!("writing {}", out.display()))?;
        eprintln!("plan saved to {}", out.display());
    }
    if !format.is_json() {
        print::plan(&plan, &resolved);
    }
    if args.dry_run {
        if format.is_json() {
            rbx_core::output::emit(&Document {
                schema_version: SCHEMA_VERSION,
                dry_run: true,
                plan: &plan,
                report: None,
                modules: vec![],
            })?;
        } else {
            println!(
                "\n{} nothing was sent. Without --dry-run, `sync` sends at most these uploads, \
                 in these batches, and asks first.",
                "Dry run:".bold()
            );
        }
        return Ok(());
    }

    rbx_assets::sync::verify(&plan, &loaded.root, &lock_of(&loaded)?)?;
    let project = loaded.project()?;
    let mut report = None;
    if plan.uploads() > 0 || !plan.pending().is_empty() {
        let creator = resolved.require()?;
        let client = client(g)?;
        if plan.uploads() > 0 && !args.yes {
            if !format.may_prompt() {
                bail!(
                    "refusing to upload without a confirmation: an uploaded asset cannot be \
                     deleted, and this run has nobody to ask (no terminal, or --json). Pass \
                     --yes, or --dry-run to see the plan."
                );
            }
            rbx_core::confirm::confirm_always(
                &format!(
                    "Upload at most {} file(s) for {creator}, in {} batch(es)?",
                    plan.uploads(),
                    plan.batches.len()
                ),
                false,
            )?;
        }
        let engine = Engine::new(client, creator);
        let kinds = Kinds::builtin();
        let naming = loaded.naming()?;
        let store = store(&loaded);
        let sync = Sync {
            root: &loaded.root,
            kinds: &kinds,
            naming: &naming,
            engine: &engine,
            store: &store,
            today: today(),
        };
        let mut observer = |event: Event<'_>| progress(format, event);
        let done = sync.run(&plan, &mut observer).await?;
        report = Some(done);
    }

    let outcome_ok = report.as_ref().is_none_or(|r| r.outcome == Outcome::Done);
    let mut modules = Vec::new();
    if outcome_ok {
        let lock = lock_of(&loaded)?;
        if plan
            .items
            .iter()
            .all(|i| !matches!(i.action, Action::Blocked { .. } | Action::Rejected { .. }))
        {
            // A narrowed run (--only, or a saved plan that may have been)
            // says nothing about the files outside it: it writes the modules
            // it can complete and names the others, instead of failing after
            // its uploads succeeded.
            let which = if args.only.is_empty() && args.plan.is_none() {
                Modules::All
            } else {
                Modules::Complete
            };
            modules = write_modules(
                &loaded,
                &project,
                &lock,
                &resolved.label,
                None,
                format,
                which,
            )?;
        }
    }
    if format.is_json() {
        rbx_core::output::emit(&Document {
            schema_version: SCHEMA_VERSION,
            dry_run: false,
            plan: &plan,
            report: report.as_ref(),
            modules,
        })?;
    }
    match report.map(|r| r.outcome) {
        None => {
            format.note("Nothing to upload: every file has an id.");
            Ok(())
        }
        Some(Outcome::Done) => {
            format.note(format!(
                "{} every batch sent and settled.",
                "Done:".green().bold()
            ));
            Ok(())
        }
        Some(Outcome::Rejected { id, hash, paths }) => bail!(
            "moderation rejected asset {id} ({}; hash {hash}). The API gives no reason. No \
             further batch was sent; the ids so far are in the lock. Replace the file, then \
             `rbx-assets forget {hash}` before the next sync.",
            paths.join(", ")
        ),
        Some(Outcome::TimedOut { pending }) => bail!(
            "{} asset(s) still in review after the wait: {}. They stay `Reviewing` in the \
             lock; the next sync reads them first.",
            pending.len(),
            pending
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Some(Outcome::CreateFailed {
            paths,
            error,
            unconfirmed,
        }) => {
            let what = if unconfirmed {
                "may have been uploaded"
            } else {
                "was refused"
            };
            bail!(
                "{} {what}; no further batch was sent. {error}",
                paths.join(", ")
            )
        }
    }
}

fn progress(format: OutputFormat, event: Event<'_>) {
    let line = match event {
        Event::Settling { count } => format!("Reading {count} pending entr(ies) first..."),
        Event::BatchStarted { number, of, size } => {
            format!("Batch {number}/{of}: {size} upload(s)")
        }
        Event::Created { item, id, state } => format!(
            "  {} {} -> {id} ({})",
            "uploaded".green(),
            item.path(),
            print::state(state)
        ),
        Event::CreateFailed { item, error } => {
            format!("  {} {}: {error}", "failed".red(), item.path())
        }
        Event::Skipped { item, id } => format!(
            "  {} {}: uploaded by another run meanwhile, as {id}",
            "skipped".yellow(),
            item.path()
        ),
        Event::Waiting { ids } => format!("  waiting for {ids} id(s) to be approved..."),
        Event::StateRead { id, state } => format!("  {id}: {}", print::state(Some(state))),
    };
    format.note(line);
}

pub fn local(g: &Global, format: OutputFormat, args: SyncArgs) -> Result<()> {
    if args.plan.is_some() || args.plan_out.is_some() {
        bail!("--plan and --plan-out are for the cloud target");
    }
    // The project's local folder is rewritten whole on each run, so a
    // narrowed run would delete every copy outside its selection. Copying is
    // cheap and sends nothing: a local run always covers everything.
    if !args.only.is_empty() || !args.only_from.is_empty() {
        bail!(
            "--only and --only-from do not apply to --target local: each local run copies every file \
             again, and nothing was copied"
        );
    }
    let loaded = load(g)?;
    let resolved = who(g, &loaded)?;
    let settings = loaded.local()?;
    let plan = build_plan(&loaded, &resolved, &args, Target::Local)?;
    if !format.is_json() {
        print::plan(&plan, &resolved);
    }
    if args.dry_run {
        if format.is_json() {
            rbx_core::output::emit(&Document {
                schema_version: SCHEMA_VERSION,
                dry_run: true,
                plan: &plan,
                report: None,
                modules: vec![],
            })?;
        } else {
            println!("\n{} nothing was copied.", "Dry run:".bold());
        }
        return Ok(());
    }
    let blocked = plan.blocked();
    if !blocked.is_empty() {
        bail!("{} file(s) are blocked; nothing was copied", blocked.len());
    }
    let content = content_dir(&loaded, settings, args.content_dir.as_deref())?;
    let kinds = Kinds::builtin();
    let mut copies = Vec::new();
    for item in plan.items.iter().filter(|i| i.action == Action::CopyLocal) {
        let kind = kinds.get(&item.kind)?;
        let bytes = std::fs::read(loaded.root.join(item.path()))?;
        let extension = std::path::Path::new(item.path())
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let prepared = kind.prepare(&extension, &bytes, &item.recipe)?;
        copies.push((
            format!("{}.{}", item.hash, prepared.extension),
            prepared.bytes,
        ));
    }
    let folder = rbx_assets::local::write_folder(&content, &settings.project, &copies)?;
    format.note(format!(
        "copied {} file(s) to {}",
        copies.len(),
        folder.display()
    ));

    let project = loaded.project()?;
    let lock = lock_of(&loaded)?;
    let ids = LocalIds {
        content,
        project: settings.project.clone(),
    };
    let modules = write_modules(
        &loaded,
        &project,
        &lock,
        &resolved.label,
        Some(&ids),
        format,
        Modules::All,
    )?;
    if format.is_json() {
        rbx_core::output::emit(&Document {
            schema_version: SCHEMA_VERSION,
            dry_run: false,
            plan: &plan,
            report: None,
            modules,
        })?;
    } else if !copies.is_empty() {
        eprintln!(
            "{} the modules now hold local Studio ids, valid on this machine only until \
             Studio updates. `rbx-assets check` refuses them: run `rbx-assets sync` and \
             `rbx-assets codegen` before publishing.",
            "note:".yellow()
        );
    }
    Ok(())
}
