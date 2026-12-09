//! Whether a flag name exists in the installed Studio.
//!
//! A misspelled or retired flag does nothing, silently. The engine's flags
//! sit in Studio's executable as their names without the prefix, between
//! zero bytes (`\0RenderSurfaceAppearanceLocalAssets\0`), and the flags its
//! Lua code defines appear as `DefineFastFlag("Name"` (or `Int`, `String`) in
//! the `.lua` files of `ExtraContent` and `BuiltInPlugins`. A search for
//! those is cheap and does not depend on how the executable lays its tables
//! out, which changes.
//!
//! A miss is a warning, never an error: a flag Roblox appends a version
//! suffix to is stored under another name, so it can be reported unknown
//! while it works. Results are cached per Studio build in the state folder.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use memchr::memmem::Finder;
use serde::{Deserialize, Serialize};

use crate::files;
use crate::flag::FlagName;
use crate::machine::StudioInstall;
use crate::Error;

/// The result of a name check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NameCheck {
    /// The Studio build searched, `version-<hash>`.
    pub version: String,
    /// The names found neither in the executable nor in Studio's Lua.
    pub unknown: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cache {
    #[serde(default)]
    found: BTreeSet<String>,
    #[serde(default)]
    missing: BTreeSet<String>,
}

fn cache_path(dir: &Path, version: &str) -> PathBuf {
    let safe: String = version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!("{safe}.toml"))
}

/// Checks `names` against the installed Studio, through the cache in
/// `cache_dir`. The cache is only ever added to; a cache that cannot be
/// written costs a new search next time, nothing else.
pub fn check(
    names: &[FlagName],
    install: &StudioInstall,
    cache_dir: &Path,
) -> Result<NameCheck, Error> {
    let path = cache_path(cache_dir, &install.version);
    let mut cache: Cache = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default();

    let todo: Vec<&FlagName> = names
        .iter()
        .filter(|n| !cache.found.contains(n.as_str()) && !cache.missing.contains(n.as_str()))
        .collect();
    if !todo.is_empty() {
        let found = search(&todo, install)?;
        for name in todo {
            if found.contains(name.as_str()) {
                cache.found.insert(name.to_string());
            } else {
                cache.missing.insert(name.to_string());
            }
        }
        if let Ok(text) = toml::to_string(&cache) {
            let _ = files::replace(&path, text.as_bytes());
        }
    }

    Ok(NameCheck {
        version: install.version.clone(),
        unknown: names
            .iter()
            .filter(|n| cache.missing.contains(n.as_str()))
            .map(|n| n.to_string())
            .collect(),
    })
}

/// The names of `todo` found in the install.
fn search(todo: &[&FlagName], install: &StudioInstall) -> Result<BTreeSet<String>, Error> {
    let mut found = BTreeSet::new();

    let needles: Vec<Vec<u8>> = todo
        .iter()
        .map(|n| [b"\0", n.bare().as_bytes(), b"\0"].concat())
        .collect();
    let hits = search_file(&install.exe, &needles)?;
    for (name, hit) in todo.iter().zip(hits) {
        if hit {
            found.insert(name.to_string());
        }
    }

    let left: Vec<&&FlagName> = todo
        .iter()
        .filter(|n| !found.contains(n.as_str()))
        .collect();
    if left.is_empty() {
        return Ok(found);
    }
    let Some(folder) = install.exe.parent() else {
        return Ok(found);
    };
    let mut lua_needles = Vec::new();
    for name in &left {
        for define in ["DefineFastFlag", "DefineFastInt", "DefineFastString"] {
            lua_needles.push((name.to_string(), format!("{define}(\"{}\"", name.bare())));
        }
    }
    let mut files = Vec::new();
    for dir in ["ExtraContent", "BuiltInPlugins"] {
        lua_files(&folder.join(dir), &mut files);
    }
    for file in files {
        let Ok(text) = std::fs::read(&file) else {
            continue;
        };
        for (name, needle) in &lua_needles {
            if !found.contains(name) && memchr::memmem::find(&text, needle.as_bytes()).is_some() {
                found.insert(name.clone());
            }
        }
        if left.iter().all(|n| found.contains(n.as_str())) {
            break;
        }
    }
    Ok(found)
}

