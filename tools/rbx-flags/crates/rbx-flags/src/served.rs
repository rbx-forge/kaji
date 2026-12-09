//! The values Roblox serves for Studio's flags, next to the ones a project
//! forces.
//!
//! Roblox publishes Studio's flag values at a public address that needs no
//! credential. This module does not fetch it (the library has no network
//! code): it reads the document a caller fetched and compares.
//!
//! What it reports is what is known: the served value, whether forcing the
//! flag is now redundant (Roblox serves the same value), and whether the flag
//! is dynamic (`DF`, may change during a session) or synchronized (`SF`, comes
//! from the game server). It makes no claim that a served value overrides a
//! local one: for a forced `DF` value, the opposite was measured (it held
//! through about five of Studio's seven-minute refreshes).

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::config::Flag;
use crate::flag::{FlagValue, Scope};
use crate::Error;

/// Where Roblox serves Studio's flag values on Windows.
pub const STUDIO_SETTINGS_URL: &str =
    "https://clientsettingscdn.roblox.com/v2/settings/application/PCStudioApp";

#[derive(Deserialize)]
struct Document {
    #[serde(rename = "applicationSettings")]
    application_settings: serde_json::Map<String, Json>,
}

/// One forced flag against its served value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServedRow {
    pub name: String,
    pub forced: FlagValue,
    /// As Roblox serves it, always a string; `None` when it serves none.
    pub served: Option<String>,
    /// Roblox serves the value the project forces.
    pub redundant: bool,
    pub scope: Scope,
}

/// Compares the project's flags with a served settings document.
pub fn compare(flags: &[Flag], document: &str) -> Result<Vec<ServedRow>, Error> {
    let document: Document = serde_json::from_str(document).map_err(|e| {
        Error::Served(format!(
            "the served settings are not the expected document: {e}"
        ))
    })?;
    Ok(flags
        .iter()
        .map(|flag| {
            let served = document
                .application_settings
                .get(flag.name.as_str())
                .map(|v| match v {
                    Json::String(s) => s.clone(),
                    other => other.to_string(),
                });
            let redundant = served
                .as_ref()
                .is_some_and(|s| flag.value.matches(&Json::String(s.clone())));
            ServedRow {
                name: flag.name.to_string(),
                forced: flag.value.clone(),
                served,
                redundant,
                scope: flag.name.scope(),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flag::FlagName;

    fn flag(name: &str, value: FlagValue) -> Flag {
        Flag {
            name: FlagName::parse(name).unwrap(),
            value,
            reason: "test".into(),
        }
    }

    #[test]
    fn served_values_are_compared_with_the_forced_ones() {
        let document = r#"{"applicationSettings": {
            "FFlagServedTrue": "True",
            "DFIntServed": "20",
            "FFlagOther_PlaceFilter": "True;123"
        }}"#;
        let rows = compare(
            &[
                flag("FFlagServedTrue", FlagValue::Bool(true)),
                flag("DFIntServed", FlagValue::Int(0)),
                flag("FFlagNotServed", FlagValue::Bool(true)),
            ],
            document,
        )
        .unwrap();
        assert!(rows[0].redundant);
        assert_eq!(rows[0].served.as_deref(), Some("True"));
        assert!(!rows[1].redundant);
        assert_eq!(rows[1].scope, Scope::Dynamic);
        assert_eq!(rows[2].served, None);
        assert!(!rows[2].redundant);
    }

    #[test]
    fn another_document_is_an_error() {
        assert!(compare(&[], "{\"other\": 1}").is_err());
        assert!(compare(&[], "<html>").is_err());
    }
}
