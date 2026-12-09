//! The local target: files copied into Studio's content folder and used as
//! `rbxasset://` ids, with nothing uploaded.
//!
//! A local id is derived from the content hash, never stored: the file is
//! `<content>/.rbx-assets-<project>/<hash>.<ext>` and its id
//! `rbxasset://.rbx-assets-<project>/<hash>.<ext>`. It works in Studio, on the
//! machine that copied it, until Studio updates: a new version folder starts
//! with an empty content folder, so a local sync is run again after each
//! update. The project folder is rewritten whole on each local sync, so files
//! from older runs do not pile up.
//!
//! The content folder comes from the Studio install (the `ContentFolder`
//! registry value on Windows, the app bundle on macOS) through
//! `roblox-studio-utils`, unless the caller names one.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

/// What every local id starts with. `check` looks for it.
pub const LOCAL_PREFIX: &str = "rbxasset://.rbx-assets-";

/// The content folder: `explicit` when given, else the Studio install's.
pub fn content_dir(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(dir) = explicit {
        if !dir.is_dir() {
            bail!("the content folder {} does not exist", dir.display());
        }
        return Ok(dir.to_path_buf());
    }
    let paths = roblox_studio_utils::RobloxStudioPaths::new().map_err(|e| {
        anyhow::anyhow!(
            "no Roblox Studio install found ({e}); name the content folder with \
             `--content-dir` or `[local] content_dir`"
        )
    })?;
    Ok(paths.content().to_path_buf())
}

/// Refuse a project name that would not make a plain folder name.
pub fn check_project(project: &str) -> Result<()> {
    if project.is_empty()
        || !project
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("`{project}` is not a usable local project name: letters, digits, `-` and `_` only");
    }
    Ok(())
}

/// `.rbx-assets-<project>`.
pub fn folder_name(project: &str) -> String {
    format!(".rbx-assets-{project}")
}

/// The id of a file copied as `file_name`.
pub fn local_id(project: &str, file_name: &str) -> String {
    format!("rbxasset://{}/{file_name}", folder_name(project))
}

/// Replace the project's folder with `files` (`(file name, bytes)`), and
/// answer the folder.
pub fn write_folder(content: &Path, project: &str, files: &[(String, Vec<u8>)]) -> Result<PathBuf> {
    check_project(project)?;
    let folder = content.join(folder_name(project));
    if folder.exists() {
        std::fs::remove_dir_all(&folder)
            .with_context(|| format!("clearing {}", folder.display()))?;
    }
    std::fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;
    for (name, bytes) in files {
        std::fs::write(folder.join(name), bytes)
            .with_context(|| format!("writing {}", folder.join(name).display()))?;
    }
    Ok(folder)
}

/// The file copied for `hash`, if the folder holds one.
pub fn find(content: &Path, project: &str, hash: &str) -> Option<String> {
    let folder = content.join(folder_name(project));
    std::fs::read_dir(folder).ok()?.find_map(|entry| {
        let name = entry.ok()?.file_name().to_string_lossy().to_string();
        (name.split('.').next() == Some(hash)).then_some(name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_rewritten_whole() {
        let dir = tempfile::tempdir().unwrap();
        write_folder(dir.path(), "game", &[("old.png".into(), b"x".to_vec())]).unwrap();
        write_folder(dir.path(), "game", &[("h.png".into(), b"y".to_vec())]).unwrap();
        assert_eq!(find(dir.path(), "game", "h").as_deref(), Some("h.png"));
        assert!(find(dir.path(), "game", "old").is_none());
        assert_eq!(
            local_id("game", "h.png"),
            "rbxasset://.rbx-assets-game/h.png"
        );
        assert!(local_id("game", "h.png").starts_with(LOCAL_PREFIX));
    }

    #[test]
    fn a_project_name_with_a_slash_is_refused() {
        assert!(check_project("a/b").is_err());
        assert!(check_project("my-game_2").is_ok());
    }
}
