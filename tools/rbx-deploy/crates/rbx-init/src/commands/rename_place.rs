use anyhow::{bail, Result};
use colored::Colorize;

use crate::api::RbxClient;
use crate::commands;
use rbx_core::confirm::confirm_always;
use rbx_core::places::PlacesFile;
use rbx_core::GlobalFlags;

pub async fn run(global: &GlobalFlags, place: u64, name: &str, yes: bool) -> Result<()> {
    let client = RbxClient::for_writes(global);

    // Open Cloud addresses a place through its universe, where the cookie's
    // route needs the place id alone. Found before the prompt, so a run that
    // cannot rename asks nothing first.
    let universe = if client.uses_api_key() {
        Some(universe_of(global, place)?)
    } else {
        None
    };

    // #63: a write with the cookie, so the session is checked first, and
    // before the prompt, so the question names the account. A place id says
    // nothing about which account is about to rename it. A keyed client holds
    // no cookie, and this sends nothing.
    client.require_valid_session().await?;

    let question = format!("Rename place {} to '{}'?", place, name);
    confirm_always(&commands::confirm_question(&client, &question).await, yes)?;

    println!(
        "Renaming place {} to {} ...",
        place.to_string().cyan(),
        name.bold()
    );
    client.rename_place(universe, place, name).await?;

    println!(
        "{} place {} renamed to {}",
        "Done:".green().bold(),
        place.to_string().cyan(),
        name.bold()
    );
    Ok(())
}

/// The universe `place` belongs to: `--universe-id` when given, otherwise the
/// env of rbxplace.toml that lists the place.
///
/// No request is made to find it. The route that answers it from a place id
/// is one Roblox does not document, and a project that renames its places
/// with a key already has them in its rbxplace.toml.
fn universe_of(global: &GlobalFlags, place: u64) -> Result<u64> {
    if let Some(universe) = global.universe_id {
        return Ok(universe);
    }
    if let Ok(places) = PlacesFile::load(&global.places) {
        for env in places.env_names() {
            if let Ok(entry) = places.get(&env) {
                if entry.places.values().any(|id| *id == place) {
                    return Ok(entry.universe_id);
                }
            }
        }
    }
    bail!(
        "renaming a place with an API key goes through Open Cloud, which needs the place's \
         universe, and rbxplace.toml does not list place {place}. Pass --universe-id <id>, or \
         unset RBX_API_KEY (and drop --api-key) to rename with the session cookie, which needs \
         only the place id."
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn flags(places: &std::path::Path, universe: Option<u64>) -> GlobalFlags {
        GlobalFlags {
            places: places.to_path_buf(),
            universe_id: universe,
            ..GlobalFlags::default()
        }
    }

    #[test]
    fn the_universe_comes_from_the_flag_first_then_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let places = dir.path().join("rbxplace.toml");
        std::fs::write(
            &places,
            "[dev]\nuniverse_id = 66778899001\n\n[dev.places]\nmain = 109876543210987\n",
        )
        .unwrap();

        assert_eq!(
            universe_of(&flags(&places, Some(1234)), 109876543210987).unwrap(),
            1234
        );
        assert_eq!(
            universe_of(&flags(&places, None), 109876543210987).unwrap(),
            66778899001
        );
    }

    #[test]
    fn an_unknown_place_says_how_to_name_its_universe() {
        let dir = tempfile::tempdir().unwrap();
        let places = dir.path().join("rbxplace.toml");

        let error = universe_of(&flags(&places, None), 5)
            .unwrap_err()
            .to_string();

        assert!(error.contains("--universe-id"), "{error}");
        assert!(error.contains("unset RBX_API_KEY"), "{error}");
    }
}
