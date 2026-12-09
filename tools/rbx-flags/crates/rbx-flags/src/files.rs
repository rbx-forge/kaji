//! Reading and writing the files this crate touches.
//!
//! Every write goes through a temp file of its own beside the target, flushed
//! to disk, then renamed over it, so an interrupted write never leaves a
//! half-written file for Studio to read. A read-only file is an error: its
//! attribute is never changed.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Map, Value as Json};

use crate::Error;

/// The keys of a `ClientAppSettings.json`, in the file's order.
pub type Settings = Map<String, Json>;

/// Reads a `ClientAppSettings.json`. A missing file is an empty one. A file
/// that is not a JSON object is an error, and is never written over.
pub fn read_settings(path: &Path) -> Result<Option<Settings>, Error> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io(path, e)),
    };
    parse_settings(&bytes)
        .map(Some)
        .map_err(|why| Error::Settings(format!("{}: {why}", path.display())))
}

/// Parses the bytes of a `ClientAppSettings.json`, a UTF-8 BOM accepted.
pub fn parse_settings(bytes: &[u8]) -> Result<Settings, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match serde_json::from_slice::<Json>(bytes) {
        Ok(Json::Object(map)) => Ok(map),
        Ok(_) => Err("it is not a JSON object, so rbx-flags leaves it alone".into()),
        Err(e) => Err(format!(
            "it is not valid JSON ({e}), so rbx-flags leaves it alone"
        )),
    }
}

/// The text written for `settings`: pretty-printed, keys in their order, a
/// trailing newline.
pub fn render_settings(settings: &Settings) -> String {
    let mut text = serde_json::to_string_pretty(settings).expect("a JSON map always serializes");
    text.push('\n');
    text
}

/// Refuses a read-only file before anything is written.
pub fn ensure_writable(path: &Path) -> Result<(), Error> {
    match fs::metadata(path) {
        Ok(meta) if meta.permissions().readonly() => Err(Error::Settings(format!(
            "{} is read-only. rbx-flags never changes that attribute: clear it yourself if the \
             file should change",
            path.display()
        ))),
        _ => Ok(()),
    }
}

static TEMP_COUNTER: AtomicU32 = AtomicU32::new(0);

/// A temp file name beside `path` that no other write uses: this process's id
/// and a counter.
fn temp_beside(path: &Path) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".rbx-flags.{}.{n}.tmp", std::process::id()));
    path.with_file_name(name)
}

fn write_new_synced(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.share_mode(0);
    }
    let mut file = options.open(path)?;
    let written = file.write_all(contents).and_then(|()| file.sync_all());
    if written.is_err() {
        drop(file);
        let _ = fs::remove_file(path);
    }
    written
}

/// Replaces `path` with `contents` in one step, creating its directory.
pub fn replace(path: &Path, contents: &[u8]) -> Result<(), Error> {
    ensure_writable(path)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    let temp = temp_beside(path);
    write_new_synced(&temp, contents).map_err(|e| Error::io(&temp, e))?;
    fs::rename(&temp, path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        Error::io(path, e)
    })
}

/// Writes a new file in the backup folder, named `<stem>-<stamp>.<ext>`, and
/// returns its path. Never replaces an existing backup.
pub fn back_up(
    dir: &Path,
    stem: &str,
    ext: &str,
    stamp: &str,
    contents: &[u8],
) -> Result<PathBuf, Error> {
    fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    for n in 0u32.. {
        let name = if n == 0 {
            format!("{stem}-{stamp}.{ext}")
        } else {
            format!("{stem}-{stamp}-{n}.{ext}")
        };
        let path = dir.join(name);
        match write_new_synced(&path, contents) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(&path, e)),
        }
    }
    unreachable!("u32 ran out of backup names")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_reads_as_none_and_a_bom_is_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ClientAppSettings.json");
        assert!(read_settings(&path).unwrap().is_none());
        fs::write(&path, b"\xEF\xBB\xBF{\"FFlagA\": true}").unwrap();
        let settings = read_settings(&path).unwrap().unwrap();
        assert_eq!(settings["FFlagA"], Json::Bool(true));
    }

    #[test]
    fn a_file_that_is_not_a_json_object_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ClientAppSettings.json");
        for text in ["[1, 2]", "not json", "", "true"] {
            fs::write(&path, text).unwrap();
            assert!(read_settings(&path).is_err(), "{text:?}");
        }
    }

    #[test]
    fn key_order_is_kept_through_a_read_and_a_write() {
        let text = "{\"Zed\": 1, \"Alpha\": \"x\", \"Mid\": true}";
        let settings = parse_settings(text.as_bytes()).unwrap();
        let keys: Vec<&String> = settings.keys().collect();
        assert_eq!(keys, ["Zed", "Alpha", "Mid"]);
        let rendered = render_settings(&settings);
        assert!(rendered.find("Zed").unwrap() < rendered.find("Alpha").unwrap());
        assert!(rendered.ends_with("}\n"));
    }

    #[test]
    fn replace_creates_the_folder_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join("ClientSettings")
            .join("ClientAppSettings.json");
        replace(&path, b"{}\n").unwrap();
        replace(&path, b"{\"A\": 1}\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"{\"A\": 1}\n");
        let names: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
    }

    #[test]
    fn a_read_only_file_is_refused_and_left_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ClientAppSettings.json");
        fs::write(&path, b"{}").unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions.clone()).unwrap();
        assert!(replace(&path, b"{\"A\": 1}").is_err());
        assert!(fs::metadata(&path).unwrap().permissions().readonly());
        assert_eq!(fs::read(&path).unwrap(), b"{}");
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&path, permissions).unwrap();
    }

    #[test]
    fn backups_never_replace_one_another() {
        let dir = tempfile::tempdir().unwrap();
        let a = back_up(dir.path(), "x", "json", "20261209T100000Z", b"a").unwrap();
        let b = back_up(dir.path(), "x", "json", "20261209T100000Z", b"b").unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::read(a).unwrap(), b"a");
        assert_eq!(fs::read(b).unwrap(), b"b");
    }
}
