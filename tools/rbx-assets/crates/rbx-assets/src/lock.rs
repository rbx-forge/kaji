//! The lock: which asset id each content was uploaded as.
//!
//! Plain TOML, one line per asset, readable by anything that reads TOML (Lune
//! included) without this crate:
//!
//! ```toml
//! version = 1
//!
//! [creators.owner]
//! "0d69...f3ee" = { id = 1234567890, kind = "image", bleed = false, moderation = "Approved", since = "2026-12-09", uploaded = "2026-12-09", path = "assets/a.png", source = "pack-a" }
//! ```
//!
//! - **The key is the BLAKE3 of the source file's bytes**, before any
//!   preparation, as asphalt keyed its lock, so an asphalt lock imports
//!   without loss and a Lune script can check it with `serde.hash`. The recipe
//!   the content was uploaded with (`bleed`) is recorded beside the id, so a
//!   change of recipe is still seen. `rbx-shop` hashes its prepared icons
//!   instead; the raw key is the choice here for the two reasons above.
//! - **One section per creator label**, never per creator id: some
//!   repositories must not commit a group or user id. The label is `owner`
//!   unless the run says otherwise, and maps to an id at run time.
//! - **One content, one asset**, whatever input it is found under.
//! - `uploaded`, `path` and `source` are written once, at upload, and never
//!   rewritten: `path` says where the file was then, for `whois`, and is never
//!   used to match a file. There is no "last checked" stamp, which would
//!   rewrite every line on each check.
//! - Local Studio ids are never here: they are derived from the hash.
//!
//! Where the lock lives is a [`LockStore`]: [`TomlLockFile`] by default.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rbx_core::api::assets::ModerationState;
use rbx_core::lockfile::LockfileFormat;
use serde::{Deserialize, Serialize};

use crate::kind::Recipe;

pub const LOCK_FILE: &str = "rbxassets.lock.toml";
pub const VERSION: u32 = 1;

pub const FORMAT: LockfileFormat = LockfileFormat {
    name: LOCK_FILE,
    current: VERSION,
    migrations: &[],
};

/// The label a run writes to when nothing names another.
pub const DEFAULT_LABEL: &str = "owner";

/// One uploaded content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: u64,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bleed: Option<bool>,
    /// The last moderation state read. Absent until one is read (imports).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moderation: Option<ModerationState>,
    /// The date `moderation` was first seen with its current value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploaded: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Other ids known for the same content (an import that met two, or an
    /// upload replaced after a recipe change). Kept so no id is ever lost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<u64>,
}

impl Entry {
    pub fn recipe(&self) -> Recipe {
        Recipe { bleed: self.bleed }
    }

    pub fn is_approved(&self) -> bool {
        self.moderation == Some(ModerationState::Approved)
    }

    /// Record a state read on `today`. `since` moves only when the state does.
    pub fn observe(&mut self, state: ModerationState, today: &str) {
        if self.moderation.as_ref() != Some(&state) {
            self.moderation = Some(state);
            self.since = Some(today.to_string());
        }
    }
}

/// The whole lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    #[serde(default = "current_version")]
    pub version: u32,
    #[serde(default)]
    pub creators: BTreeMap<String, BTreeMap<String, Entry>>,
}

fn current_version() -> u32 {
    VERSION
}

/// An empty lock of the current version. Derived, it would say version 0,
/// and the next load would refuse the file it wrote.
impl Default for Lock {
    fn default() -> Self {
        Self::new()
    }
}

impl Lock {
    pub fn new() -> Self {
        Self {
            version: VERSION,
            creators: BTreeMap::new(),
        }
    }

    pub fn section(&self, label: &str) -> Option<&BTreeMap<String, Entry>> {
        self.creators.get(label)
    }

    pub fn section_mut(&mut self, label: &str) -> &mut BTreeMap<String, Entry> {
        self.creators.entry(label.to_string()).or_default()
    }

    pub fn get(&self, label: &str, hash: &str) -> Option<&Entry> {
        self.creators.get(label)?.get(hash)
    }

    /// The entry holding `id`, in any section, as its id or in `also`.
    pub fn find_id(&self, id: u64) -> Option<(&str, &str, &Entry)> {
        self.creators.iter().find_map(|(label, entries)| {
            entries
                .iter()
                .find(|(_, e)| e.id == id || e.also.contains(&id))
                .map(|(hash, e)| (label.as_str(), hash.as_str(), e))
        })
    }

