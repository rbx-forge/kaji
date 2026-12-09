//! The `QVariant` codec behind Studio's beta features.
//!
//! Studio keeps its settings with Qt's `QSettings`. A value that is not a
//! plain string is stored as the text `@Variant(` + bytes + `)`, each byte of
//! a `QDataStream` widened to one character, and on Windows that text goes
//! into the registry as UTF-16LE (`REG_BINARY`, because it holds zeros).
//!
//! The stream is `QDataStream` at version `Qt_4_0`, which is what `QSettings`
//! uses:
//!
//! - a value is its type id as a big-endian `u32`, then the value, with no
//!   "is null" byte (that byte appeared in `Qt_4_2`);
//! - a `QString` is its length in bytes as a `u32` (`0xFFFFFFFF` for a null
//!   string), then UTF-16BE;
//! - a `QVariantMap` is its count, then key and value pairs. Studio is built
//!   on Qt 5, whose `QMap` streams from the greatest key down; Qt 6 streams
//!   from the smallest up. Decoding and encoding keep the streamed order
//!   whatever it is, and [`set`] places a new key by the order the map
//!   already has.
//!
//! Only the types a settings value uses are read. Every writer of this crate
//! first checks that decoding then encoding the value gives back the exact
//! bytes Studio wrote, and refuses to write otherwise, so anything this codec
//! would lose is never lost.

use std::cmp::Ordering;

use crate::Error;

const VARIANT_PREFIX: &str = "@Variant(";
const VARIANT_SUFFIX: &str = ")";
const NULL_LENGTH: u32 = 0xFFFF_FFFF;

mod type_id {
    pub const BOOL: u32 = 1;
    pub const INT: u32 = 2;
    pub const UINT: u32 = 3;
    pub const LONG_LONG: u32 = 4;
    pub const ULONG_LONG: u32 = 5;
    pub const DOUBLE: u32 = 6;
    pub const MAP: u32 = 8;
    pub const LIST: u32 = 9;
    pub const STRING: u32 = 10;
    pub const STRING_LIST: u32 = 11;
    pub const BYTE_ARRAY: u32 = 12;
}

/// One decoded value.
#[derive(Debug, Clone, PartialEq)]
pub enum QVariant {
    Bool(bool),
    Int(i32),
    UInt(u32),
    /// Kept as the streamed bytes: nothing here reads one.
    LongLong([u8; 8]),
    ULongLong([u8; 8]),
    Double(f64),
    /// `None` is Qt's null string, which streams differently from `""`.
    String(Option<String>),
    ByteArray(Option<Vec<u8>>),
    StringList(Vec<String>),
    List(Vec<QVariant>),
    /// In streamed order, which is descending by key.
    Map(Vec<(String, QVariant)>),
}

