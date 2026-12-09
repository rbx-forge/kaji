//! Fast flag names and the values they take.
//!
//! A flag's name says the type of its value: `FFlag`, `DFFlag` and `SFFlag`
//! take a boolean, `FInt`, `DFInt`, `FLog` and `DFLog` an integer, `FString`
//! and `DFString` a string. A name with none of these prefixes is refused, so
//! a typo in the prefix is caught before anything is written.

use std::fmt;

use serde::Serialize;
use serde_json::Value as Json;

use crate::Error;

/// The type of value a flag takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Bool,
    Int,
    String,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Kind::Bool => "boolean",
            Kind::Int => "integer",
            Kind::String => "string",
        })
    }
}

/// When the engine reads a flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// `F`: read once, at start.
    Fast,
    /// `DF`: dynamic, may change during a session when Roblox serves a new
    /// value.
    Dynamic,
    /// `SF`: synchronized from the game server; a local value is likely
    /// ignored.
    Synchronized,
}

/// The prefixes. None is the start of another, so their order does not
/// matter.
const PREFIXES: &[(&str, Scope, Kind)] = &[
    ("DFString", Scope::Dynamic, Kind::String),
    ("DFFlag", Scope::Dynamic, Kind::Bool),
    ("SFFlag", Scope::Synchronized, Kind::Bool),
    ("FString", Scope::Fast, Kind::String),
    ("DFInt", Scope::Dynamic, Kind::Int),
    ("DFLog", Scope::Dynamic, Kind::Int),
    ("FFlag", Scope::Fast, Kind::Bool),
    ("FInt", Scope::Fast, Kind::Int),
    ("FLog", Scope::Fast, Kind::Int),
];

/// A checked fast flag name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct FlagName(String);

impl FlagName {
    /// Checks a name: a known prefix, then at least one letter, digit or
    /// underscore, and nothing else.
    pub fn parse(name: &str) -> Result<Self, Error> {
        let Some(&(prefix, _, _)) = PREFIXES.iter().find(|(p, _, _)| name.starts_with(p)) else {
            return Err(Error::Config(format!(
                "`{name}` has no fast flag prefix: FFlag, DFFlag, SFFlag, FInt, DFInt, FLog, \
                 DFLog, FString or DFString"
            )));
        };
        let bare = &name[prefix.len()..];
        if bare.is_empty() || !bare.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(Error::Config(format!(
                "`{name}` is not a fast flag name: after `{prefix}` it takes letters, digits and \
                 underscores"
            )));
        }
        Ok(Self(name.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn prefix(&self) -> (&'static str, Scope, Kind) {
        *PREFIXES
            .iter()
            .find(|(p, _, _)| self.0.starts_with(p))
            .expect("a FlagName is built with a known prefix")
    }

    pub fn kind(&self) -> Kind {
        self.prefix().2
    }

    pub fn scope(&self) -> Scope {
        self.prefix().1
    }

    /// The name without its prefix: how the engine's executable stores it.
    pub fn bare(&self) -> &str {
        &self.0[self.prefix().0.len()..]
    }
}

impl fmt::Display for FlagName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A value a project sets a flag to, of the type its name asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum FlagValue {
    Bool(bool),
    Int(i64),
    String(String),
}

/// Name suffixes of the filtered entries Roblox serves (`FFlagX_PlaceFilter`
/// = `"True;123;456"`). Refused for now.
const FILTERS: &[&str] = &["_PlaceFilter", "_DataCenterFilter"];

impl FlagValue {
    /// Reads a TOML value as the type `name` takes. No conversion between
    /// types: `"true"` for an `FFlag` is refused, so the file says what it
    /// means.
    pub fn from_toml(name: &FlagName, value: &toml::Value) -> Result<Self, Error> {
        if let Some(filter) = FILTERS.iter().find(|f| name.as_str().ends_with(*f)) {
            return Err(Error::Config(format!(
                "`{name}` is a `{filter}` entry, whose value is a string: a value, then the ids \
                 it applies to. rbx-flags does not write filter entries yet, because whether \
                 Studio honours one set locally was not measured. Declare the flag without \
                 the suffix to set it everywhere"
            )));
        }
        match (name.kind(), value) {
            (Kind::Bool, toml::Value::Boolean(b)) => Ok(Self::Bool(*b)),
            (Kind::Int, toml::Value::Integer(i)) => Ok(Self::Int(*i)),
            (Kind::String, toml::Value::String(s)) => Ok(Self::String(s.clone())),
            (kind, other) => Err(Error::Config(format!(
                "`{name}` takes a {kind}, not the {} {other}",
                other.type_str()
            ))),
        }
    }

    /// The value as written into `ClientAppSettings.json`: a native JSON
    /// type, measured to work in Studio for booleans and integers.
    pub fn to_json(&self) -> Json {
        match self {
            Self::Bool(b) => Json::Bool(*b),
            Self::Int(i) => Json::from(*i),
            Self::String(s) => Json::String(s.clone()),
        }
    }

    /// Whether a value found in the file means this one to the engine.
    ///
    /// Roblox serves every value as a string and other tools write
    /// `"True"` or `"10"`; Studio reads both forms the same (measured for a
    /// boolean and an integer). So `"True"` matches `true`, and `"10"`
    /// matches `10`. A string flag compares exactly.
    pub fn matches(&self, found: &Json) -> bool {
        match (self, found) {
            (Self::Bool(b), Json::Bool(f)) => b == f,
            (Self::Bool(b), Json::String(s)) => {
                (s.eq_ignore_ascii_case("true") && *b) || (s.eq_ignore_ascii_case("false") && !*b)
            }
            (Self::Int(i), Json::Number(n)) => n.as_i64() == Some(*i),
            (Self::Int(i), Json::String(s)) => s.trim().parse::<i64>().ok() == Some(*i),
            (Self::String(s), Json::String(f)) => s == f,
            _ => false,
        }
    }
}

impl fmt::Display for FlagValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(b) => write!(f, "{b}"),
            Self::Int(i) => write!(f, "{i}"),
            Self::String(s) => write!(f, "{s:?}"),
        }
    }
}