    /// The lock as written to disk: one line per entry, sections and entries
    /// sorted, so a diff shows exactly the assets that changed. `header`
    /// becomes comment lines at the top, as the caller words them.
    pub fn render(&self, header: &str) -> String {
        let mut out = String::new();
        for line in header.lines() {
            out.push_str(&format!("# {line}\n").replace("# \n", "#\n"));
        }
        out.push_str(&format!("version = {}\n", self.version));
        for (label, entries) in &self.creators {
            if entries.is_empty() {
                continue;
            }
            out.push_str(&format!("\n[creators.{}]\n", key(label)));
            for (hash, entry) in entries {
                out.push_str(&format!("{} = {}\n", quote(hash), inline(entry)));
            }
        }
        out
    }

    /// Refuse a label that cannot be a bare TOML key, so the file stays one a
    /// person reads without quoting rules.
    pub fn check_label(label: &str) -> Result<()> {
        if label.is_empty()
            || !label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            bail!("`{label}` is not a usable creator label: letters, digits, `-` and `_` only");
        }
        Ok(())
    }
}

fn quote(text: &str) -> String {
    toml::Value::String(text.to_string()).to_string()
}

fn key(text: &str) -> String {
    if !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        text.to_string()
    } else {
        quote(text)
    }
}

fn inline(entry: &Entry) -> String {
    let mut fields = vec![
        format!("id = {}", entry.id),
        format!("kind = {}", quote(&entry.kind)),
    ];
    if let Some(bleed) = entry.bleed {
        fields.push(format!("bleed = {bleed}"));
    }
    if let Some(state) = &entry.moderation {
        fields.push(format!("moderation = {}", quote(state.as_str())));
    }
    for (name, value) in [
        ("since", &entry.since),
        ("uploaded", &entry.uploaded),
        ("path", &entry.path),
        ("source", &entry.source),
    ] {
        if let Some(value) = value {
            fields.push(format!("{name} = {}", quote(value)));
        }
    }
    if !entry.also.is_empty() {
        let ids: Vec<String> = entry.also.iter().map(u64::to_string).collect();
        fields.push(format!("also = [{}]", ids.join(", ")));
    }
    format!("{{ {} }}", fields.join(", "))
}

/// Where a lock is kept. The engine and the sync only ever see this.
pub trait LockStore {
    /// An absent lock is an empty one.
    fn load(&self) -> Result<Lock>;
    /// Replace the stored lock. Callers that change it use [`update`]
    /// instead, so two runs on one repository do not drop each other's ids.
    ///
    /// [`update`]: LockStore::update
    fn save(&self, lock: &Lock) -> Result<()>;
    /// Read the stored lock, apply `change`, write it, as one step another
    /// run cannot come between, and answer the lock as written. The default
    /// is only as safe as `load` then `save`; a store shared between
    /// processes overrides it.
    fn update(&self, change: &mut dyn FnMut(&mut Lock) -> Result<()>) -> Result<Lock> {
        let mut lock = self.load()?;
        change(&mut lock)?;
        self.save(&lock)?;
        Ok(lock)
    }
    /// For messages: a path, or what stands in for one.
    fn describe(&self) -> String;
}

/// How long a writer waits for another one's guard before giving up.
const GUARD_WAIT: std::time::Duration = std::time::Duration::from_secs(15);
/// A guard older than this was left by a run that died while writing: a
/// write takes milliseconds.
const GUARD_STALE: std::time::Duration = std::time::Duration::from_secs(60);

/// The lock was written, and its guard could not be removed afterwards. The
/// change is saved; the next write waits on the guard until it is deleted
/// or stale.
#[derive(Debug)]
pub struct GuardLeft {
    pub guard: PathBuf,
    pub error: std::io::Error,
}

impl std::fmt::Display for GuardLeft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the lock was written, but its guard {} could not be removed ({}); delete it once \
             no other run is going",
            self.guard.display(),
            self.error
        )
    }
}

impl std::error::Error for GuardLeft {}

/// `<lock>.guard`, held while one run reads, changes and writes the lock.
/// [`Guard::release`] removes it and reports a failure; dropping it
/// unreleased (on an error) removes it as best it can.
struct Guard {
    path: PathBuf,
    released: bool,
}

/// `path` with `suffix` appended to its file name.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn is_stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age > GUARD_STALE)
}

/// Remove `guard` if it is stale, one run at a time. Two runs can both see
/// a stale guard; removing it blindly, the second could remove the guard the
/// first has just taken, and both would write. So the removal happens under
/// `<guard>.takeover`, created new (only one run gets it), and staleness is
/// read again there. Answers whether a stale guard was removed.
fn take_over_stale(guard: &Path) -> Result<bool> {
    let takeover = with_suffix(guard, ".takeover");
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&takeover)
    {
        Ok(_) => {}
        // Another run is taking over: wait for it like for a guard.
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => {
            return Err(anyhow::Error::new(e).context(format!("creating {}", takeover.display())))
        }
    }
    let removed = if is_stale(guard) {
        match std::fs::remove_file(guard) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(anyhow::Error::new(e)
                .context(format!("removing the stale lock guard {}", guard.display()))),
        }
    } else {
        Ok(false)
    };
    let released =
        std::fs::remove_file(&takeover).with_context(|| format!("removing {}", takeover.display()));
    let removed = removed?;
    released?;
    Ok(removed)
}

