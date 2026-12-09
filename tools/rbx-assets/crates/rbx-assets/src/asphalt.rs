//! Import from asphalt: its lock gives the ids, its config gives each input's
//! recipe.
//!
//! The one place this crate knows asphalt's formats. asphalt 2.x writes
//! `asphalt.lock.toml` as `version = 2`, then `[inputs.<Input>.<hash>]` with
//! `asset_id`, keyed by the BLAKE3 of the file's bytes before processing:
//! the same key as this crate's lock, so the import is lossless. Its config
//! gives each input's `path` (a glob where `*` crosses `/`) and `bleed`
//! (true unless said otherwise), which becomes the recipe recorded in each
//! entry, so a later change of recipe is still seen.
//!
//! - The same hash under two inputs is one entry.
//! - The same hash with two ids keeps the first and lists the others in the
//!   entry's `also`, and the report names them: no id is lost.
//! - The kind comes from the extension of a file found with that hash, else
//!   from the extension the input's pattern names (`*.png`). An entry whose
//!   kind cannot be told, or is not one this crate uploads (animations,
//!   videos, `.svg`, `.bmp`, `.tga`), is left out and counted; it stays in
//!   the asphalt lock.
//! - asphalt decides between `Model` and `Animation` for `.rbxm` and
//!   `.rbxmx` by reading the file, so such an entry is read too: one whose
//!   file holds an animation (or cannot be read as a model) is left out
//!   rather than recorded as a model, and one with no file found is left
//!   out, since its kind cannot be told.
//! - An input's `web` table (ids uploaded by other means) is returned apart,
//!   keyed as asphalt's modules show it, for the input's `existing` ids.
//! - Moderation states are not known: the first `moderation` run reads them.
//!   `path` is filled from the files present; `uploaded` and `source` stay
//!   empty.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::files::Pattern;
use crate::kind::Kinds;
use crate::lock::Entry;

#[derive(Debug, Deserialize)]
struct AsphaltConfig {
    #[serde(default)]
    inputs: BTreeMap<String, AsphaltInput>,
    #[serde(default)]
    codegen: AsphaltCodegen,
}

#[derive(Debug, Default, Deserialize)]
struct AsphaltCodegen {
    #[serde(default)]
    strip_extensions: bool,
}

#[derive(Debug, Deserialize)]
struct AsphaltInput {
    path: String,
    #[serde(default = "yes")]
    bleed: bool,
    /// Ids uploaded by other means, by path relative to the input's folder.
    #[serde(default)]
    web: BTreeMap<String, AsphaltWeb>,
}

#[derive(Debug, Deserialize)]
struct AsphaltWeb {
    id: u64,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct AsphaltLock {
    version: u32,
    #[serde(default)]
    inputs: BTreeMap<String, BTreeMap<String, AsphaltEntry>>,
}

#[derive(Debug, Deserialize)]
struct AsphaltEntry {
    asset_id: u64,
}

/// What an import found.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    pub inputs: usize,
    /// Lock lines read, every input counted.
    pub lines: usize,
    /// Distinct contents imported.
    pub entries: usize,
    /// Contents met with more than one id: `(hash, ids)`, the first kept.
    pub conflicts: Vec<(String, Vec<u64>)>,
    /// Contents met under inputs whose recipes differ: `(hash, what each
    /// says)`. The first input's recipe is recorded; the next sync uploads
    /// again a file whose input says otherwise.
    pub recipe_conflicts: Vec<(String, String)>,
    /// Left out because the kind is unknown or not uploaded by this crate.
    pub skipped: Vec<(String, String)>,
    /// Entries whose file was found in the working tree.
    pub with_path: usize,
}

#[derive(Debug, Clone)]
pub struct Import {
    pub entries: BTreeMap<String, Entry>,
    /// Each asphalt input's `web` ids, keyed as its modules show them (the
    /// extension stripped when asphalt's codegen strips it). They belong in
    /// the input's `existing` table, never in the lock.
    pub existing: BTreeMap<String, BTreeMap<String, u64>>,
    pub report: ImportReport,
}