fn bad(message: impl Into<String>) -> Error {
    Error::Betas(message.into())
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], Error> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&end| end <= self.bytes.len());
        let Some(end) = end else {
            return Err(bad(format!(
                "the value ends inside {n} bytes at offset {}",
                self.at
            )));
        };
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        let raw = self.take(4)?;
        Ok(u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]))
    }

    fn eight(&mut self) -> Result<[u8; 8], Error> {
        let raw = self.take(8)?;
        let mut out = [0; 8];
        out.copy_from_slice(raw);
        Ok(out)
    }

    fn qstring(&mut self) -> Result<Option<String>, Error> {
        let at = self.at;
        let length = self.u32()?;
        if length == NULL_LENGTH {
            return Ok(None);
        }
        if !length.is_multiple_of(2) {
            return Err(bad(format!(
                "a string of odd length {length} at offset {at}"
            )));
        }
        let raw = self.take(length as usize)?;
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        String::from_utf16(&units)
            .map(Some)
            .map_err(|_| bad(format!("a string at offset {at} is not valid UTF-16")))
    }

    fn variant(&mut self) -> Result<QVariant, Error> {
        let at = self.at;
        let type_id = self.u32()?;
        Ok(match type_id {
            type_id::BOOL => QVariant::Bool(self.take(1)?[0] != 0),
            type_id::INT => QVariant::Int(self.u32()? as i32),
            type_id::UINT => QVariant::UInt(self.u32()?),
            type_id::LONG_LONG => QVariant::LongLong(self.eight()?),
            type_id::ULONG_LONG => QVariant::ULongLong(self.eight()?),
            type_id::DOUBLE => QVariant::Double(f64::from_be_bytes(self.eight()?)),
            type_id::STRING => QVariant::String(self.qstring()?),
            type_id::BYTE_ARRAY => {
                let length = self.u32()?;
                if length == NULL_LENGTH {
                    QVariant::ByteArray(None)
                } else {
                    QVariant::ByteArray(Some(self.take(length as usize)?.to_vec()))
                }
            }
            type_id::STRING_LIST => {
                let count = self.u32()?;
                let mut list = Vec::new();
                for _ in 0..count {
                    match self.qstring()? {
                        Some(text) => list.push(text),
                        None => {
                            return Err(bad(format!(
                                "a null string in a string list at offset {at}"
                            )))
                        }
                    }
                }
                QVariant::StringList(list)
            }
            type_id::LIST => {
                let count = self.u32()?;
                let mut list = Vec::new();
                for _ in 0..count {
                    list.push(self.variant()?);
                }
                QVariant::List(list)
            }
            type_id::MAP => {
                let count = self.u32()?;
                let mut entries = Vec::new();
                for _ in 0..count {
                    let key_at = self.at;
                    let Some(key) = self.qstring()? else {
                        return Err(bad(format!("a null map key at offset {key_at}")));
                    };
                    entries.push((key, self.variant()?));
                }
                QVariant::Map(entries)
            }
            other => {
                return Err(bad(format!(
                    "value type {other} at offset {at} is not one a setting uses"
                )))
            }
        })
    }
}

