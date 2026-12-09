//! Who the uploads belong to, and which lock section that is.
//!
//! In order, the first that gives an owner wins:
//!
//! 1. `RBX_ASSETS_CREATOR=group:<id>` (or `user:<id>`), for a repository that
//!    keeps every id out of committed files;
//! 2. `rbxplace.toml`: `[<env>.owner]` for `--env <env>`, else `[owner]`;
//! 3. `[creator]` in `rbxassets.toml`.
//!
//! The lock section is `owner`, unless `--env` names an env that declares its
//! own owner: then the env's name, so envs sharing one owner share one
//! section and an env with another owner gets its own. The plan header prints
//! both, since nothing in the lock can catch a run against the wrong creator.

use std::path::Path;

use anyhow::{bail, Context, Result};
use rbx_assets::lock::DEFAULT_LABEL;
use rbx_assets::plan::{check_creator, CreatorError};
use rbx_assets::Creator;
use rbx_core::places::PlacesFile;

pub const CREATOR_VAR: &str = "RBX_ASSETS_CREATOR";

#[derive(Debug, Clone)]
pub struct Resolved {
    pub creator: Option<Creator>,
    /// Where the creator came from, for the plan header.
    pub from: String,
    pub label: String,
}

pub fn resolve(
    env: Option<&str>,
    places: &Path,
    config_creator: Option<rbx_core::owner::Owner>,
    var: Option<&str>,
) -> Result<Resolved> {
    let places_file = if places.exists() {
        Some(PlacesFile::load(places)?)
    } else {
        if env.is_some() {
            bail!(
                "--env needs {}, which does not exist here",
                places.display()
            );
        }
        None
    };
    let label = match (env, &places_file) {
        (Some(env), Some(file)) => {
            let declared = file
                .environments
                .get(env)
                .with_context(|| format!("{} declares no env `{env}`", places.display()))?;
            if declared.owner.is_some() {
                env.to_string()
            } else {
                DEFAULT_LABEL.to_string()
            }
        }
        _ => DEFAULT_LABEL.to_string(),
    };
    rbx_assets::lock::Lock::check_label(&label)?;

    if let Some(value) = var.filter(|v| !v.trim().is_empty()) {
        return Ok(Resolved {
            creator: Some(parse_creator(value)?),
            from: format!("${CREATOR_VAR}"),
            label,
        });
    }
    if let Some(file) = &places_file {
        if let Some(owner) = file.resolve_owner(env.unwrap_or("")) {
            return Ok(Resolved {
                creator: Some(Creator::from(*owner)),
                from: places.display().to_string(),
                label,
            });
        }
    }
    if let Some(owner) = config_creator {
        return Ok(Resolved {
            creator: Some(Creator::from(owner)),
            from: "[creator] in rbxassets.toml".to_string(),
            label,
        });
    }
    Ok(Resolved {
        creator: None,
        from: "nowhere".to_string(),
        label,
    })
}

impl Resolved {
    pub fn require(&self) -> Result<Creator> {
        let creator = self.creator.with_context(|| {
            format!(
                "no creator to upload for: set [owner] in rbxplace.toml, [creator] in \
                 rbxassets.toml, or {CREATOR_VAR}=group:<id>"
            )
        })?;
        check_creator(creator).map_err(|e| self.word(e))?;
        Ok(creator)
    }

    /// The message for a creator the plan refused, naming where it came from.
    pub fn word(&self, error: CreatorError) -> anyhow::Error {
        let CreatorError::ZeroId { kind } = error;
        anyhow::anyhow!(
            "the creator is `{kind}:0`, from {}: 0 is not a {kind} id, so nothing is planned. \
             Give it a real id there (an unset value reads as 0)",
            self.from
        )
    }
}

fn parse_creator(value: &str) -> Result<Creator> {
    let (kind, id) = value
        .trim()
        .split_once(':')
        .with_context(|| format!("{CREATOR_VAR} must read `group:<id>` or `user:<id>`"))?;
    let id: u64 = id
        .trim()
        .parse()
        .with_context(|| format!("{CREATOR_VAR}: `{id}` is not an id"))?;
    match kind.trim() {
        "group" => Ok(Creator::Group(id)),
        "user" => Ok(Creator::User(id)),
        other => bail!("{CREATOR_VAR}: `{other}` is neither `group` nor `user`"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbx_core::owner::{Owner, OwnerType};

    fn places(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("rbxplace.toml");
        std::fs::write(
            &path,
            "[owner]\ntype = \"group\"\nid = 1234567890\n\n[dev]\nuniverse_id = 1\n\n\
             [prod]\nuniverse_id = 2\n[prod.owner]\ntype = \"user\"\nid = 42\n",
        )
        .unwrap();
        path
    }

    #[test]
    fn an_env_with_its_own_owner_gets_its_own_section() {
        let dir = tempfile::tempdir().unwrap();
        let p = places(dir.path());
        let dev = resolve(Some("dev"), &p, None, None).unwrap();
        assert_eq!(dev.label, "owner");
        assert_eq!(dev.creator, Some(Creator::Group(1234567890)));
        let prod = resolve(Some("prod"), &p, None, None).unwrap();
        assert_eq!(prod.label, "prod");
        assert_eq!(prod.creator, Some(Creator::User(42)));
    }

    #[test]
    fn the_variable_wins_and_the_config_is_the_last_resort() {
        let dir = tempfile::tempdir().unwrap();
        let p = places(dir.path());
        let r = resolve(None, &p, None, Some("user:7")).unwrap();
        assert_eq!(r.creator, Some(Creator::User(7)));
        let none = dir.path().join("absent.toml");
        let owner = Owner {
            kind: OwnerType::Group,
            id: 9,
        };
        let r = resolve(None, &none, Some(owner), None).unwrap();
        assert_eq!(r.creator, Some(Creator::Group(9)));
        assert!(resolve(None, &none, None, None).unwrap().require().is_err());
        assert!(resolve(None, &none, None, Some("team:1")).is_err());
    }
}
