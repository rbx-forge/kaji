//! Commands that touch only local files: `init`, `forget`, `import asphalt`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{bail, Context, Result};
use rbx_assets::kind::Kinds;
use rbx_assets::lock::LockStore;
use rbx_core::output::{OutputFormat, SCHEMA_VERSION};
use serde::Serialize;

use super::{load, store, who};
use crate::config::template;
use crate::Global;

pub fn init(g: &Global, force: bool) -> Result<()> {
    let path = &g.config;
    if path.exists() && !force {
        bail!(
            "{} already exists; pass --force to replace it",
            path.display()
        );
    }
    let root = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => std::env::current_dir()?,
    };
    let root = std::fs::canonicalize(&root).unwrap_or(root);
    let project: String = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("game")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let project = if project.is_empty() {
        "game".to_string()
    } else {
        project
    };
    std::fs::write(path, template(&project))
        .with_context(|| format!("writing {}", path.display()))?;
    println!("wrote {}", path.display());
    Ok(())
}

#[derive(Serialize)]
struct Forgotten {
    schema_version: u32,
    forgotten: Vec<(String, u64)>,
}

pub fn forget(g: &Global, format: OutputFormat, targets: &[String]) -> Result<()> {
    let loaded = load(g)?;
    let resolved = who(g, &loaded)?;
    let mut hashes = Vec::new();
    for target in targets {
        let is_hash = target.len() == 64 && target.chars().all(|c| c.is_ascii_hexdigit());
        let hash = if is_hash {
            target.to_ascii_lowercase()
        } else {
            let path = loaded.root.join(target);
            let bytes = std::fs::read(&path)
                .with_context(|| format!("`{target}` is neither a hash nor a readable file"))?;
            rbx_core::image::hash_bytes(&bytes)
        };
        hashes.push((target, hash));
    }
    let mut forgotten = Vec::new();
    // Nothing is written unless every target has an entry.
    store(&loaded).update(&mut |lock| {
        forgotten.clear();
        for (target, hash) in &hashes {
            let Some(entry) = lock.section_mut(&resolved.label).remove(hash) else {
                bail!(
                    "lock section `{}` has no entry for {target}; nothing was changed",
                    resolved.label
                );
            };
            forgotten.push((hash.clone(), entry.id));
        }
        Ok(())
    })?;
    if format.is_json() {
        rbx_core::output::emit(&Forgotten {
            schema_version: SCHEMA_VERSION,
            forgotten,
        })?;
    } else {
        for (hash, id) in &forgotten {
            println!(
                "forgot {hash}: asset {id} stays on Roblox (an asset cannot be deleted), the \
                 lock no longer names it"
            );
        }
    }
    Ok(())
}