/// Reads the one variant `bytes` holds, with nothing after it.
pub fn decode(bytes: &[u8]) -> Result<QVariant, Error> {
    let mut reader = Reader { bytes, at: 0 };
    let variant = reader.variant()?;
    if reader.at != bytes.len() {
        return Err(bad(format!(
            "{} bytes follow the value",
            bytes.len() - reader.at
        )));
    }
    Ok(variant)
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn put_qstring(out: &mut Vec<u8>, text: Option<&str>) {
    match text {
        None => put_u32(out, NULL_LENGTH),
        Some(text) => {
            let units: Vec<u16> = text.encode_utf16().collect();
            put_u32(out, (units.len() * 2) as u32);
            for unit in units {
                out.extend_from_slice(&unit.to_be_bytes());
            }
        }
    }
}

fn put(out: &mut Vec<u8>, variant: &QVariant) {
    match variant {
        QVariant::Bool(b) => {
            put_u32(out, type_id::BOOL);
            out.push(u8::from(*b));
        }
        QVariant::Int(i) => {
            put_u32(out, type_id::INT);
            out.extend_from_slice(&i.to_be_bytes());
        }
        QVariant::UInt(u) => {
            put_u32(out, type_id::UINT);
            put_u32(out, *u);
        }
        QVariant::LongLong(raw) => {
            put_u32(out, type_id::LONG_LONG);
            out.extend_from_slice(raw);
        }
        QVariant::ULongLong(raw) => {
            put_u32(out, type_id::ULONG_LONG);
            out.extend_from_slice(raw);
        }
        QVariant::Double(d) => {
            put_u32(out, type_id::DOUBLE);
            out.extend_from_slice(&d.to_be_bytes());
        }
        QVariant::String(text) => {
            put_u32(out, type_id::STRING);
            put_qstring(out, text.as_deref());
        }
        QVariant::ByteArray(raw) => {
            put_u32(out, type_id::BYTE_ARRAY);
            match raw {
                None => put_u32(out, NULL_LENGTH),
                Some(raw) => {
                    put_u32(out, raw.len() as u32);
                    out.extend_from_slice(raw);
                }
            }
        }
        QVariant::StringList(list) => {
            put_u32(out, type_id::STRING_LIST);
            put_u32(out, list.len() as u32);
            for text in list {
                put_qstring(out, Some(text));
            }
        }
        QVariant::List(list) => {
            put_u32(out, type_id::LIST);
            put_u32(out, list.len() as u32);
            for item in list {
                put(out, item);
            }
        }
        QVariant::Map(entries) => {
            put_u32(out, type_id::MAP);
            put_u32(out, entries.len() as u32);
            for (key, value) in entries {
                put_qstring(out, Some(key));
                put(out, value);
            }
        }
    }
}

/// The bytes `QDataStream` writes for `variant`.
pub fn encode(variant: &QVariant) -> Vec<u8> {
    let mut out = Vec::new();
    put(&mut out, variant);
    out
}

/// The stream inside a registry value `QSettings` wrote as `@Variant(...)`.
pub fn unwrap_registry(raw: &[u8]) -> Result<Vec<u8>, Error> {
    if !raw.len().is_multiple_of(2) {
        return Err(bad(format!(
            "a UTF-16 registry value has an even length, not {}",
            raw.len()
        )));
    }
    let mut text = Vec::with_capacity(raw.len() / 2);
    for (index, pair) in raw.as_chunks::<2>().0.iter().enumerate() {
        let unit = u16::from_le_bytes(*pair);
        let Ok(byte) = u8::try_from(unit) else {
            return Err(bad(format!(
                "code unit {unit:#06x} at byte {} is no byte of a QSettings variant",
                index * 2
            )));
        };
        text.push(byte);
    }
    let (prefix, suffix) = (VARIANT_PREFIX.as_bytes(), VARIANT_SUFFIX.as_bytes());
    if text.len() < prefix.len() + suffix.len()
        || !text.starts_with(prefix)
        || !text.ends_with(suffix)
    {
        return Err(bad("the value is no @Variant(...) QSettings variant"));
    }
    Ok(text[prefix.len()..text.len() - suffix.len()].to_vec())
}

/// The inverse of [`unwrap_registry`].
pub fn wrap_registry(stream: &[u8]) -> Vec<u8> {
    VARIANT_PREFIX
        .as_bytes()
        .iter()
        .chain(stream)
        .chain(VARIANT_SUFFIX.as_bytes())
        .flat_map(|&byte| [byte, 0])
        .collect()
}

/// Reads a registry value, and refuses one this codec would not write back
/// byte for byte.
pub fn decode_registry(raw: &[u8]) -> Result<QVariant, Error> {
    let variant = decode(&unwrap_registry(raw)?)?;
    if wrap_registry(&encode(&variant)) != raw {
        return Err(bad(
            "the value does not read back to the same bytes: rbx-flags does not know every \
             part of it, so it will not write it",
        ));
    }
    Ok(variant)
}

/// The registry value for `variant`.
pub fn encode_registry(variant: &QVariant) -> Vec<u8> {
    wrap_registry(&encode(variant))
}

/// Qt's key order: UTF-16 code units compared one by one.
fn qt_cmp(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// The value of `key` in a map's entries.
pub fn get<'a>(entries: &'a [(String, QVariant)], key: &str) -> Option<&'a QVariant> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// The value of `key` in a map's entries, to change in place.
pub fn get_mut<'a>(entries: &'a mut [(String, QVariant)], key: &str) -> Option<&'a mut QVariant> {
    entries.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// Sets `key` in a map's entries. A key already there keeps its place; a new
