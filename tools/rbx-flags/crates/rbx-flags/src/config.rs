//! `rbxflags.toml`, the project file.
//!
//! Every policy key is required: what the tool does with the shared file, a
//! leftover legacy file, keys it did not write and a running Studio is written
//! in the project, never left to a default nobody sees. Unknown keys are
//! refused, so a typo is reported instead of ignored.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::flag::{FlagName, FlagValue};
use crate::Error;

/// The project file's name.
pub const CONFIG_FILE: &str = "rbxflags.toml";

/// Which flags file to write. One value today: the file Studio reads at
/// `%LOCALAPPDATA%\Roblox\ClientSettings\ClientAppSettings.json`, shared by
/// every project on the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileChoice {
    Shared,
}

/// What to do with a `ClientAppSettings.json` left in a Studio version
/// folder, the location Studio calls legacy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Legacy {
    /// `check` lists it as drift, `apply` leaves it.
    Report,
    /// `apply` deletes it, after keeping a copy in the state folder.
    Remove,
}

/// What to do with keys of the shared file that rbx-flags did not write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Foreign {
    /// Left as they are, and listed.
    Keep,
    /// Deleted by `apply`.
    Remove,
}

/// What `apply` does while a Roblox Studio runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StudioRunning {
    /// Nothing is written when a beta has to change.
    Refuse,
    /// The flags are written; the betas that had to change are skipped and
    /// listed.
    SkipBetas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub file: FileChoice,
    pub legacy: Legacy,
    pub foreign: Foreign,
    pub studio_running: StudioRunning,
}

/// A flag the project sets, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flag {
    pub name: FlagName,
    pub value: FlagValue,
    pub reason: String,
}

/// A beta feature the project turns on or off, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beta {
    pub id: String,
    pub enabled: bool,
    pub reason: String,
}

/// A parsed, checked project file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub policy: Policy,
    /// Sorted by name.
    pub flags: Vec<Flag>,
    /// Sorted by id.
    pub betas: Vec<Beta>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProject {
    policy: Policy,
    #[serde(default)]
    flags: BTreeMap<String, RawFlag>,
    #[serde(default)]
    betas: BTreeMap<String, RawBeta>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFlag {
    value: toml::Value,
    reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBeta {
    enabled: bool,
    reason: String,
}

fn reason(what: &str, reason: String) -> Result<String, Error> {
    if reason.trim().is_empty() {
        return Err(Error::Config(format!(
            "{what} has an empty `reason`: say why the project needs it"
        )));
    }
    Ok(reason)
}

impl Project {
    /// Parses and checks the text of a project file.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let raw: RawProject = toml::from_str(text).map_err(|e| Error::Config(e.to_string()))?;
        let mut flags = Vec::new();
        for (name, flag) in raw.flags {
            let name = FlagName::parse(&name)?;
            let value = FlagValue::from_toml(&name, &flag.value)?;
            let reason = reason(&format!("flag `{name}`"), flag.reason)?;
            flags.push(Flag {
                name,
                value,
                reason,
            });
        }
        let mut betas = Vec::new();
        for (id, beta) in raw.betas {
            if id.trim().is_empty() {
                return Err(Error::Config("a beta id is empty".into()));
            }
            let reason = reason(&format!("beta `{id}`"), beta.reason)?;
            betas.push(Beta {
                id,
                enabled: beta.enabled,
                reason,
            });
        }
        Ok(Self {
            policy: raw.policy,
            flags,
            betas,
        })
    }

    /// Reads and checks a project file.
    pub fn load(path: &Path) -> Result<Self, Error> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        Self::parse(text).map_err(|e| match e {
            Error::Config(message) => Error::Config(format!("{}: {message}", path.display())),
            other => other,
        })
    }

    pub fn flag(&self, name: &str) -> Option<&Flag> {
        self.flags.iter().find(|f| f.name.as_str() == name)
    }

    pub fn beta(&self, id: &str) -> Option<&Beta> {
        self.betas.iter().find(|b| b.id == id)
    }
}

/// What `init` writes: every policy key spelled out with its meaning, and one
/// commented example of a flag and of a beta.
pub const TEMPLATE: &str = r#"# rbxflags.toml: the Roblox Studio fast flags and beta features this project needs.
# `rbx-flags apply` writes them on this machine, `rbx-flags check` says whether it matches.
# Every policy key is required: what the tool does is written here, not hidden in a default.

