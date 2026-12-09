//! The ownership ledger, `state.toml` in the state folder.
//!
//! The flags file and the betas belong to the machine's user, while a project
//! file belongs to one project. The ledger records each key rbx-flags wrote,
//! the value it wrote and the value the key had before, and the same for each
//! beta it changed. That is what lets `apply` take back the keys a project no
//! longer declares, leave every key it did not write alone, notice a key
//! changed by hand since, and lets `reset` put everything back.
//!
//! Plain TOML, machine-local, never meant for a repository.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::files;
use crate::Error;

/// A flag rbx-flags wrote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnedFlag {
    /// The value written.
    pub value: toml::Value,
    /// The value the key had before rbx-flags first wrote it; absent when the
    /// key was absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<toml::Value>,
}

/// A beta rbx-flags changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnedBeta {
    /// The state written.
    pub enabled: bool,
    /// The state before rbx-flags first changed it.
    pub before: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ledger {
    /// The flags file did not exist before rbx-flags wrote it: once nothing
    /// is left in it, it is deleted rather than left as `{}`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub created_file: bool,
    #[serde(default)]
    pub flags: BTreeMap<String, OwnedFlag>,
    #[serde(default)]
    pub betas: BTreeMap<String, OwnedBeta>,
    /// Set just before the flags file is written, cleared just after: what
    /// `flags` becomes once the write lands. A run cut off in between leaves
    /// it, and the next read settles it by looking at the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_flags: Option<Pending<OwnedFlag>>,
    /// The same for the beta value: what `betas` becomes once it is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_betas: Option<Pending<OwnedBeta>>,
}

/// A write under way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pending<T> {
    /// [`digest`] of the flags file or the beta value as the write leaves it.
    pub digest: String,
    /// What rbx-flags owns once that write lands.
    pub owned: BTreeMap<String, T>,
    /// For the flags file: [`Ledger::created_file`] once the write lands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_file: Option<bool>,
}

impl<T> Pending<T> {
    /// Whether the write landed: the bytes found now (`None`: absent) are the
    /// ones it was leaving.
    fn landed(&self, found: Option<&[u8]>) -> bool {
        found.map_or_else(|| ABSENT.to_string(), digest) == self.digest
    }
}

/// The [`Pending::digest`] of a write that deletes the file.
pub const ABSENT: &str = "absent";

/// A fingerprint of some bytes (64-bit FNV-1a, in hex): enough to tell
/// whether the flags file or the beta value is the one rbx-flags wrote.
pub fn digest(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

const HEADER: &str = "\
# Written by rbx-flags: the keys it wrote in Roblox Studio's ClientAppSettings.json and the
# beta features it changed, each with the value it had before. `rbx-flags reset` puts those
# back. Machine-local: never commit this file.
";

impl Ledger {
    /// Reads the ledger; a missing file is an empty ledger.
    pub fn load(path: &Path) -> Result<Self, Error> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(Error::io(path, e)),
        };
        toml::from_str(&text).map_err(|e| Error::State(format!("{}: {e}", path.display())))
    }

    pub fn render(&self) -> String {
        let body = toml::to_string(self).expect("the ledger always serializes");
        format!("{HEADER}\n{body}")
    }

    pub fn save(&self, path: &Path) -> Result<(), Error> {
        files::replace(path, self.render().as_bytes())
    }

    pub fn is_empty(&self) -> bool {
        !self.created_file
            && self.flags.is_empty()
            && self.betas.is_empty()
            && self.pending_flags.is_none()
            && self.pending_betas.is_none()
    }

    /// Whether a write the last run did not finish is still recorded.
    pub fn is_pending(&self) -> bool {
        self.pending_flags.is_some() || self.pending_betas.is_some()
    }

    /// Settles the writes the last run did not finish: when the flags file
    /// (or the beta value) is the one it was writing, the write landed and
    /// its ownership holds; otherwise it never landed and the ownership
    /// before holds. Returns whether there was one to settle.
    pub fn settle(&mut self, settings_file: Option<&[u8]>, beta_value: Option<&[u8]>) -> bool {
        let pending = self.is_pending();
        if let Some(flags) = self.pending_flags.take() {
            if flags.landed(settings_file) {
                self.flags = flags.owned;
                if let Some(created) = flags.created_file {
                    self.created_file = created;
                }
            }
        }
        if let Some(betas) = self.pending_betas.take() {
            if betas.landed(beta_value) {
                self.betas = betas.owned;
            }
        }
        pending
    }
}