/// one goes where Qt would stream it. Qt 5 (Studio's) streams the greatest
/// key first; a map whose keys already stream smallest first (Qt 6) gets the
/// new key in that order instead.
pub fn set(entries: &mut Vec<(String, QVariant)>, key: &str, value: QVariant) {
    if let Some(slot) = get_mut(entries, key) {
        *slot = value;
        return;
    }
    let ascending = entries.len() >= 2
        && entries
            .windows(2)
            .all(|pair| qt_cmp(&pair[0].0, &pair[1].0) == Ordering::Less);
    let goes_before = if ascending {
        Ordering::Greater
    } else {
        Ordering::Less
    };
    let at = entries
        .iter()
        .position(|(k, _)| qt_cmp(k, key) == goes_before)
        .unwrap_or(entries.len());
    entries.insert(at, (key.to_string(), value));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // Written by hand, not through the encoder, so the decoder is not checked
    // against itself.
    pub fn qstring(text: &str) -> Vec<u8> {
        let mut out = ((text.len() * 2) as u32).to_be_bytes().to_vec();
        for byte in text.bytes() {
            out.extend_from_slice(&[0, byte]);
        }
        out
    }

    pub fn boolean(value: bool) -> Vec<u8> {
        let mut out = 1u32.to_be_bytes().to_vec();
        out.push(u8::from(value));
        out
    }

    pub fn int(value: i32) -> Vec<u8> {
        let mut out = 2u32.to_be_bytes().to_vec();
        out.extend_from_slice(&value.to_be_bytes());
        out
    }

    pub fn string(text: &str) -> Vec<u8> {
        let mut out = 10u32.to_be_bytes().to_vec();
        out.extend(qstring(text));
        out
    }

    pub fn map(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut out = 8u32.to_be_bytes().to_vec();
        out.extend_from_slice(&(entries.len() as u32).to_be_bytes());
        for (key, value) in entries {
            out.extend(qstring(key));
            out.extend_from_slice(value);
        }
        out
    }

    fn feature(enabled: bool, extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut entries: Vec<(&str, Vec<u8>)> = extra.to_vec();
        entries.push(("enabled", boolean(enabled)));
        entries.push(("date", string("2026-11-17T11:37:34Z")));
        // Greatest key first, as Qt streams a map.
        entries.sort_by(|a, b| b.0.cmp(a.0));
        map(&entries)
    }

    /// A beta map the way Studio writes it, its keys from the greatest down.
    pub fn sample_betas() -> Vec<u8> {
        let features = map(&[
            ("VideoApi", feature(false, &[])),
            ("PlaytestSubagent", feature(true, &[])),
            ("MVAlphaMode", feature(false, &[("optout", int(1))])),
            (
                "AnimatedImages",
                feature(false, &[("carryover", boolean(true))]),
            ),
        ]);
        map(&[(
            "betaFeaturesMap",
            map(&[
                ("schemaVersion", int(2)),
                ("enrolled", boolean(false)),
                ("allBetaFeatures", features),
            ]),
        )])
    }

    #[test]
    fn a_hand_written_beta_map_reads_and_writes_back_to_the_same_bytes() {
        let bytes = sample_betas();
        let root = decode(&bytes).unwrap();
        assert_eq!(encode(&root), bytes);
        let raw = wrap_registry(&bytes);
        assert_eq!(decode_registry(&raw).unwrap(), root);
        assert_eq!(encode_registry(&root), raw);
    }

    #[test]
    fn every_type_a_setting_uses_round_trips() {
        let variant = QVariant::List(vec![
            QVariant::Bool(true),
            QVariant::Int(-7),
            QVariant::UInt(0xFFFF_FFFE),
            QVariant::LongLong([255, 255, 255, 255, 255, 255, 255, 254]),
            QVariant::ULongLong([0, 1, 2, 3, 4, 5, 6, 7]),
            QVariant::Double(0.1),
            QVariant::String(None),
            QVariant::String(Some(String::new())),
            QVariant::String(Some("b\u{ea}ta \u{1F642}".into())),
            QVariant::ByteArray(None),
            QVariant::ByteArray(Some(vec![0, 255])),
            QVariant::StringList(vec!["a".into(), String::new()]),
            QVariant::Map(vec![]),
        ]);
        let bytes = encode(&variant);
        assert_eq!(decode(&bytes).unwrap(), variant);
        assert_eq!(encode(&decode(&bytes).unwrap()), bytes);
    }

    #[test]
    fn an_unknown_type_trailing_bytes_and_a_short_value_are_refused() {
        assert!(decode(&64u32.to_be_bytes()).is_err());
        let mut trailing = boolean(true);
        trailing.push(0);
        assert!(decode(&trailing).is_err());
        assert!(decode(&[0, 0, 0, 2, 0, 0]).is_err());
        // A map claiming more entries than it holds.
        assert!(decode(&[0, 0, 0, 8, 0, 0, 0, 9]).is_err());
    }

    #[test]
    fn the_registry_wrapper_is_checked() {
        // Odd length.
        assert!(unwrap_registry(b"@").is_err());
        // A code unit above 0xFF.
        assert!(unwrap_registry(&[0x00, 0x01]).is_err());
        // No @Variant( prefix.
        let plain: Vec<u8> = "hello".bytes().flat_map(|b| [b, 0]).collect();
        assert!(unwrap_registry(&plain).is_err());
        // The wrapper as Studio writes it: UTF-16LE, no trailing zero.
        let raw = wrap_registry(&[1, 2]);
        assert_eq!(&raw[..4], &[b'@', 0, b'V', 0]);
        assert_eq!(&raw[raw.len() - 2..], &[b')', 0]);
        assert_eq!(unwrap_registry(&raw).unwrap(), vec![1, 2]);
    }

    #[test]
    fn a_value_that_would_not_write_back_the_same_is_refused() {
        // A bool stored as 2 reads as true and would be written back as 1.
        let mut bytes = boolean(true);
        bytes[4] = 2;
        assert!(decode(&bytes).is_ok());
        assert!(decode_registry(&wrap_registry(&bytes)).is_err());
    }

    #[test]
    fn a_new_key_goes_where_qt_streams_it() {
        let mut entries = vec![
            ("VideoApi".to_string(), QVariant::Bool(false)),
            ("PlaytestSubagent".to_string(), QVariant::Bool(false)),
            ("MVAlphaMode".to_string(), QVariant::Bool(false)),
        ];
        set(
            &mut entries,
            "MixedSourceSurfaceAppearance",
            QVariant::Bool(true),
        );
        set(&mut entries, "AAA", QVariant::Bool(true));
        set(&mut entries, "Zed", QVariant::Bool(true));
        set(&mut entries, "MVAlphaMode", QVariant::Bool(true));
        let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "Zed",
                "VideoApi",
                "PlaytestSubagent",
                "MixedSourceSurfaceAppearance",
                "MVAlphaMode",
                "AAA"
            ]
        );
        assert_eq!(get(&entries, "MVAlphaMode"), Some(&QVariant::Bool(true)));
    }

    #[test]
    fn a_map_streamed_smallest_first_keeps_that_order() {
        let mut entries = vec![
            ("Alpha".to_string(), QVariant::Bool(false)),
            ("Mid".to_string(), QVariant::Bool(false)),
            ("Zed".to_string(), QVariant::Bool(false)),
        ];
        set(&mut entries, "Beta", QVariant::Bool(true));
        let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["Alpha", "Beta", "Mid", "Zed"]);
    }

    /// `BetaFeatureInformation` as a real Studio (Qt 5) wrote it in the
    /// registry, 8 332 bytes. Captured read-only from a developer machine
    /// and kept byte for byte, never passed through this codec; only the 30
    /// `date` strings were overwritten in place with
    /// `2026-01-01T00:00:00Z`, the same length. It holds beta ids and map
    /// keys, nothing about the account.
    pub const STUDIO_WRITTEN: &[u8] = include_bytes!("testdata/beta-feature-information.bin");

    #[test]
    fn a_value_studio_wrote_reads_and_writes_back_byte_for_byte() {
        let variant = decode_registry(STUDIO_WRITTEN).unwrap();
        assert_eq!(encode_registry(&variant), STUDIO_WRITTEN);
        // Qt 5 order: every map streams its greatest key first.
        fn descending(variant: &QVariant) -> bool {
            match variant {
                QVariant::Map(entries) => {
                    entries
                        .windows(2)
                        .all(|p| qt_cmp(&p[0].0, &p[1].0) == Ordering::Greater)
                        && entries.iter().all(|(_, v)| descending(v))
                }
                _ => true,
            }
        }
        assert!(descending(&variant));
    }
}
