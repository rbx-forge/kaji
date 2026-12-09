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

use std::collections::BTreeMap;

use serde_json::value::RawValue;
use serde_json::{Map, Value as Json};

use crate::Error;

/// The keys of a `ClientAppSettings.json`, in the file's order.
pub type Settings = Map<String, Json>;

/// A `ClientAppSettings.json` as read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingsFile {
    pub keys: Settings,
    pub layout: Layout,
    /// Keys the file holds more than once, in file order. Like Studio's JSON
    /// reader is expected to (not measured), the last value is the one kept,
    /// and a write leaves only that one.
    pub duplicates: Vec<String>,
}

/// How a flags file is laid out, kept when rbx-flags writes it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// Starts with a UTF-8 byte order mark.
    pub bom: bool,
    /// `"\r\n"` or `"\n"`.
    pub newline: &'static str,
    /// One level of indentation: spaces or a tab.
    pub indent: String,
    /// Ends with a line break.
    pub final_newline: bool,
    /// Each scalar value as the file spells it, by key: written back as it
    /// was while the value stays the same, so a value rbx-flags does not
    /// change keeps its exact text (an integer too large for 64 bits, which
    /// would otherwise come back rounded, `1.0E2`, a `\u00e9` escape).
    pub spelling: BTreeMap<String, String>,
}