fn lua_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_dir() => lua_files(&path, out),
            Ok(t) if t.is_file() => {
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                if ext.eq_ignore_ascii_case("lua") || ext.eq_ignore_ascii_case("luau") {
                    out.push(path);
                }
            }
            _ => {}
        }
    }
}

/// Which of `needles` occur in the file, read in chunks so a 200 MB
/// executable is never held whole.
pub fn search_file(path: &Path, needles: &[Vec<u8>]) -> Result<Vec<bool>, Error> {
    const CHUNK: usize = 8 << 20;
    let mut file = File::open(path).map_err(|e| Error::io(path, e))?;
    let finders: Vec<Finder> = needles.iter().map(Finder::new).collect();
    let overlap = needles
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(1)
        .saturating_sub(1);
    let mut hits = vec![false; needles.len()];
    let mut buffer: Vec<u8> = Vec::with_capacity(CHUNK + overlap);
    let mut chunk = vec![0u8; CHUNK];
    loop {
        let read = file.read(&mut chunk).map_err(|e| Error::io(path, e))?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        for (finder, hit) in finders.iter().zip(hits.iter_mut()) {
            if !*hit && finder.find(&buffer).is_some() {
                *hit = true;
            }
        }
        if hits.iter().all(|&h| h) {
            break;
        }
        let keep = overlap.min(buffer.len());
        buffer.drain(..buffer.len() - keep);
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(dir: &Path) -> StudioInstall {
        let folder = dir.join("version-0123456789abcdef");
        std::fs::create_dir_all(folder.join("ExtraContent/scripts")).unwrap();
        let mut exe = b"junk\0RenderSurfaceAppearanceLocalAssets\0more".to_vec();
        // Past the first chunk, across a chunk boundary.
        exe.resize((8 << 20) - 4, b'x');
        exe.extend_from_slice(b"\0SpansTheBoundary\0");
        std::fs::write(folder.join("RobloxStudioBeta.exe"), exe).unwrap();
        std::fs::write(
            folder.join("ExtraContent/scripts/Thing.lua"),
            "game:DefineFastInt(\"LuaDefinedLimit\", 4)\n",
        )
        .unwrap();
        StudioInstall {
            version: "version-0123456789abcdef".into(),
            exe: folder.join("RobloxStudioBeta.exe"),
        }
    }

    fn names(list: &[&str]) -> Vec<FlagName> {
        list.iter().map(|n| FlagName::parse(n).unwrap()).collect()
    }

    #[test]
    fn names_are_found_in_the_exe_and_in_lua_and_misses_reported() {
        let dir = tempfile::tempdir().unwrap();
        let install = install(dir.path());
        let cache = dir.path().join("names");
        let wanted = names(&[
            "FFlagRenderSurfaceAppearanceLocalAssets",
            "DFFlagSpansTheBoundary",
            "FIntLuaDefinedLimit",
            "FFlagMadeUpName",
            // The full name with its prefix is not how the exe stores it.
            "FFlagFFlagRenderSurfaceAppearanceLocalAssets",
        ]);
        let result = check(&wanted, &install, &cache).unwrap();
        assert_eq!(result.version, "version-0123456789abcdef");
        assert_eq!(
            result.unknown,
            [
                "FFlagMadeUpName",
                "FFlagFFlagRenderSurfaceAppearanceLocalAssets"
            ]
        );

        // Cached: the same answer with the install gone.
        std::fs::remove_file(&install.exe).unwrap();
        let again = check(&wanted, &install, &cache).unwrap();
        assert_eq!(again, result);
    }

    #[test]
    fn a_missing_exe_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let install = StudioInstall {
            version: "version-x".into(),
            exe: dir.path().join("nope.exe"),
        };
        assert!(check(&names(&["FFlagA"]), &install, &dir.path().join("c")).is_err());
    }
}
