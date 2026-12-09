//! One module per group of commands, and what they share.

mod check;
mod manage;
mod remote;
mod sync;

use std::path::Path;

use anyhow::{bail, Result};
use colored::Colorize;
use rbx_assets::codegen::{self, Codegen, LocalIds};
use rbx_assets::lock::{Lock, LockStore, TomlLockFile};
use rbx_assets::plan::Project;
use rbx_assets::AssetsClient;
use rbx_core::generated::GeneratedFile;
use rbx_core::output::{OutputFormat, SCHEMA_VERSION};
use serde::Serialize;

use crate::config::Loaded;
use crate::context::{self, Resolved, CREATOR_VAR};
use crate::{Cli, Command, Global, ImportCommand, TargetArg};

pub async fn run(cli: Cli) -> Result<()> {
    let format = OutputFormat::from_json_flag(cli.global.json);
    let g = &cli.global;
    let result = match cli.command {
        Command::Init { force } => manage::init(g, force),
        Command::Sync {
            dry_run,
            batch,
            only,
            only_from,
            plan_out,
            plan,
            yes,
            target,
            content_dir,
        } => {
            let args = sync::SyncArgs {
                dry_run,
                batch,
                only,
                only_from,
                plan_out,
                plan,
                yes,
                content_dir,
            };
            match target {
                TargetArg::Cloud => sync::cloud(g, format, args).await,
                TargetArg::Local => sync::local(g, format, args),
            }
        }
        Command::Check { live } => check::check(g, format, live).await,
        Command::Moderation => remote::moderation(g, format).await,
        Command::Rename { dry_run, yes } => remote::rename(g, format, dry_run, yes).await,
        Command::Import(ImportCommand::Asphalt { asphalt }) => {
            manage::import_asphalt(g, format, &asphalt)
        }
        Command::Codegen {
            check,
            target,
            content_dir,
        } => check::codegen(g, format, check, target, content_dir.as_deref()),
        Command::Forget { targets } => manage::forget(g, format, &targets),
        Command::Whois { ids, all, details } => remote::whois(g, format, ids, all, details).await,
    };
    if let Err(error) = &result {
        // A run that stops still writes its one document under --json, unless
        // the stop is a finding (`check` and friends) whose document is out.
        let finding = error.chain().any(|c| c.is::<rbx_core::generated::Drift>());
        if format.is_json() && !finding {
            rbx_core::output::emit(&Stopped {
                schema_version: SCHEMA_VERSION,
                error: format!("{error:#}"),
            })?;
        }
    }
    result
}

#[derive(Serialize)]
struct Stopped {
    schema_version: u32,
    error: String,
}

pub(crate) fn load(g: &Global) -> Result<Loaded> {
    Loaded::load(&g.config)
}

pub(crate) fn who(g: &Global, loaded: &Loaded) -> Result<Resolved> {
    let var = std::env::var(CREATOR_VAR).ok();
    context::resolve(
        g.env.as_deref(),
        &g.places,
        loaded.config.creator,
        var.as_deref(),
    )
}

pub(crate) fn store(loaded: &Loaded) -> TomlLockFile {
    TomlLockFile::new(loaded.lock_path()).with_header(crate::config::LOCK_HEADER)
}

/// Studio's content folder: `--content-dir`, else `[local] content_dir`,
/// else the Studio install's.
pub(crate) fn content_dir(
    loaded: &Loaded,
    settings: &crate::config::LocalConfig,
    flag: Option<&Path>,
) -> Result<std::path::PathBuf> {
    let explicit = flag.map(Path::to_path_buf).or_else(|| {
        (settings.content_dir != "auto").then(|| loaded.root.join(&settings.content_dir))
    });
    rbx_assets::local::content_dir(explicit.as_deref()).map_err(|e| {
        e.context(
            "finding Studio's content folder: name it with --content-dir or [local] content_dir",
        )
    })
}

pub(crate) fn client(g: &Global) -> Result<AssetsClient> {
    let key = rbx_core::api::require_api_key(g.api_key.as_deref())?;
    Ok(AssetsClient::new(key))
}

pub(crate) fn has_key(g: &Global) -> bool {
    rbx_core::api::present_api_key(g.api_key.as_deref()).is_some()
}

pub(crate) fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// The modules of every input with a `codegen` table, and the files without
/// an id.
pub(crate) fn render_modules(
    loaded: &Loaded,
    project: &Project,
    lock: &Lock,
    label: &str,
    local: Option<&LocalIds>,
) -> Result<Vec<Module>> {
    let mut modules = Vec::new();
    for (name, settings, generator) in loaded.codegen_inputs() {
        let Some(input) = project.inputs.iter().find(|i| i.name == name) else {
            continue;
        };
        let resolved = codegen::resolve(project, input, lock, label, local)?;
        let module = settings
            .output
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&name)
            .to_string();
        let text = generator.render(&module, &resolved.entries, &resolved.existing)?;
        modules.push(Module {
            file: GeneratedFile::new(loaded.root.join(&settings.output), text),
            missing: resolved.missing,
        });
    }
    Ok(modules)
}

/// One generated module, and the files of its input with no id yet.
pub(crate) struct Module {
    pub file: GeneratedFile,
    pub missing: Vec<String>,
}

/// Which modules a write covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Modules {
    /// Every module; refused while any file has no id.
    All,
    /// The modules whose files all have an id; the others are left as they
    /// are and named. For a narrowed sync, whose selection says nothing
    /// about the files outside it.
    Complete,
}

/// Write the modules; refuse while a file has no id, unless `which` is
/// `Complete`.
pub(crate) fn write_modules(
    loaded: &Loaded,
    project: &Project,
    lock: &Lock,
    label: &str,
    local: Option<&LocalIds>,
    format: OutputFormat,
    which: Modules,
) -> Result<Vec<String>> {
    let mut files = Vec::new();
    let mut missing = Vec::new();
    for module in render_modules(loaded, project, lock, label, local)? {
        if module.missing.is_empty() {
            files.push(module.file);
        } else if which == Modules::Complete {
            format.note(format!(
                "{} {} not written: {} of its file(s) have no id yet",
                "note:".yellow(),
                shown(&loaded.root, &module.file.path),
                module.missing.len()
            ));
        } else {
            missing.extend(module.missing);
        }
    }
    if !missing.is_empty() {
        bail!(
            "{} file(s) have no id yet, so the modules were not written: {}{}. Run \
             `rbx-assets sync` first.",
            missing.len(),
            missing
                .iter()
                .take(10)
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
            if missing.len() > 10 { ", ..." } else { "" }
        );
    }
    let mut written = Vec::new();
    for file in files {
        let current = std::fs::read_to_string(&file.path).ok();
        if current.as_deref() != Some(file.content.as_str()) {
            file.write()?;
            format.note(format!("wrote {}", shown(&loaded.root, &file.path)));
        }
        written.push(shown(&loaded.root, &file.path));
    }
    Ok(written)
}

pub(crate) fn lock_of(loaded: &Loaded) -> Result<Lock> {
    store(loaded).load()
}

/// Relative display of a path under the root.
pub(crate) fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/")
}
