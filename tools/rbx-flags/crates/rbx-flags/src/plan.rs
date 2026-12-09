//! What `apply`, `check` and `reset` do, worked out before anything is
//! written.
//!
//! [`Snapshot::read`] reads the machine once. [`plan_apply`] and
//! [`plan_reset`] turn it into a [`Plan`]: one row per flag and per beta with
//! the value before and after and why, the legacy files found, what is
//! skipped, and whether the run is refused. A dry run prints the plan; a run
//! hands it to [`execute`], which writes exactly what the plan says.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value as Json;

use crate::betas::Betas;
use crate::config::{Beta, Flag, Foreign, Legacy, Project, StudioRunning};
use crate::files::{self, Settings};
use crate::flag::{same_json, FlagValue};
use crate::ledger::{self, json_to_toml, toml_to_json, Ledger, OwnedBeta, OwnedFlag, Pending};
use crate::machine::{self, Machine, Paths, BETA_VALUE, STUDIO_KEY};
use crate::time::Utc;
use crate::Error;

/// The apps that read the file rbx-flags writes, as far as was measured.
/// The Roblox Player was not measured, so it is not listed and no claim is
/// made about it.
pub const READ_BY: &[&str] = &["Roblox Studio"];

/// The beta value as read.
#[derive(Debug, Clone)]
pub enum BetasRead {
    /// Studio has not written it yet.
    Absent,
    Read(Betas),
    /// Read but not understood: refused only when a beta has to change.
    Unreadable(String),
}

/// The machine's state, read once.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub paths: Paths,
    /// The flags file's bytes, `None` when it does not exist.
    pub settings_bytes: Option<Vec<u8>>,
    pub settings: Settings,
    /// How the flags file is laid out, kept when it is written.
    pub settings_layout: files::Layout,
    /// Keys the flags file holds more than once.
    pub duplicate_keys: Vec<String>,
    pub legacy_files: Vec<PathBuf>,
    pub betas: BetasRead,
    /// The ledger, a write the last run did not finish settled.
    pub ledger: Ledger,
    /// The ledger held a write the last run did not finish: this read
    /// settled it and saved the settled ledger.
    pub settled_on_read: bool,
    pub studio_running: bool,
}

impl Snapshot {
    pub fn read(machine: &dyn Machine) -> Result<Self, Error> {
        let paths = machine.paths().clone();
        let settings_bytes = match std::fs::read(&paths.settings_file) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(Error::io(&paths.settings_file, e)),
        };
        let file = match &settings_bytes {
            None => files::SettingsFile::default(),
            Some(bytes) => files::parse_settings(bytes).map_err(|why| {
                Error::Settings(format!("{}: {why}", paths.settings_file.display()))
            })?,
        };
        let beta_value = machine.read_betas()?;
        let mut ledger = Ledger::load(&paths.ledger())?;
        // Any read decides an unfinished write from what it finds, and
        // saves the answer, so it holds whatever the file does next.
        let settled_on_read = ledger.settle(settings_bytes.as_deref(), beta_value.as_deref());
        if settled_on_read {
            ledger.save(&paths.ledger())?;
        }
        let betas = match beta_value {
            None => BetasRead::Absent,
            Some(raw) => match Betas::from_registry(&raw) {
                Ok(betas) => BetasRead::Read(betas),
                Err(e) => BetasRead::Unreadable(e.to_string()),
            },
        };
        Ok(Self {
            legacy_files: machine::legacy_files(&paths.versions_dir),
            ledger,
            settled_on_read,
            studio_running: machine.studio_running()?,
            settings_bytes,
            settings: file.keys,
            settings_layout: file.layout,
            duplicate_keys: file.duplicates,
            betas,
            paths,
        })
    }
}

/// Choices made for one run, on top of the project's policy.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Overwrite a key or a beta changed by hand since rbx-flags wrote it.
    pub force: bool,
    /// Replaces the project's `studio_running` policy for this run.
    pub studio_running: Option<StudioRunning>,
}