[policy]
# The file the flags go to: %LOCALAPPDATA%\Roblox\ClientSettings\ClientAppSettings.json.
# Roblox Studio reads it at start, and no Studio update removes it. "shared" is the only value:
# every project on this machine writes the same file.
file = "shared"
# A ClientAppSettings.json left in a Studio version folder (the legacy location).
# "report": check lists it, apply leaves it. "remove": apply deletes it, after keeping a copy.
legacy = "report"
# Keys of the shared file that rbx-flags did not write: set by hand, by another tool.
# "keep": left as they are, and listed. "remove": apply deletes them.
foreign = "keep"
# What apply does while a Roblox Studio runs (Studio may write the betas back when it exits).
# "refuse": nothing is written if a beta has to change. "skip-betas": the flags are written,
# the betas are skipped and listed.
studio_running = "refuse"

# One table per flag: its value, of the type its name's prefix says, and why the project needs it.
# [flags.FFlagRenderSurfaceAppearanceLocalAssets]
# value = true
# reason = "draw a local rbxasset:// image on a MaterialVariant in Studio, no upload"

# One table per beta feature (File > Beta Features), by its id: `rbx-flags show --betas` lists them.
# [betas.CreateAssetAsync]
# enabled = true
# reason = "AssetService:CreateAssetAsync answers 'not available yet' without it"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: &str = r#"
[policy]
file = "shared"
legacy = "report"
foreign = "keep"
studio_running = "refuse"
"#;

    #[test]
    fn the_template_parses_with_no_flag_and_no_beta() {
        let project = Project::parse(TEMPLATE).unwrap();
        assert!(project.flags.is_empty());
        assert!(project.betas.is_empty());
        assert_eq!(project.policy.legacy, Legacy::Report);
        assert_eq!(project.policy.foreign, Foreign::Keep);
        assert_eq!(project.policy.studio_running, StudioRunning::Refuse);
    }

    #[test]
    fn the_template_examples_parse_once_uncommented() {
        let uncommented: String = TEMPLATE
            .lines()
            .map(|line| match line.strip_prefix("# ") {
                Some(rest) if rest.starts_with('[') || rest.contains(" = ") => rest,
                _ => line,
            })
            .collect::<Vec<_>>()
            .join("\n");
        let project = Project::parse(&uncommented).unwrap();
        assert_eq!(project.flags.len(), 1);
        assert_eq!(project.flags[0].value, FlagValue::Bool(true));
        assert_eq!(project.betas.len(), 1);
    }

    #[test]
    fn flags_and_betas_are_read_typed_and_sorted() {
        let text = format!(
            "{POLICY}
[flags.FIntB]
value = 4
reason = \"b\"
[flags.FFlagA]
value = false
reason = \"a\"
[betas.Beta]
enabled = true
reason = \"why\"
"
        );
        let project = Project::parse(&text).unwrap();
        let names: Vec<&str> = project.flags.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["FFlagA", "FIntB"]);
        assert_eq!(project.flag("FIntB").unwrap().value, FlagValue::Int(4));
        assert!(project.beta("Beta").unwrap().enabled);
    }

    #[test]
    fn a_missing_policy_key_is_refused() {
        let text = "[policy]\nfile = \"shared\"\nlegacy = \"report\"\nforeign = \"keep\"\n";
        let error = Project::parse(text).unwrap_err().to_string();
        assert!(error.contains("studio_running"), "{error}");
    }

    #[test]
    fn unknown_keys_and_values_are_refused() {
        for extra in [
            "[flags.FFlagA]\nvalue = true\nreason = \"a\"\ntarget = \"player\"\n",
            "[betas.A]\nenabled = true\nreason = \"a\"\ndate = \"x\"\n",
            "[other]\n",
        ] {
            assert!(
                Project::parse(&format!("{POLICY}{extra}")).is_err(),
                "{extra}"
            );
        }
        let bad_policy = POLICY.replace("\"refuse\"", "\"wait\"");
        assert!(Project::parse(&bad_policy).is_err());
    }

    #[test]
    fn a_flag_without_a_reason_or_of_the_wrong_type_is_refused() {
        for flag in [
            "[flags.FFlagA]\nvalue = true\n",
            "[flags.FFlagA]\nvalue = true\nreason = \"  \"\n",
            "[flags.FFlagA]\nvalue = \"true\"\nreason = \"a\"\n",
            "[flags.NoPrefix]\nvalue = true\nreason = \"a\"\n",
            "[betas.A]\nenabled = true\n",
        ] {
            assert!(
                Project::parse(&format!("{POLICY}{flag}")).is_err(),
                "{flag}"
            );
        }
    }
}