impl Default for Layout {
    /// The layout of a file rbx-flags creates.
    fn default() -> Self {
        Self {
            bom: false,
            newline: "\n",
            indent: "  ".into(),
            final_newline: true,
            spelling: BTreeMap::new(),
        }
    }
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Reads a `ClientAppSettings.json`. A missing file is `None`. A file that is
/// not a JSON object is an error, and is never written over.
pub fn read_settings(path: &Path) -> Result<Option<SettingsFile>, Error> {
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
pub fn parse_settings(bytes: &[u8]) -> Result<SettingsFile, String> {
    let (bom, body) = match bytes.strip_prefix(BOM) {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    match serde_json::from_slice::<Json>(body) {
        Ok(Json::Object(_)) => {}
        Ok(_) => return Err("it is not a JSON object, so rbx-flags leaves it alone".into()),
        Err(e) => {
            return Err(format!(
                "it is not valid JSON ({e}), so rbx-flags leaves it alone"
            ))
        }
    }
    // Read again entry by entry: a JSON map keeps one value per key, and the
    // keys found twice have to be reported.
    let Entries(entries) = serde_json::from_slice(body).map_err(|e| e.to_string())?;
    let mut keys = Settings::new();
    let mut spelling = BTreeMap::new();
    let mut duplicates = Vec::new();
    for (key, raw) in entries {
        let text = raw.get();
        let value: Json = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if !value.is_object() && !value.is_array() {
            spelling.insert(key.clone(), text.to_string());
        }
        if keys.insert(key.clone(), value).is_some() && !duplicates.contains(&key) {
            duplicates.push(key);
        }
    }
    let text = String::from_utf8_lossy(body);
    let indent = text
        .lines()
        .skip(1)
        .find_map(|line| {
            let rest = line.trim_start_matches([' ', '\t']);
            let width = line.len() - rest.len();
            (width > 0 && !rest.is_empty()).then(|| line[..width].to_string())
        })
        .unwrap_or_else(|| Layout::default().indent);
    Ok(SettingsFile {
        keys,
        layout: Layout {
            bom,
            newline: if text.contains("\r\n") { "\r\n" } else { "\n" },
            indent,
            final_newline: text.ends_with('\n'),
            spelling,
        },
        duplicates,
    })
}

/// A JSON object's entries in file order, duplicates included, each value as
/// its text.
struct Entries(Vec<(String, Box<RawValue>)>);

impl<'de> serde::Deserialize<'de> for Entries {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visit;
        impl<'de> serde::de::Visitor<'de> for Visit {
            type Value = Entries;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Entries, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry::<String, Box<RawValue>>()? {
                    entries.push(entry);
                }
                Ok(Entries(entries))
            }
        }
        deserializer.deserialize_map(Visit)
    }
}

/// The bytes written for `settings`: pretty-printed in the file's layout,
/// keys in their order. A value that did not change keeps the text it had;
/// a new or changed one is written in serde_json's spelling.
pub fn render_settings(settings: &Settings, layout: &Layout) -> Vec<u8> {
    use serde::Serialize as _;

    #[derive(serde::Serialize)]
    #[serde(untagged)]
    enum Out<'a> {
        Kept(Box<RawValue>),
        New(&'a Json),
    }
    struct Entries<'a>(Vec<(&'a String, Out<'a>)>);
    impl serde::Serialize for Entries<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_map(self.0.iter().map(|(k, v)| (k, v)))
        }
    }

    let entries = settings
        .iter()
        .map(|(key, value)| {
            let kept = layout
                .spelling
                .get(key)
                .filter(|text| serde_json::from_str::<Json>(text).is_ok_and(|v| v == *value))
                .and_then(|text| RawValue::from_string(text.clone()).ok());
            (key, kept.map_or(Out::New(value), Out::Kept))
        })
        .collect();
    let mut pretty = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(layout.indent.as_bytes());
    let mut serializer = serde_json::Serializer::with_formatter(&mut pretty, formatter);
    Entries(entries)
        .serialize(&mut serializer)
        .expect("a JSON map always serializes");
    let mut text = String::from_utf8(pretty).expect("serde_json writes UTF-8");
    if layout.final_newline {
        text.push('\n');
    }
    // A JSON string never holds a raw line break, so every one is layout.
    if layout.newline != "\n" {
        text = text.replace('\n', layout.newline);
    }
    let mut out = Vec::with_capacity(text.len() + BOM.len());
    if layout.bom {
        out.extend_from_slice(BOM);
    }
    out.extend_from_slice(text.as_bytes());
    out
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
        assert_eq!(settings.keys["FFlagA"], Json::Bool(true));
    }

    #[test]
    fn a_write_keeps_the_layout_it_found() {
        let text = "\u{FEFF}{\r\n\t\"FFlagA\": true,\r\n\t\"FIntB\": 2\r\n}";
        let mut file = parse_settings(text.as_bytes()).unwrap();
        assert!(file.layout.bom);
        assert_eq!(
            (file.layout.newline, file.layout.indent.as_str()),
            ("\r\n", "\t")
        );
        assert!(!file.layout.final_newline);
        file.keys.insert("FFlagC".into(), Json::Bool(false));
        let written = String::from_utf8(render_settings(&file.keys, &file.layout)).unwrap();
        assert_eq!(
            written,
            "\u{FEFF}{\r\n\t\"FFlagA\": true,\r\n\t\"FIntB\": 2,\r\n\t\"FFlagC\": false\r\n}"
        );

        let four = parse_settings(b"{\n    \"A\": 1\n}\n").unwrap();
        assert_eq!(four.layout.indent, "    ");
        assert_eq!(
            render_settings(&four.keys, &four.layout),
            b"{\n    \"A\": 1\n}\n"
        );
    }

    #[test]
    fn a_value_rbx_flags_does_not_change_keeps_its_exact_text() {
        let text = "{\n  \"FIntHuge\": 123456789012345678901234567890,\n  \"FIntSci\": 1.0E2,\n  \
                    \"FStringE\": \"caf\\u00e9\",\n  \"FIntMine\": 1\n}\n";
        let mut file = parse_settings(text.as_bytes()).unwrap();
        file.keys.insert("FIntMine".into(), Json::from(2));
        let written = String::from_utf8(render_settings(&file.keys, &file.layout)).unwrap();
        assert_eq!(written, text.replace("\"FIntMine\": 1", "\"FIntMine\": 2"));
    }

    #[test]
    fn a_key_found_twice_is_reported_and_its_last_value_kept() {
        let file =
            parse_settings(br#"{"FFlagA": true, "FIntB": 1, "FFlagA": false, "FFlagA": true}"#)
                .unwrap();
        assert_eq!(file.duplicates, ["FFlagA"]);
        assert_eq!(file.keys.len(), 2);
        assert_eq!(file.keys["FFlagA"], Json::Bool(true));
        assert!(parse_settings(b"{}").unwrap().duplicates.is_empty());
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
        let settings = parse_settings(text.as_bytes()).unwrap().keys;
        let keys: Vec<&String> = settings.keys().collect();
        assert_eq!(keys, ["Zed", "Alpha", "Mid"]);
        let rendered = String::from_utf8(render_settings(&settings, &Layout::default())).unwrap();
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