impl Guard {
    fn take(path: PathBuf) -> Result<Self> {
        let start = std::time::Instant::now();
        loop {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => {
                    return Ok(Self {
                        path,
                        released: false,
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if is_stale(&path) && take_over_stale(&path)? {
                        continue;
                    }
                    if start.elapsed() > GUARD_WAIT {
                        bail!(
                            "another run has been writing the lock for {} s ({} exists); if \
                             no other run is going, delete that file and any `.takeover` \
                             beside it",
                            GUARD_WAIT.as_secs(),
                            path.display()
                        );
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(e) => {
                    return Err(anyhow::Error::new(e)
                        .context(format!("creating the lock guard {}", path.display())))
                }
            }
        }
    }

    fn release(mut self) -> std::result::Result<(), GuardLeft> {
        self.released = true;
        std::fs::remove_file(&self.path).map_err(|error| GuardLeft {
            guard: self.path.clone(),
            error,
        })
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if !self.released {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// The default store: `rbxassets.lock.toml`, read through rbx-core's version
/// check and written with its atomic write.
#[derive(Debug, Clone)]
pub struct TomlLockFile {
    pub path: PathBuf,
    /// Comment lines at the top of the file, as the caller words them.
    pub header: String,
}

impl TomlLockFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            header: String::new(),
        }
    }

    pub fn with_header(mut self, header: impl Into<String>) -> Self {
        self.header = header.into();
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl LockStore for TomlLockFile {
    fn load(&self) -> Result<Lock> {
        Ok(FORMAT.load::<Lock>(&self.path)?.unwrap_or_default())
    }

    fn save(&self, lock: &Lock) -> Result<()> {
        rbx_core::lockfile::write(&self.path, &lock.render(&self.header))
    }

    /// Under `<lock>.guard`: a CI sync and a local one on the same checkout
    /// each re-read the file before writing, so neither drops the other's
    /// new entries.
    ///
    /// A guard that cannot be removed after the write is a [`GuardLeft`]
    /// error: the change is on disk all the same.
    fn update(&self, change: &mut dyn FnMut(&mut Lock) -> Result<()>) -> Result<Lock> {
        let guard = Guard::take(with_suffix(&self.path, ".guard"))?;
        let mut lock = self.load()?;
        change(&mut lock)?;
        self.save(&lock)?;
        guard.release()?;
        Ok(lock)
    }

    fn describe(&self) -> String {
        self.path.display().to_string()
    }
}

/// A lock kept in memory, for tests and for callers that keep theirs
/// elsewhere.
#[derive(Debug, Default)]
pub struct MemoryLock {
    pub lock: std::sync::Mutex<Lock>,
    pub saves: std::sync::atomic::AtomicUsize,
}

impl LockStore for MemoryLock {
    fn load(&self) -> Result<Lock> {
        Ok(self
            .lock
            .lock()
            .map_err(|_| anyhow::anyhow!("lock poisoned"))?
            .clone())
    }

    fn save(&self, lock: &Lock) -> Result<()> {
        *self
            .lock
            .lock()
            .map_err(|_| anyhow::anyhow!("lock poisoned"))? = lock.clone();
        self.saves.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    fn describe(&self) -> String {
        "the in-memory lock".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64) -> Entry {
        Entry {
            id,
            kind: "image".into(),
            bleed: Some(false),
            moderation: Some(ModerationState::Approved),
            since: Some("2026-12-09".into()),
            uploaded: Some("2026-12-09".into()),
            path: Some("assets/a \"b\".png".into()),
            source: Some("pack-a".into()),
            also: vec![],
        }
    }

    #[test]
    fn an_entry_is_one_line_and_reads_back() {
        let mut lock = Lock::new();
        lock.section_mut("owner")
            .insert("aaaa".into(), entry(1234567890));
        let text = lock.render("A header\nin two lines");
        assert!(
            text.starts_with("# A header\n# in two lines\nversion = 1\n"),
            "{text}"
        );
        let line = text.lines().find(|l| l.starts_with("\"aaaa\"")).unwrap();
        assert!(line.contains("id = 1234567890"), "{line}");
        assert!(line.contains(r#"moderation = "Approved""#), "{line}");

        let back: Lock = toml::from_str(&text).unwrap();
        assert_eq!(back, lock);
    }

    #[test]
    fn the_file_round_trips_through_the_store() {
        let dir = tempfile::tempdir().unwrap();
        let store = TomlLockFile::new(dir.path().join(LOCK_FILE));
        assert_eq!(store.load().unwrap(), Lock::new());
        // A first save from an absent lock reads back: the version is right.
        store.save(&store.load().unwrap()).unwrap();
        assert_eq!(store.load().unwrap().version, VERSION);
        let mut lock = Lock::new();
        let mut e = entry(7);
        e.also = vec![8, 9];
        lock.section_mut("prod").insert("bbbb".into(), e);
        store.save(&lock).unwrap();
        assert_eq!(store.load().unwrap(), lock);
    }

    #[test]
    fn a_newer_lock_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LOCK_FILE);
        std::fs::write(&path, "version = 2\n").unwrap();
        assert!(TomlLockFile::new(path).load().is_err());
    }

    #[test]
    fn since_moves_only_with_the_state() {
        let mut e = entry(1);
        e.observe(ModerationState::Approved, "2026-12-10");
        assert_eq!(e.since.as_deref(), Some("2026-12-09"));
        e.observe(ModerationState::Rejected, "2026-12-11");
        assert_eq!(e.since.as_deref(), Some("2026-12-11"));
    }

    #[test]
    fn an_id_is_found_in_also() {
        let mut lock = Lock::new();
        let mut e = entry(1);
        e.also = vec![2];
        lock.section_mut("owner").insert("h".into(), e);
        assert_eq!(lock.find_id(2).unwrap().1, "h");
        assert!(lock.find_id(3).is_none());
    }

    #[test]
    fn labels_are_bare_keys() {
        assert!(Lock::check_label("owner").is_ok());
        assert!(Lock::check_label("prod-eu_2").is_ok());
        assert!(Lock::check_label("a.b").is_err());
        assert!(Lock::check_label("").is_err());
    }

    /// Two runs writing one lock file at once keep every entry.
    #[test]
    fn concurrent_updates_lose_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LOCK_FILE);
        let writers: Vec<_> = (0..2u64)
            .map(|w| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let store = TomlLockFile::new(path);
                    for n in 0..40u64 {
                        store
                            .update(&mut |lock| {
                                lock.section_mut("owner")
                                    .insert(format!("{w}-{n}"), entry(w * 1000 + n));
                                Ok(())
                            })
                            .unwrap();
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }
        let lock = TomlLockFile::new(&path).load().unwrap();
        assert_eq!(lock.section("owner").unwrap().len(), 80);
        assert!(!dir.path().join("rbxassets.lock.toml.guard").exists());
    }

    fn age(path: &Path) {
        let old = std::time::SystemTime::now() - GUARD_STALE - std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(old)
            .unwrap();
    }

    /// The takeover removes a stale guard only. A run that saw the guard
    /// stale, then finds a fresh one (another run took over and holds it
    /// now), leaves it; so does a run that finds another one taking over.
    #[test]
    fn only_a_stale_guard_is_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        let guard = dir.path().join("rbxassets.lock.toml.guard");
        std::fs::write(&guard, "").unwrap();
        assert!(!take_over_stale(&guard).unwrap());
        assert!(guard.exists());

        age(&guard);
        let takeover = with_suffix(&guard, ".takeover");
        std::fs::write(&takeover, "").unwrap();
        assert!(!take_over_stale(&guard).unwrap());
        assert!(guard.exists());

        std::fs::remove_file(&takeover).unwrap();
        assert!(take_over_stale(&guard).unwrap());
        assert!(!guard.exists() && !takeover.exists());
    }

    /// A stale guard left by a dead run does not stop the next write.
    #[test]
    fn a_stale_guard_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LOCK_FILE);
        let guard = with_suffix(&path, ".guard");
        std::fs::write(&guard, "").unwrap();
        age(&guard);
        TomlLockFile::new(&path)
            .update(&mut |lock| {
                lock.section_mut("owner").insert("a".into(), entry(1));
                Ok(())
            })
            .unwrap();
        assert!(!guard.exists());
    }

    /// A guard that cannot be removed is an error, and the change is saved.
    #[test]
    fn a_guard_left_behind_is_reported_and_the_change_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LOCK_FILE);
        let guard = with_suffix(&path, ".guard");
        let error = TomlLockFile::new(&path)
            .update(&mut |lock| {
                lock.section_mut("owner").insert("a".into(), entry(7));
                // A folder where the guard was: removing it as a file fails.
                std::fs::remove_file(&guard).unwrap();
                std::fs::create_dir(&guard).unwrap();
                Ok(())
            })
            .unwrap_err();
        assert!(error.downcast_ref::<GuardLeft>().is_some(), "{error:#}");
        let lock = TomlLockFile::new(&path).load().unwrap();
        assert_eq!(lock.get("owner", "a").unwrap().id, 7);
    }
}