/// Who wrote a value found on the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Owner {
    /// rbx-flags, and it is still the value it wrote.
    RbxFlags,
    /// Someone else: by hand, another tool, Studio's own editor, or a value
    /// rbx-flags wrote and someone changed since.
    Foreign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Already as declared.
    Unchanged,
    /// Written to the declared value.
    Set,
    /// Deleted from the file.
    Remove,
    /// Put back to the value it had before rbx-flags wrote it.
    Restore,
    /// Forgotten by the ledger, left as it is: it was changed by hand or
    /// disappeared since rbx-flags wrote it, and the project no longer
    /// declares it.
    Release,
    /// Declared, but changed by hand since rbx-flags wrote it: left as it is,
    /// and the run is refused, unless [`Options::force`] is set.
    Conflict,
    /// A foreign key, left as it is (`foreign = "keep"`).
    Keep,
    /// A beta that had to change, not written because Studio runs
    /// (`studio_running = "skip-betas"`).
    Skipped,
}

impl Action {
    /// Whether the row means the machine differs from what the project wants.
    pub fn is_drift(self) -> bool {
        matches!(
            self,
            Action::Set | Action::Remove | Action::Restore | Action::Conflict | Action::Skipped
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlagRow {
    pub name: String,
    /// The value in the file now, `None` when absent.
    pub before: Option<Json>,
    /// The value after the run, `None` when absent.
    pub after: Option<Json>,
    pub action: Action,
    /// Declared in the project file.
    pub declared: bool,
    /// Who wrote the value in the file now, `None` when absent.
    pub owner: Option<Owner>,
    /// The project's reason, for a declared flag.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BetaRow {
    pub id: String,
    pub before: Option<bool>,
    pub after: Option<bool>,
    pub action: Action,
    pub declared: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LegacyRow {
    pub path: PathBuf,
    pub action: Legacy,
}

/// Why a run is refused or a change skipped. [`Error`] has the same cases,
/// `Error::from(why)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    StudioRunning,
    ChangedByHand,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skipped {
    pub what: String,
    pub why: Why,
}

/// A file's bytes, `None` when it does not exist.
type FileBytes = Option<Vec<u8>>;

#[derive(Debug, Clone, Default)]
struct Writes {
    /// The flags file: its bytes as read, then the new ones (`None`: the
    /// file is deleted).
    settings: Option<(FileBytes, FileBytes)>,
    /// The ledger saved just before the flags file: the ownership before,
    /// and what it becomes once the file is written.
    ledger_intent: Option<Ledger>,
    /// The ledger once the flags are written.
    ledger_after_flags: Option<Ledger>,
    legacy_remove: Vec<PathBuf>,
    /// The beta value: as read, then the new one.
    betas: Option<(Vec<u8>, Vec<u8>)>,
    /// The ledger saved just before the beta value: the ownership before,
    /// and what it becomes once the value is written.
    ledger_beta_intent: Option<Ledger>,
    /// The ledger once everything is written.
    ledger: Option<Ledger>,
}

/// Everything a run will do, and why.
#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    /// The flags file.
    pub file: PathBuf,
    /// The apps that read it, as measured.
    pub read_by: &'static [&'static str],
    pub studio_running: bool,
    /// Legacy files, which never count as drift under `legacy = "report"`:
    /// Studio reads the flags file instead whenever it exists (measured).
    pub legacy_files: Vec<LegacyRow>,
    /// Keys the flags file holds more than once: a write keeps the last
    /// value only.
    pub duplicate_keys: Vec<String>,
    pub flags: Vec<FlagRow>,
    pub betas: Vec<BetaRow>,
    pub skipped: Vec<Skipped>,
    /// Set when the run writes nothing at all.
    pub refused: Option<Why>,
    /// A running Studio has to restart to read what is written.
    pub restart_needed: bool,
    /// The flags file is deleted: rbx-flags created it, and nothing is left
    /// in it.
    pub removes_file: bool,
    #[serde(skip)]
    writes: Writes,
}

impl Plan {
    /// Whether the machine differs from what the project wants.
    pub fn drift(&self) -> bool {
        self.legacy_files.iter().any(|r| r.action == Legacy::Remove)
            || self.flags.iter().any(|r| r.action.is_drift())
            || self.betas.iter().any(|r| r.action.is_drift())
    }

    /// Whether a run would write anything, the ledger included.
    pub fn writes_anything(&self) -> bool {
        let w = &self.writes;
        w.settings.is_some()
            || w.betas.is_some()
            || !w.legacy_remove.is_empty()
            || w.ledger.is_some()
            || w.ledger_after_flags.is_some()
    }
}

struct Wanted<'a> {
    flags: &'a [Flag],
    betas: &'a [Beta],
    /// `None`: foreign keys are not listed.
    foreign: Option<Foreign>,
    /// `None`: legacy files are not listed.
    legacy: Option<Legacy>,
    studio_running: StudioRunning,
}

/// The plan of `apply` for `project`.
pub fn plan_apply(
    project: &Project,
    snapshot: &Snapshot,
    options: Options,
    now: Utc,
) -> Result<Plan, Error> {
    plan(
        Wanted {
            flags: &project.flags,
            betas: &project.betas,
            foreign: Some(project.policy.foreign),
            legacy: Some(project.policy.legacy),
            studio_running: options
                .studio_running
                .unwrap_or(project.policy.studio_running),
        },
        snapshot,
        options.force,
        now,
    )
}

/// The plan of `reset`: every key and beta in the ledger put back as it was
/// before rbx-flags, with no project.
pub fn plan_reset(snapshot: &Snapshot, options: Options, now: Utc) -> Result<Plan, Error> {
    plan(
        Wanted {
            flags: &[],
            betas: &[],
            foreign: None,
            legacy: None,
            studio_running: options.studio_running.unwrap_or(StudioRunning::Refuse),
        },
        snapshot,
        options.force,
        now,
    )
}

fn flag_toml(value: &FlagValue) -> toml::Value {
    match value {
        FlagValue::Bool(b) => toml::Value::Boolean(*b),
        FlagValue::Int(i) => toml::Value::Integer(*i),
        FlagValue::String(s) => toml::Value::String(s.clone()),
    }
}

fn plan(wanted: Wanted<'_>, snap: &Snapshot, force: bool, now: Utc) -> Result<Plan, Error> {
    let current = &snap.settings;
    let mut next = current.clone();
    let mut ledger = snap.ledger.clone();
    let mut flags = Vec::new();
    let mut skipped = Vec::new();
    let mut conflict = false;
    let declared = |name: &str| wanted.flags.iter().any(|f| f.name.as_str() == name);

    for flag in wanted.flags {
        let name = flag.name.as_str();
        let found = current.get(name);
        let owned = snap.ledger.flags.get(name);
        let intact = match (owned, found) {
            (Some(o), Some(f)) => same_json(name, &toml_to_json(&o.value), f),
            _ => false,
        };
        let owner = found.map(|_| {
            if intact {
                Owner::RbxFlags
            } else {
                Owner::Foreign
            }
        });
        let row = |after: Option<Json>, action, owner| FlagRow {
            name: name.to_string(),
            before: found.cloned(),
            after,
            action,
            declared: true,
            owner,
            reason: Some(flag.reason.clone()),
        };

        if found.is_some_and(|f| flag.value.matches(f)) {
            // An owned key keeps its ownership, now of the declared value.
            if let Some(entry) = ledger.flags.get_mut(name) {
                entry.value = flag_toml(&flag.value);
            }
            let owner = if owned.is_some() {
                Some(Owner::RbxFlags)
            } else {
                Some(Owner::Foreign)
            };
            flags.push(row(found.cloned(), Action::Unchanged, owner));
            continue;
        }
        if owned.is_some() && !intact && !force {
            conflict = true;
            skipped.push(Skipped {
                what: format!("flag {name}"),
                why: Why::ChangedByHand,
            });
            flags.push(row(found.cloned(), Action::Conflict, owner));
            continue;
        }
        let before = match owned {
            Some(o) => o.before.clone(),
            None => match found {
                None => None,
                Some(f) => Some(json_to_toml(f).ok_or_else(|| {
                    Error::Settings(format!(
                        "{name} holds {f} in {}: rbx-flags only replaces a boolean, a number \
                         or a string",
                        snap.paths.settings_file.display()
                    ))
                })?),
            },
        };
        let value = flag.value.to_json();
        next.insert(name.to_string(), value.clone());
        ledger.flags.insert(
            name.to_string(),
            OwnedFlag {
                value: flag_toml(&flag.value),
                before,
            },
        );
        flags.push(row(Some(value), Action::Set, owner));
    }

    for (name, owned) in &snap.ledger.flags {
        if declared(name) {
            continue;
        }
        let found = current.get(name);
        let intact = found.is_some_and(|f| same_json(name, &toml_to_json(&owned.value), f));
        let target = owned.before.as_ref().map(toml_to_json);
        ledger.flags.remove(name);
        let row = |after: Option<Json>, action| FlagRow {
            name: name.clone(),
            before: found.cloned(),
            after,
            action,
            declared: false,
            owner: found.map(|_| {
                if intact {
                    Owner::RbxFlags
                } else {
                    Owner::Foreign
                }
            }),
            reason: None,
        };
        let already = match (found, &target) {
            (None, None) => true,
            (Some(f), Some(t)) => same_json(name, f, t),
            _ => false,
        };
        if already || (!intact && !force) {
            flags.push(row(found.cloned(), Action::Release));
            continue;
        }
        match target {
            Some(t) => {
                next.insert(name.clone(), t.clone());
                flags.push(row(Some(t), Action::Restore));
            }
            None => {
                next.shift_remove(name);
                flags.push(row(None, Action::Remove));
            }
        }
    }

    if let Some(foreign) = wanted.foreign {
        for (name, value) in current {
            if declared(name) || snap.ledger.flags.contains_key(name) {
                continue;
            }
            let (after, action) = match foreign {
                Foreign::Keep => (Some(value.clone()), Action::Keep),
                Foreign::Remove => {
                    next.shift_remove(name);
                    (None, Action::Remove)
                }
            };
            flags.push(FlagRow {
                name: name.clone(),
                before: Some(value.clone()),
                after,
                action,
                declared: false,
                owner: Some(Owner::Foreign),
                reason: None,
            });
        }
    }
    flags.sort_by(|a, b| a.name.cmp(&b.name));

    let mut writes = Writes::default();
    // A file rbx-flags created goes away once nothing is left in it, so a
    // reset leaves the machine as it found it.
    let removes_file = next.is_empty() && snap.ledger.created_file && snap.settings_bytes.is_some();
    if removes_file || ledger.flags.is_empty() {
        // Deleted, or left holding only keys rbx-flags does not own: no
        // longer its file to delete.
        ledger.created_file = false;
    } else if snap.settings_bytes.is_none() && !next.is_empty() {
        ledger.created_file = true;
    }
    let mut ledger_after_flags = snap.ledger.clone();
    ledger_after_flags.flags = ledger.flags.clone();
    ledger_after_flags.created_file = ledger.created_file;
    if next != *current || removes_file {
        let new = (!removes_file).then(|| files::render_settings(&next, &snap.settings_layout));
        let mut intent = snap.ledger.clone();
        intent.pending_flags = Some(Pending {
            digest: new
                .as_deref()
                .map_or_else(|| ledger::ABSENT.to_string(), ledger::digest),
            owned: ledger.flags.clone(),
            created_file: Some(ledger.created_file),
        });
        writes.ledger_intent = Some(intent);
        writes.settings = Some((snap.settings_bytes.clone(), new));
    }

    // The betas.
    let mut betas = Vec::new();
    let mut beta_write = None;
    if !wanted.betas.is_empty() || !snap.ledger.betas.is_empty() {
        let read = match &snap.betas {
            BetasRead::Read(b) => b,
            BetasRead::Absent => {
                return Err(Error::Betas(format!(
                    "HKCU\\{STUDIO_KEY} has no {BETA_VALUE}: open Studio once and look at File \
                     > Beta Features, so Studio writes it"
                )))
            }
            BetasRead::Unreadable(why) => return Err(Error::Betas(why.clone())),
        };
        let mut next_betas = read.clone();
        let iso = now.iso();
        for beta in wanted.betas {
            let current = read
                .enabled(&beta.id)
                .ok_or_else(|| read.unknown(&beta.id))?;
            let owned = snap.ledger.betas.get(&beta.id);
            let row = |after, action| BetaRow {
                id: beta.id.clone(),
                before: Some(current),
                after: Some(after),
                action,
                declared: true,
                reason: Some(beta.reason.clone()),
            };
            if current == beta.enabled {
                if let Some(entry) = ledger.betas.get_mut(&beta.id) {
                    entry.enabled = beta.enabled;
                }
                betas.push(row(current, Action::Unchanged));
                continue;
            }
            if owned.is_some_and(|o| o.enabled != current) && !force {
                conflict = true;
                skipped.push(Skipped {
                    what: format!("beta {}", beta.id),
                    why: Why::ChangedByHand,
                });
                betas.push(row(current, Action::Conflict));
                continue;
            }
            next_betas.set_enabled(&beta.id, beta.enabled, &iso)?;
            ledger.betas.insert(
                beta.id.clone(),
                OwnedBeta {
                    enabled: beta.enabled,
                    before: owned.map_or(current, |o| o.before),
                },
            );
            betas.push(row(beta.enabled, Action::Set));
        }
        for (id, owned) in &snap.ledger.betas {
            if wanted.betas.iter().any(|b| &b.id == id) {
                continue;
            }
            ledger.betas.remove(id);
            let current = read.enabled(id);
            let row = |after, action| BetaRow {
                id: id.clone(),
                before: current,
                after,
                action,
                declared: false,
                reason: None,
            };
            match current {
                Some(c) if c != owned.before && (c == owned.enabled || force) => {
                    next_betas.set_enabled(id, owned.before, &iso)?;
                    betas.push(row(Some(owned.before), Action::Restore));
                }
                _ => betas.push(row(current, Action::Release)),
            }
        }
        let new_raw = next_betas.to_registry();
        if new_raw != read.raw() {
            beta_write = Some((read.raw().to_vec(), new_raw));
        }
    }

    let mut refused = None;
    if beta_write.is_some() && snap.studio_running {
        let changing: Vec<&mut BetaRow> = betas
            .iter_mut()
            .filter(|r| matches!(r.action, Action::Set | Action::Restore))
            .collect();
        match wanted.studio_running {
            StudioRunning::Refuse => {
                refused = Some(Why::StudioRunning);
                for row in changing {
                    skipped.push(Skipped {
                        what: format!("beta {}", row.id),
                        why: Why::StudioRunning,
                    });
                }
            }
            StudioRunning::SkipBetas => {
                for row in changing {
                    skipped.push(Skipped {
                        what: format!("beta {}", row.id),
                        why: Why::StudioRunning,
                    });
                    row.after = row.before;
                    row.action = Action::Skipped;
                }
                beta_write = None;
                ledger.betas = snap.ledger.betas.clone();
            }
        }
    }
    if conflict {
        refused = Some(Why::ChangedByHand);
    }

    let mut legacy_files = Vec::new();
    if let Some(policy) = wanted.legacy {
        for path in &snap.legacy_files {
            legacy_files.push(LegacyRow {
                path: path.clone(),
                action: policy,
            });
            if policy == Legacy::Remove {
                writes.legacy_remove.push(path.clone());
            }
        }
    }

    if let Some((_, new)) = &beta_write {
        let mut intent = ledger_after_flags.clone();
        intent.pending_betas = Some(Pending {
            digest: ledger::digest(new),
            owned: ledger.betas.clone(),
            created_file: None,
        });
        writes.ledger_beta_intent = Some(intent);
    }
    // After a write the intent on disk is cleared, changed or not.
    if ledger_after_flags != snap.ledger || writes.settings.is_some() {
        writes.ledger_after_flags = Some(ledger_after_flags);
    }
    if ledger != snap.ledger || beta_write.is_some() {
        writes.ledger = Some(ledger);
    }
    writes.betas = beta_write;

    let changes_machine =
        writes.settings.is_some() || writes.betas.is_some() || !writes.legacy_remove.is_empty();
    Ok(Plan {
        file: snap.paths.settings_file.clone(),
        read_by: READ_BY,
        studio_running: snap.studio_running,
        legacy_files,
        duplicate_keys: snap.duplicate_keys.clone(),
        flags,
        betas,
        skipped,
        refused,
        restart_needed: snap.studio_running && changes_machine && refused.is_none(),
        removes_file,
        writes,
    })
}

/// What a run wrote.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Done {
    pub wrote_flags: bool,
    pub wrote_betas: bool,
    pub removed_legacy: Vec<PathBuf>,
    /// The copies kept of what was replaced. A beta backup is a `.reg` file:
    /// `reg import <file>` puts the value back.
    pub backups: Vec<PathBuf>,
}