pub fn import_asphalt(g: &Global, format: OutputFormat, config: &Path) -> Result<()> {
    let loaded = load(g)?;
    let resolved = who(g, &loaded)?;
    let asphalt_root = match config.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => std::path::PathBuf::from("."),
    };
    let import = rbx_assets::asphalt::import(config, &asphalt_root, &Kinds::builtin())?;
    let mut added = 0;
    let mut merged = 0;
    store(&loaded).update(&mut |lock| {
        (added, merged) = (0, 0);
        let section = lock.section_mut(&resolved.label);
        for (hash, entry) in &import.entries {
            match section.get_mut(hash) {
                None => {
                    section.insert(hash.clone(), entry.clone());
                    added += 1;
                }
                Some(existing) => {
                    for &id in std::iter::once(&entry.id).chain(&entry.also) {
                        if existing.id != id && !existing.also.contains(&id) {
                            existing.also.push(id);
                            merged += 1;
                        }
                    }
                    if existing.path.is_none() {
                        existing.path = entry.path.clone();
                    }
                }
            }
        }
        Ok(())
    })?;

    let existing = write_existing(&loaded, &import.existing)?;

    #[derive(Serialize)]
    struct Doc<'a> {
        schema_version: u32,
        label: &'a str,
        added: usize,
        merged_ids: usize,
        report: &'a rbx_assets::asphalt::ImportReport,
        existing: &'a ExistingWritten,
    }
    let r = &import.report;
    if format.is_json() {
        rbx_core::output::emit(&Doc {
            schema_version: SCHEMA_VERSION,
            label: &resolved.label,
            added,
            merged_ids: merged,
            report: r,
            existing: &existing,
        })?;
    } else {
        print_existing(&existing);
        println!(
            "Read {} lock line(s) over {} input(s): {} distinct content(s), {} found in the \
             working tree.",
            r.lines, r.inputs, r.entries, r.with_path
        );
        println!(
            "Lock section `{}`: {added} entr(ies) added, {merged} extra id(s) kept in `also`.",
            resolved.label
        );
        for (hash, ids) in &r.conflicts {
            println!(
                "  one content, several ids: {hash} -> {} (the first kept, all recorded)",
                ids.iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        for (hash, what) in &r.recipe_conflicts {
            println!("  one content, two recipes: {hash}: {what}");
        }
        if !r.skipped.is_empty() {
            println!(
                "Left out ({}), still in the asphalt lock: kinds this tool does not upload.",
                r.skipped.len()
            );
            for (hash, why) in r.skipped.iter().take(10) {
                println!("  {hash}: {why}");
            }
        }
        println!("Moderation states are not known yet: `rbx-assets moderation` reads them.");
    }
    Ok(())
}

/// What became of asphalt's `web` ids.
#[derive(Debug, Default, Serialize)]
struct ExistingWritten {
    /// Keys added to an input's `existing` table.
    written: usize,
    /// `(input, key, id kept, asphalt's id)`: the key was there with another
    /// id, which is kept.
    kept: Vec<(String, String, u64, u64)>,
    /// `(input, key, file, asphalt's id)`: a file here gives the key too.
    /// asphalt lets the file win without a word; the file wins here as well,
    /// and the id is not written, since codegen refuses a key given twice.
    shadowed: Vec<(String, String, String, u64)>,
    /// Asphalt inputs with no input of that name and a `codegen` table here:
    /// their ids, to place by hand.
    unplaced: BTreeMap<String, BTreeMap<String, u64>>,
}

/// Add asphalt's `web` ids to the `existing` table of the input of the same
/// name, keeping the file's comments and layout.
fn write_existing(
    loaded: &crate::config::Loaded,
    existing: &BTreeMap<String, BTreeMap<String, u64>>,
) -> Result<ExistingWritten> {
    let mut out = ExistingWritten::default();
    if existing.is_empty() {
        return Ok(out);
    }
    let text = std::fs::read_to_string(&loaded.path)?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .with_context(|| format!("reading {}", loaded.path.display()))?;
    let project = loaded.project()?;
    for (name, keys) in existing {
        let target = loaded
            .config
            .inputs
            .get(name)
            .filter(|i| i.codegen.is_some());
        let files = match (target, project.inputs.iter().find(|i| &i.name == name)) {
            (Some(config), Some(spec)) => rbx_assets::codegen::file_keys(
                &project,
                spec,
                config.codegen.as_ref().is_some_and(|c| c.strip_extensions),
            )?,
            _ => BTreeMap::new(),
        };
        let table = target.and_then(|_| {
            doc.get_mut("inputs")
                .and_then(|t| t.get_mut(name.as_str()))
                .and_then(|t| t.as_table_like_mut())
        });
        let Some(table) = table else {
            out.unplaced.insert(name.clone(), keys.clone());
            continue;
        };
        if table.get("existing").is_none() {
            table.insert(
                "existing",
                toml_edit::Item::Value(toml_edit::InlineTable::new().into()),
            );
        }
        let Some(present) = table
            .get_mut("existing")
            .and_then(|e| e.as_table_like_mut())
        else {
            bail!("[inputs.{name}] existing is not a table");
        };
        for (key, &id) in keys {
            if let Some(file) = files.get(key) {
                out.shadowed
                    .push((name.clone(), key.clone(), file.clone(), id));
                continue;
            }
            match present.get(key).and_then(|v| v.as_integer()) {
                Some(current) if current as u64 == id => {}
                Some(current) => {
                    out.kept
                        .push((name.clone(), key.clone(), current as u64, id));
                }
                None => {
                    present.insert(key, toml_edit::value(id as i64));
                    out.written += 1;
                }
            }
        }
    }
    if out.written > 0 {
        std::fs::write(&loaded.path, doc.to_string())?;
    }
    Ok(out)
}

fn print_existing(e: &ExistingWritten) {
    if e.written > 0 {
        println!(
            "{} id(s) from asphalt `web` tables written to `existing` (codegen only, never \
             uploaded).",
            e.written
        );
    }
    for (input, key, kept, theirs) in &e.kept {
        println!("  [inputs.{input}] existing `{key}` stays {kept}; asphalt says {theirs}");
    }
    for (input, key, file, id) in &e.shadowed {
        println!(
            "  [inputs.{input}] `web` id {id} for `{key}` skipped: the file {file} gives that \
             key (asphalt let the file win too)"
        );
    }
    for (input, keys) in &e.unplaced {
        println!(
            "asphalt input `{input}` has `web` ids and no input of that name with a `codegen` \
             table here. To keep them in its module, add to its input:"
        );
        let pairs: Vec<String> = keys
            .iter()
            .map(|(k, id)| format!("{} = {id}", toml_edit::Key::new(k.as_str())))
            .collect();
        println!("  existing = {{ {} }}", pairs.join(", "));
    }
}