/// Read `asphalt.toml` and the `asphalt.lock.toml` beside it. `root` is the
/// project root its paths are relative to.
pub fn import(config_path: &Path, root: &Path, kinds: &Kinds) -> Result<Import> {
    let config: AsphaltConfig = toml::from_str(
        &std::fs::read_to_string(config_path)
            .with_context(|| format!("reading {}", config_path.display()))?,
    )
    .with_context(|| format!("reading {}", config_path.display()))?;
    let lock_path = config_path.with_file_name("asphalt.lock.toml");
    let lock: AsphaltLock = toml::from_str(
        &std::fs::read_to_string(&lock_path)
            .with_context(|| format!("reading {}", lock_path.display()))?,
    )
    .with_context(|| format!("reading {}", lock_path.display()))?;
    if lock.version != 2 {
        bail!(
            "{} is asphalt lock version {}; this import reads version 2",
            lock_path.display(),
            lock.version
        );
    }

    let mut report = ImportReport {
        inputs: lock.inputs.len(),
        ..ImportReport::default()
    };
    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    let mut first_input: BTreeMap<String, String> = BTreeMap::new();
    for (input_name, lines) in &lock.inputs {
        let input = config.inputs.get(input_name);
        // Files present, by hash, with asphalt's reading of the pattern.
        let mut present: BTreeMap<String, String> = BTreeMap::new();
        if let Some(input) = input {
            let pattern = Pattern::crossing_separators(&input.path)?;
            for file in pattern.collect(root)? {
                if let Ok(bytes) = std::fs::read(&file.abs) {
                    present
                        .entry(rbx_core::image::hash_bytes(&bytes))
                        .or_insert(file.rel);
                }
            }
        }
        for (hash, line) in lines {
            report.lines += 1;
            if let Some(existing) = entries.get_mut(hash) {
                let bleed = input.map(|i| i.bleed).unwrap_or(true);
                if let Some(recorded) = existing.bleed.filter(|&b| b != bleed) {
                    let first = first_input.get(hash).map(String::as_str).unwrap_or("?");
                    report.recipe_conflicts.push((
                        hash.clone(),
                        format!(
                            "asphalt input `{first}` has bleed {recorded}, input `{input_name}` \
                             has bleed {bleed}; the first is recorded"
                        ),
                    ));
                }
                if existing.id != line.asset_id && !existing.also.contains(&line.asset_id) {
                    existing.also.push(line.asset_id);
                }
                if existing.path.is_none() {
                    existing.path = present.get(hash).cloned();
                }
                continue;
            }
            let path = present.get(hash).cloned();
            let extension = path
                .as_deref()
                .and_then(|p| Path::new(p).extension())
                .or_else(|| input.and_then(|i| Path::new(&i.path).extension()))
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase);
            let kind = extension.as_deref().and_then(|ext| {
                kinds
                    .specs()
                    .into_iter()
                    .find(|spec| spec.mime(ext).is_some())
                    .map(|spec| spec.name)
            });
            let kind = match (kind, &path, extension.as_deref()) {
                // asphalt reads these to pick Model or Animation.
                (Some(_), None, Some("rbxm" | "rbxmx")) => {
                    report.skipped.push((
                        hash.clone(),
                        format!(
                            "input `{input_name}`: asphalt uploads a `.{}` as a Model or an \
                             Animation depending on what it holds, and no file with this content is \
                             here to tell which",
                            extension.as_deref().unwrap_or_default()
                        ),
                    ));
                    continue;
                }
                // Read as a plan reads them: an animation is not a model.
                (Some(kind), Some(path), Some(ext @ ("rbxm" | "rbxmx"))) => {
                    let checked = std::fs::read(root.join(path))
                        .map_err(anyhow::Error::from)
                        .and_then(|bytes| {
                            let kind = kinds.get(kind)?;
                            kind.check(ext, &bytes)?;
                            kind.check_content(ext, &bytes)
                        });
                    if let Err(e) = checked {
                        report
                            .skipped
                            .push((hash.clone(), format!("input `{input_name}`: {path}: {e:#}")));
                        continue;
                    }
                    Some(kind)
                }
                (kind, _, _) => kind,
            };
            let Some(kind) = kind else {
                report.skipped.push((
                    hash.clone(),
                    format!(
                        "input `{input_name}`: {}",
                        match &extension {
                            Some(ext) => format!("`.{ext}` is not a kind this tool uploads"),
                            None => "no file with this content, and the pattern names no extension"
                                .into(),
                        }
                    ),
                ));
                continue;
            };
            let bleed = kinds
                .get(kind)?
                .spec()
                .recipe_options
                .contains(&"bleed")
                .then(|| input.map(|i| i.bleed).unwrap_or(true));
            first_input.insert(hash.clone(), input_name.clone());
            entries.insert(
                hash.clone(),
                Entry {
                    id: line.asset_id,
                    kind: kind.to_string(),
                    bleed,
                    moderation: None,
                    since: None,
                    uploaded: None,
                    path,
                    source: None,
                    also: Vec::new(),
                },
            );
        }
    }
    for (hash, entry) in &entries {
        if !entry.also.is_empty() {
            let mut ids = vec![entry.id];
            ids.extend(&entry.also);
            report.conflicts.push((hash.clone(), ids));
        }
    }
    report.entries = entries.len();
    report.with_path = entries.values().filter(|e| e.path.is_some()).count();
    // asphalt puts these in its module tree before the files, keyed like
    // them (src/sync/collect.rs).
    let existing = config
        .inputs
        .iter()
        .filter(|(_, input)| !input.web.is_empty())
        .map(|(name, input)| {
            let keys = input
                .web
                .iter()
                .map(|(path, web)| {
                    let path = path.replace('\\', "/");
                    (
                        crate::codegen::key(&path, config.codegen.strip_extensions),
                        web.id,
                    )
                })
                .collect();
            (name.clone(), keys)
        })
        .collect();
    Ok(Import {
        entries,
        existing,
        report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_inputs_one_content_is_one_entry_and_a_second_id_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art/deep")).unwrap();
        std::fs::write(dir.path().join("art/deep/a.png"), b"a").unwrap();
        let a = rbx_core::image::hash_bytes(b"a");
        std::fs::write(
            dir.path().join("asphalt.toml"),
            "[creator]\ntype = \"group\"\nid = 0\n\n[inputs.One]\npath = \"art/*.png\"\n\n\
             [inputs.Two]\npath = \"other/*.png\"\nbleed = false\n\n[inputs.Models]\npath = \"m/**/*\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("asphalt.lock.toml"),
            format!(
                "version = 2\n\n[inputs.One.{a}]\nasset_id = 1\n\n[inputs.Two.{a}]\nasset_id = 2\n\n\
                 [inputs.Two.bbbb]\nasset_id = 3\n\n[inputs.Models.cccc]\nasset_id = 4\n"
            ),
        )
        .unwrap();

        let import = import(
            &dir.path().join("asphalt.toml"),
            dir.path(),
            &Kinds::builtin(),
        )
        .unwrap();
        let first = &import.entries[&a];
        assert_eq!(first.id, 1);
        assert_eq!(first.also, vec![2]);
        assert_eq!(first.bleed, Some(true));
        // asphalt's `*` crosses `/`, so the file below `art/` was found.
        assert_eq!(first.path.as_deref(), Some("art/deep/a.png"));
        assert_eq!(import.entries["bbbb"].bleed, Some(false));
        assert_eq!(import.report.lines, 4);
        assert_eq!(import.report.entries, 2);
        assert_eq!(import.report.conflicts, vec![(a.clone(), vec![1, 2])]);
        // One bleeds, Two does not: said, not silently settled.
        assert_eq!(import.report.recipe_conflicts.len(), 1);
        assert_eq!(import.report.recipe_conflicts[0].0, a);
        assert_eq!(import.report.skipped.len(), 1);
        assert!(import.existing.is_empty());
    }

    /// `web` ids land in `existing`, keyed as asphalt's modules show them,
    /// and never in the lock entries.
    #[test]
    fn web_ids_become_existing_keys() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("asphalt.toml"),
            "[codegen]\nstrip_extensions = true\n\n[inputs.Sounds]\npath = \"sfx/*.ogg\"\n\
             output_path = \"src\"\n\n[inputs.Sounds.web]\n\"click.ogg\" = { id = 11 }\n\
             \"ui/close\" = { id = 12 }\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("asphalt.lock.toml"), "version = 2\n").unwrap();
        let import = import(
            &dir.path().join("asphalt.toml"),
            dir.path(),
            &Kinds::builtin(),
        )
        .unwrap();
        assert!(import.entries.is_empty());
        assert_eq!(
            import.existing["Sounds"],
            BTreeMap::from([("click".to_string(), 11), ("ui/close".to_string(), 12)])
        );
    }

    /// Models are recorded: a `.rbxm` found by content, a `.glb` from the
    /// pattern alone. An `.rbxm` holding an animation, and an `.rbxmx` with
    /// no file to read, are left out with the reason.
    #[test]
    fn models_are_recorded_and_animations_left_out() {
        use crate::kind::model_files::{rbxm, rbxmx};
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        let crate_file = rbxm("Model");
        let walk = rbxm("KeyframeSequence");
        std::fs::write(dir.path().join("models/crate.rbxm"), &crate_file).unwrap();
        std::fs::write(dir.path().join("models/walk.rbxm"), &walk).unwrap();
        let crate_hash = rbx_core::image::hash_bytes(&crate_file);
        let walk_hash = rbx_core::image::hash_bytes(&walk);
        let gone_hash = rbx_core::image::hash_bytes(&rbxmx("Model"));
        std::fs::write(
            dir.path().join("asphalt.toml"),
            "[inputs.Models]\npath = \"models/*.rbxm\"\n\n[inputs.Xml]\npath = \"xml/*.rbxmx\"\n\n\
             [inputs.Meshes]\npath = \"meshes/*.glb\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("asphalt.lock.toml"),
            format!(
                "version = 2\n\n[inputs.Models.{crate_hash}]\nasset_id = 1\n\n\
                 [inputs.Models.{walk_hash}]\nasset_id = 2\n\n[inputs.Xml.{gone_hash}]\n\
                 asset_id = 3\n\n[inputs.Meshes.dddd]\nasset_id = 4\n"
            ),
        )
        .unwrap();

        let import = import(
            &dir.path().join("asphalt.toml"),
            dir.path(),
            &Kinds::builtin(),
        )
        .unwrap();
        let model = &import.entries[&crate_hash];
        assert_eq!(model.id, 1);
        assert_eq!(model.kind, "model");
        assert_eq!(model.bleed, None);
        assert_eq!(model.path.as_deref(), Some("models/crate.rbxm"));
        assert_eq!(import.entries["dddd"].kind, "model");
        assert_eq!(import.report.entries, 2);
        let skipped: BTreeMap<&str, &str> = import
            .report
            .skipped
            .iter()
            .map(|(h, why)| (h.as_str(), why.as_str()))
            .collect();
        assert!(
            skipped[walk_hash.as_str()].contains("animation"),
            "{skipped:?}"
        );
        assert!(
            skipped[gone_hash.as_str()].contains("tell which"),
            "{skipped:?}"
        );
        assert!(
            skipped.values().all(|why| !why.contains("  ")),
            "a lost line continuation: {skipped:?}"
        );
    }
}
