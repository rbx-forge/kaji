//! Roblox Studio's local fast flags and beta features, set from a project
//! file.
//!
//! A project declares in `rbxflags.toml` the flags and the beta features it
//! needs, each with a reason. This crate compares that with the machine and
//! writes the difference:
//!
//! - **Flags** go to `%LOCALAPPDATA%\Roblox\ClientSettings\ClientAppSettings.json`,
//!   the file Studio reads at start. No Studio update removes it, and when a
//!   legacy copy is left in a Studio version folder, this one wins and the
//!   legacy one is ignored entirely (both measured on Studio 0.750). Values
//!   are written as native JSON types, measured to work in Studio.
//! - **Betas** go to the registry, `HKCU\Software\Roblox\RobloxStudio`, value
//!   `BetaFeatureInformation`, through a byte-exact `QVariant` codec
//!   ([`qvariant`]).
//!
//! Only Studio is in scope: the Roblox Player was not measured, so nothing
//! here claims any effect on it.
//!
//! The flags file is shared by every project on the machine, so a ledger in
//! the state folder ([`ledger`]) records what rbx-flags wrote: keys it did
//! not write are kept and listed, keys it wrote for a project that no longer
//! declares them are put back.
//!
//! The crate has no command-line or network code. The machine sits behind
//! [`machine::Machine`], implemented for Windows; elsewhere
//! [`machine::this_machine`] answers [`Error::Unsupported`].

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value as Json;

pub mod betas;
pub mod config;
pub mod files;
pub mod flag;
pub mod ledger;
pub mod machine;
pub mod names;
pub mod plan;
pub mod qvariant;
pub mod served;
pub mod time;
#[cfg(windows)]
mod windows;

pub use config::{Project, CONFIG_FILE, TEMPLATE};
pub use machine::{this_machine, Machine};
pub use plan::{execute, plan_apply, plan_reset, Done, Options, Plan, Snapshot, Stopped};

/// The result of everything in this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong, worded for the person who has to fix it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The project file, or a flag name, value or beta id in it.
    #[error("{0}")]
    Config(String),
    /// Studio's flags file.
    #[error("{0}")]
    Settings(String),
    /// Studio's beta features in the registry.
    #[error("Studio's beta features: {0}")]
    Betas(String),
    /// rbx-flags' own state folder.
    #[error("{0}")]
    State(String),
    /// The registry or the process list.
    #[error("{0}")]
    System(String),
    /// The served settings document.
    #[error("{0}")]
    Served(String),
    /// Roblox Studio runs and a beta feature has to change: the run is
    /// refused, since Studio may write the betas back when it exits.
    #[error(
        "Roblox Studio is running and a beta feature has to change. Studio may write the betas \
         back when it exits (not measured), so they are not written while it runs"
    )]
    StudioRunning,
    /// A flag or a beta rbx-flags wrote was changed by hand since: the run is
    /// refused and the value left as it is.
    #[error("a flag or a beta rbx-flags wrote was changed by hand since, and was left as it is")]
    HandEdited,
    /// The flags file or the beta value changed between reading and
    /// writing: it was not written over.
    #[error("{0} changed while rbx-flags was working, so it was not written over")]
    ChangedMeanwhile(String),
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(
        "rbx-flags runs on Windows only for now: where Studio keeps its flags and betas on \
         macOS was not measured"
    )]
    Unsupported,
}

impl From<plan::Why> for Error {
    fn from(why: plan::Why) -> Self {
        match why {
            plan::Why::StudioRunning => Error::StudioRunning,
            plan::Why::ChangedByHand => Error::HandEdited,
        }
    }
}

impl Error {
    pub fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

/// Warnings about the project file itself, which never stop a run.
pub fn project_warnings(project: &Project) -> Vec<String> {
    project
        .flags
        .iter()
        .filter(|f| f.name.scope() == flag::Scope::Synchronized)
        .map(|f| {
            format!(
                "{} is synchronized from the game server: a local value is likely ignored",
                f.name
            )
        })
        .collect()
}

/// One key of the flags file, as `show` lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShownFlag {
    pub name: String,
    pub value: Json,
    pub owner: plan::Owner,
    /// Declared in the project file; `None` when no project file was read.
    pub declared: Option<bool>,
}