impl Done {
    /// Whether anything on the machine changed.
    pub fn wrote_anything(&self) -> bool {
        self.wrote_flags || self.wrote_betas || !self.removed_legacy.is_empty()
    }
}

/// A run that stopped on `error`, after writing what `done` says: the flags
/// may be written and the betas not, and `done.backups` lists the copies
/// kept so far.
#[derive(Debug, thiserror::Error)]
#[error("{error}")]
pub struct Stopped {
    pub done: Done,
    pub error: Error,
}

impl From<Stopped> for Error {
    /// Drops what was written: for callers that only need the reason.
    fn from(stopped: Stopped) -> Self {
        stopped.error
    }
}

/// Writes what `plan` says, in this order: the flags file (the ledger
/// recording the write before it, and settled after it), the legacy files,
/// the betas, then the ledger. A refused plan writes nothing. A file or a
/// value that changed since the plan was made stops the run before it is
/// written over. A run that stops part way says what it already wrote.
pub fn execute(plan: &Plan, machine: &dyn Machine, now: Utc) -> Result<Done, Stopped> {
    let mut done = Done::default();
    match write_plan(plan, machine, now, &mut done) {
        Ok(()) => Ok(done),
        Err(error) => Err(Stopped { done, error }),
    }
}

fn write_plan(plan: &Plan, machine: &dyn Machine, now: Utc, done: &mut Done) -> Result<(), Error> {
    if let Some(why) = plan.refused {
        return Err(why.into());
    }
    let w = &plan.writes;
    if w.betas.is_some() && machine.studio_running()? {
        return Err(Error::StudioRunning);
    }
    let paths = machine.paths();
    let stamp = now.stamp();

    if let Some((old, new)) = &w.settings {
        let file = &paths.settings_file;
        let found = match std::fs::read(file) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(Error::io(file, e)),
        };
        if found != *old {
            return Err(Error::ChangedMeanwhile(file.display().to_string()));
        }
        files::ensure_writable(file)?;
        if let Some(old) = old {
            let backup =
                files::back_up(&paths.backups(), "ClientAppSettings", "json", &stamp, old)?;
            done.backups.push(backup);
        }
        if let Some(intent) = &w.ledger_intent {
            intent.save(&paths.ledger())?;
        }
        match new {
            Some(new) => files::replace(file, new)?,
            None => std::fs::remove_file(file).map_err(|e| Error::io(file, e))?,
        }
        done.wrote_flags = true;
    }
    if let Some(ledger) = &w.ledger_after_flags {
        ledger.save(&paths.ledger())?;
    }

    for path in &w.legacy_remove {
        let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        let backup = files::back_up(
            &paths.backups(),
            "legacy-ClientAppSettings",
            "json",
            &stamp,
            &bytes,
        )?;
        done.backups.push(backup);
        std::fs::remove_file(path).map_err(|e| Error::io(path, e))?;
        done.removed_legacy.push(path.clone());
    }

    if let Some((old, new)) = &w.betas {
        if machine.studio_running()? {
            return Err(Error::StudioRunning);
        }
        if machine.read_betas()?.as_deref() != Some(old.as_slice()) {
            return Err(Error::ChangedMeanwhile(format!(
                "HKCU\\{STUDIO_KEY}\\{BETA_VALUE}"
            )));
        }
        let backup = files::back_up(
            &paths.backups(),
            "BetaFeatureInformation",
            "reg",
            &stamp,
            &machine::reg_file(STUDIO_KEY, BETA_VALUE, old),
        )?;
        done.backups.push(backup.clone());
        if let Some(intent) = &w.ledger_beta_intent {
            intent.save(&paths.ledger())?;
        }
        machine.write_betas(new)?;
        done.wrote_betas = true;
        // The write succeeded: the ledger records it before the value is
        // read back, so a mismatch leaves the betas owned (and `reset`
        // able to put them back), shown as changed since.
        if let Some(ledger) = &w.ledger {
            ledger.save(&paths.ledger())?;
        }
        if machine.read_betas()?.as_deref() != Some(new.as_slice()) {
            return Err(Error::Betas(format!(
                "the value was written, but the registry reads back a different one: something \
                 else wrote it at the same time. The ledger records the betas as written, so \
                 the next run shows what differs. \
                 `reg import \"{}\"` puts back the value before",
                backup.display()
            )));
        }
        return Ok(());
    }
    if let Some(ledger) = &w.ledger {
        ledger.save(&paths.ledger())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