/// Two values found in a file mean the same to the engine, under the rule of
/// [`FlagValue::matches`] when `name` is a flag name, and exactly otherwise.
pub fn same_json(name: &str, a: &Json, b: &Json) -> bool {
    if a == b {
        return true;
    }
    let Ok(name) = FlagName::parse(name) else {
        return false;
    };
    let typed = |v: &Json| -> Option<FlagValue> {
        match (name.kind(), v) {
            (Kind::Bool, Json::Bool(b)) => Some(FlagValue::Bool(*b)),
            (Kind::Int, Json::Number(n)) => n.as_i64().map(FlagValue::Int),
            (Kind::String, Json::String(s)) => Some(FlagValue::String(s.clone())),
            _ => None,
        }
    };
    match (typed(a), typed(b)) {
        (Some(x), _) => x.matches(b),
        (_, Some(y)) => y.matches(a),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_prefix_gives_its_kind_and_scope() {
        let cases = [
            ("FFlagA", Kind::Bool, Scope::Fast, "A"),
            ("DFFlagA", Kind::Bool, Scope::Dynamic, "A"),
            ("SFFlagA", Kind::Bool, Scope::Synchronized, "A"),
            ("FIntA", Kind::Int, Scope::Fast, "A"),
            ("DFIntA", Kind::Int, Scope::Dynamic, "A"),
            ("FLogA", Kind::Int, Scope::Fast, "A"),
            ("DFLogA", Kind::Int, Scope::Dynamic, "A"),
            ("FStringA", Kind::String, Scope::Fast, "A"),
            ("DFStringA", Kind::String, Scope::Dynamic, "A"),
        ];
        for (name, kind, scope, bare) in cases {
            let parsed = FlagName::parse(name).unwrap();
            assert_eq!(parsed.kind(), kind, "{name}");
            assert_eq!(parsed.scope(), scope, "{name}");
            assert_eq!(parsed.bare(), bare, "{name}");
        }
    }

    #[test]
    fn a_name_without_a_prefix_or_with_odd_characters_is_refused() {
        for name in [
            "RenderThing",
            "FFlag",
            "FFlag Foo",
            "FFlag-Foo",
            "fflagFoo",
            "",
        ] {
            assert!(FlagName::parse(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn a_toml_value_of_the_wrong_type_is_refused() {
        let name = FlagName::parse("FFlagFoo").unwrap();
        assert!(FlagValue::from_toml(&name, &toml::Value::String("true".into())).is_err());
        assert_eq!(
            FlagValue::from_toml(&name, &toml::Value::Boolean(true)).unwrap(),
            FlagValue::Bool(true)
        );
        let name = FlagName::parse("FIntFoo").unwrap();
        assert!(FlagValue::from_toml(&name, &toml::Value::Float(1.5)).is_err());
        for (filtered, value) in [
            ("FFlagFoo_PlaceFilter", toml::Value::String("True;1".into())),
            ("FFlagFoo_PlaceFilter", toml::Value::Boolean(true)),
            (
                "FIntFoo_DataCenterFilter",
                toml::Value::String("4;1".into()),
            ),
        ] {
            let name = FlagName::parse(filtered).unwrap();
            let error = FlagValue::from_toml(&name, &value).unwrap_err().to_string();
            assert!(error.contains("filter entries"), "{error}");
        }
        assert_eq!(
            FlagValue::from_toml(&name, &toml::Value::Integer(4)).unwrap(),
            FlagValue::Int(4)
        );
    }

    #[test]
    fn string_forms_match_native_values() {
        assert!(FlagValue::Bool(true).matches(&json!("True")));
        assert!(FlagValue::Bool(false).matches(&json!("false")));
        assert!(!FlagValue::Bool(true).matches(&json!("1")));
        assert!(FlagValue::Int(10).matches(&json!("10")));
        assert!(FlagValue::Int(10).matches(&json!(10)));
        assert!(!FlagValue::Int(10).matches(&json!(10.5)));
        assert!(!FlagValue::String("a".into()).matches(&json!("A")));
        assert!(same_json("FFlagFoo", &json!(true), &json!("True")));
        assert!(!same_json("FFlagFoo", &json!(true), &json!(false)));
        assert!(same_json("NotAFlag", &json!(1), &json!(1)));
        assert!(!same_json("NotAFlag", &json!(1), &json!("1")));
    }

    #[test]
    fn values_are_written_as_native_json() {
        assert_eq!(FlagValue::Bool(true).to_json(), json!(true));
        assert_eq!(FlagValue::Int(-3).to_json(), json!(-3));
        assert_eq!(FlagValue::String("x".into()).to_json(), json!("x"));
    }
}