/// One beta, as `show --betas` lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShownBeta {
    pub id: String,
    pub enabled: bool,
    /// rbx-flags changed it, and it is still as it left it.
    pub owned: bool,
    pub declared: Option<bool>,
}

/// The installed Studio, as `show` reports it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShownStudio {
    pub version: String,
    pub exe: PathBuf,
}

/// The machine as it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shown {
    /// The flags file, as resolved through Windows' known-folder API.
    pub file: PathBuf,
    pub file_exists: bool,
    pub read_by: &'static [&'static str],
    pub flags: Vec<ShownFlag>,
    /// Keys the flags file holds more than once; `flags` shows the last value.
    pub duplicate_keys: Vec<String>,
    pub legacy_files: Vec<PathBuf>,
    pub studio: Option<ShownStudio>,
    pub studio_running: bool,
    /// The ledger.
    pub state_file: PathBuf,
    /// Listed only when asked for.
    pub betas: Option<Vec<ShownBeta>>,
}

/// What `show` prints: the flags file's keys with who wrote each, the legacy
/// files, the installed Studio, and the betas when `with_betas`.
pub fn show(machine: &dyn Machine, project: Option<&Project>, with_betas: bool) -> Result<Shown> {
    let snap = Snapshot::read(machine)?;
    let flags =
        snap.settings
            .iter()
            .map(|(name, value)| {
                let intact =
                    snap.ledger.flags.get(name).is_some_and(|o| {
                        flag::same_json(name, &ledger::toml_to_json(&o.value), value)
                    });
                ShownFlag {
                    name: name.clone(),
                    value: value.clone(),
                    owner: if intact {
                        plan::Owner::RbxFlags
                    } else {
                        plan::Owner::Foreign
                    },
                    declared: project.map(|p| p.flag(name).is_some()),
                }
            })
            .collect();
    let betas = if with_betas {
        match &snap.betas {
            plan::BetasRead::Read(betas) => Some(
                betas
                    .list()
                    .into_iter()
                    .map(|(id, enabled)| ShownBeta {
                        owned: snap
                            .ledger
                            .betas
                            .get(&id)
                            .is_some_and(|o| o.enabled == enabled),
                        declared: project.map(|p| p.beta(&id).is_some()),
                        id,
                        enabled,
                    })
                    .collect(),
            ),
            plan::BetasRead::Absent => Some(Vec::new()),
            plan::BetasRead::Unreadable(why) => return Err(Error::Betas(why.clone())),
        }
    } else {
        None
    };
    Ok(Shown {
        file_exists: snap.settings_bytes.is_some(),
        file: snap.paths.settings_file.clone(),
        read_by: plan::READ_BY,
        flags,
        duplicate_keys: snap.duplicate_keys.clone(),
        legacy_files: snap.legacy_files.clone(),
        studio: machine.studio()?.map(|s| ShownStudio {
            version: s.version,
            exe: s.exe,
        }),
        studio_running: snap.studio_running,
        state_file: snap.paths.ledger(),
        betas,
    })
}

/// Checks the project's flag names against the installed Studio
/// ([`names`]). `None` when no Studio is recorded as installed.
pub fn check_names(machine: &dyn Machine, project: &Project) -> Result<Option<names::NameCheck>> {
    let Some(install) = machine.studio()? else {
        return Ok(None);
    };
    let wanted: Vec<flag::FlagName> = project.flags.iter().map(|f| f.name.clone()).collect();
    if wanted.is_empty() {
        return Ok(Some(names::NameCheck {
            version: install.version,
            unknown: Vec::new(),
        }));
    }
    names::check(&wanted, &install, &machine.paths().names_cache()).map(Some)
}