/// A JSON scalar as a TOML value; `None` for null, an array or an object,
/// which TOML cannot hold the same way.
pub fn json_to_toml(value: &Json) -> Option<toml::Value> {
    match value {
        Json::Bool(b) => Some(toml::Value::Boolean(*b)),
        Json::Number(n) => n
            .as_i64()
            .map(toml::Value::Integer)
            .or_else(|| n.as_f64().map(toml::Value::Float)),
        Json::String(s) => Some(toml::Value::String(s.clone())),
        _ => None,
    }
}

/// The inverse of [`json_to_toml`].
pub fn toml_to_json(value: &toml::Value) -> Json {
    match value {
        toml::Value::Boolean(b) => Json::Bool(*b),
        toml::Value::Integer(i) => Json::from(*i),
        toml::Value::Float(f) => serde_json::Number::from_f64(*f)
            .map(Json::Number)
            .unwrap_or(Json::Null),
        toml::Value::String(s) => Json::String(s.clone()),
        other => Json::String(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn owning(name: &str, value: bool) -> BTreeMap<String, OwnedFlag> {
        BTreeMap::from([(
            name.to_string(),
            OwnedFlag {
                value: toml::Value::Boolean(value),
                before: None,
            },
        )])
    }

    #[test]
    fn a_write_cut_off_is_settled_by_the_file_it_left() {
        let before = owning("FFlagOld", true);
        let after = owning("FFlagNew", true);
        let written = br#"{"FFlagNew": true}"#;
        let ledger = Ledger {
            flags: before.clone(),
            pending_flags: Some(Pending {
                digest: digest(written),
                owned: after.clone(),
                created_file: None,
            }),
            ..Ledger::default()
        };
        // Saved and read back, as a crash would leave it.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.toml");
        ledger.save(&path).unwrap();
        let ledger = Ledger::load(&path).unwrap();

        let mut landed = ledger.clone();
        assert!(landed.settle(Some(written), None));
        assert_eq!((landed.flags, landed.pending_flags), (after, None));

        let mut not_landed = ledger.clone();
        assert!(not_landed.settle(Some(br#"{"FFlagOld": true}"#), None));
        assert_eq!(not_landed.flags, before);
        let mut no_file = ledger;
        assert!(no_file.settle(None, None));
        assert_eq!(no_file.flags, before);

        assert!(!Ledger::default().settle(None, None));
    }

    #[test]
    fn a_beta_write_cut_off_is_settled_by_the_value_it_left() {
        let after = BTreeMap::from([(
            "MVAlphaMode".to_string(),
            OwnedBeta {
                enabled: true,
                before: false,
            },
        )]);
        let written = b"the new value";
        let ledger = Ledger {
            pending_betas: Some(Pending {
                digest: digest(written),
                owned: after.clone(),
                created_file: None,
            }),
            ..Ledger::default()
        };
        let mut landed = ledger.clone();
        assert!(landed.settle(None, Some(written)));
        assert_eq!((landed.betas, landed.pending_betas), (after, None));
        let mut not_landed = ledger;
        assert!(not_landed.settle(None, Some(b"the old value")));
        assert!(not_landed.betas.is_empty() && !not_landed.is_pending());
    }

    #[test]
    fn a_ledger_round_trips_through_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.toml");
        assert!(Ledger::load(&path).unwrap().is_empty());
        let mut ledger = Ledger::default();
        ledger.flags.insert(
            "FFlagA".into(),
            OwnedFlag {
                value: toml::Value::Boolean(true),
                before: None,
            },
        );
        ledger.flags.insert(
            "FIntB".into(),
            OwnedFlag {
                value: toml::Value::Integer(4),
                before: Some(toml::Value::String("2".into())),
            },
        );
        ledger.betas.insert(
            "Beta".into(),
            OwnedBeta {
                enabled: true,
                before: false,
            },
        );
        ledger.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# Written by rbx-flags"), "{text}");
        assert_eq!(Ledger::load(&path).unwrap(), ledger);
    }

    #[test]
    fn json_scalars_convert_both_ways() {
        for value in [json!(true), json!(3), json!(2.5), json!("True")] {
            assert_eq!(toml_to_json(&json_to_toml(&value).unwrap()), value);
        }
        for value in [json!(null), json!([1]), json!({"a": 1})] {
            assert!(json_to_toml(&value).is_none());
        }
    }
}
