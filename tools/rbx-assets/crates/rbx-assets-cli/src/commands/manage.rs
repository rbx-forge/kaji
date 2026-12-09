//! Commands that touch only local files: `init`, `forget`, `import asphalt`.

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

    #[derive(Serialize)]
    struct Doc<'a> {
        schema_version: u32,
        label: &'a str,
        added: usize,
        merged_ids: usize,
        report: &'a rbx_assets::asphalt::ImportReport,
    }
    let r = &import.report;
    if format.is_json() {
        rbx_core::output::emit(&Doc {
            schema_version: SCHEMA_VERSION,
            label: &resolved.label,
            added,
            merged_ids: merged,
            report: r,
        })?;
    } else {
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
