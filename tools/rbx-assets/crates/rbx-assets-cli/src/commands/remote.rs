//! Commands that read or change assets already uploaded: `moderation`,
//! `rename`, `whois`.

use std::collections::BTreeMap;

use anyhow::{bail, Result};
use colored::Colorize;
use rbx_assets::engine::Engine;
use rbx_assets::lock::LockStore;
use rbx_assets::naming::Naming;
use rbx_assets::whois::{self, Details, PublicHosts};
use rbx_core::generated::Drift;
use rbx_core::output::{OutputFormat, SCHEMA_VERSION};
use serde::Serialize;

use super::{client, has_key, load, store, today, who};
use crate::print;
use crate::Global;

#[derive(Serialize)]
struct Row {
    hash: String,
    id: u64,
    state: Option<String>,
    since: Option<String>,
    files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unreadable: Option<String>,
}

pub async fn moderation(g: &Global, format: OutputFormat) -> Result<()> {
    let loaded = load(g)?;
    let resolved = who(g, &loaded)?;
    let store = store(&loaded);
    let mut lock = store.load()?;
    let index = loaded.project()?.index()?;
    let mut unreadable: BTreeMap<u64, String> = BTreeMap::new();

    if has_key(g) {
        let client = client(g)?;
        let day = today();
        let mut read = 0;
        if let Some(section) = lock.creators.get_mut(&resolved.label) {
            for entry in section.values_mut().filter(|e| !e.is_approved()) {
                match client.get(entry.id).await {
                    Ok(record) => {
                        if let Some(state) = record.moderation {
                            entry.observe(state, &day);
                        }
                        read += 1;
                    }
                    Err(e) => {
                        unreadable.insert(entry.id, format!("{e:#}"));
                    }
                }
            }
        }
        store.save(&lock)?;
        format.note(format!("{read} entr(ies) read again"));
    } else {
        eprintln!(
            "{} no API key: the lock as last written, nothing read again",
            "warning:".yellow()
        );
    }

    let rows: Vec<Row> = lock
        .section(&resolved.label)
        .into_iter()
        .flatten()
        .filter(|(_, e)| !e.is_approved())
        .map(|(hash, e)| Row {
            hash: hash.clone(),
            id: e.id,
            state: e.moderation.as_ref().map(|m| m.to_string()),
            since: e.since.clone(),
            files: index.get(hash).cloned().unwrap_or_default(),
            unreadable: unreadable.get(&e.id).cloned(),
        })
        .collect();

    #[derive(Serialize)]
    struct Doc<'a> {
        schema_version: u32,
        label: &'a str,
        not_approved: &'a [Row],
    }
    if format.is_json() {
        rbx_core::output::emit(&Doc {
            schema_version: SCHEMA_VERSION,
            label: &resolved.label,
            not_approved: &rows,
        })?;
    } else if rows.is_empty() {
        println!(
            "{} every entry of lock section `{}` is Approved.",
            "✓".green(),
            resolved.label
        );
    } else {
        println!(
            "{:<16} {:<12} {:<11} {:<16} file",
            "id", "state", "since", "hash"
        );
        for row in &rows {
            println!(
                "{:<16} {:<12} {:<11} {:<16} {}",
                row.id,
                row.state.as_deref().unwrap_or("unknown"),
                row.since.as_deref().unwrap_or("-"),
                &row.hash[..row.hash.len().min(16)],
                row.files
                    .first()
                    .map(String::as_str)
                    .unwrap_or("(no file here)")
            );
            if let Some(why) = &row.unreadable {
                println!("    {} {why}", "unreadable:".red());
            }
        }
    }
    if rows.is_empty() {
        Ok(())
    } else {
        Err(Drift::new(format!("{} entr(ies) not Approved", rows.len())).into())
    }
}

pub async fn rename(g: &Global, format: OutputFormat, dry_run: bool, yes: bool) -> Result<()> {
    let loaded = load(g)?;
    let resolved = who(g, &loaded)?;
    let naming = loaded.naming()?;
    let lock = store(&loaded).load()?;
    let client = client(g)?;
    let entries: Vec<(String, u64, String)> = lock
        .section(&resolved.label)
        .into_iter()
        .flatten()
        .map(|(hash, e)| (hash.clone(), e.id, e.kind.clone()))
        .collect();

    // Read each first, so an asset already named is not written again.
    let mut todo = Vec::new();
    for (hash, id, kind) in &entries {
        let names = naming.names(kind, hash)?;
        let record = client.get(*id).await?;
        if record.display_name.as_deref() != Some(names.display_name.as_str())
            || record.description.as_deref() != Some(names.description.as_str())
        {
            todo.push((*id, names, record.display_name));
        }
    }

    #[derive(Serialize)]
    struct Doc {
        schema_version: u32,
        dry_run: bool,
        to_rename: Vec<u64>,
        already_named: usize,
    }
    let doc = Doc {
        schema_version: SCHEMA_VERSION,
        dry_run,
        to_rename: todo.iter().map(|(id, _, _)| *id).collect(),
        already_named: entries.len() - todo.len(),
    };
    if !format.is_json() {
        for (id, names, old) in &todo {
            println!(
                "  {id}: \"{}\" -> \"{}\"",
                old.as_deref().unwrap_or(""),
                names.display_name
            );
        }
        println!(
            "{} to rename, {} already named.",
            todo.len(),
            entries.len() - todo.len()
        );
    }
    if dry_run || todo.is_empty() {
        if format.is_json() {
            rbx_core::output::emit(&doc)?;
        }
        return Ok(());
    }
    if !yes {
        if !format.may_prompt() {
            bail!("refusing to rename without a confirmation: pass --yes, or --dry-run");
        }
        rbx_core::confirm::confirm_always(&format!("Rename {} asset(s)?", todo.len()), false)?;
    }
    let engine = Engine::new(client, resolved.require()?);
    for (id, names, _) in &todo {
        engine.rename(*id, names).await?;
        format.note(format!("  renamed {id}"));
    }
    if format.is_json() {
        rbx_core::output::emit(&doc)?;
    }
    Ok(())
}

pub async fn whois(
    g: &Global,
    format: OutputFormat,
    ids: Vec<u64>,
    all: bool,
    details: bool,
) -> Result<()> {
    let loaded = load(g)?;
    let lock = store(&loaded).load()?;
    let index = loaded.project()?.index()?;
    let ids: Vec<u64> = if all {
        let mut all_ids: Vec<u64> = lock
            .creators
            .values()
            .flat_map(|s| s.values())
            .flat_map(|e| std::iter::once(e.id).chain(e.also.iter().copied()))
            .collect();
        all_ids.sort_unstable();
        all_ids.dedup();
        all_ids
    } else {
        ids
    };
    let client = if has_key(g) { Some(client(g)?) } else { None };
    let mode = if !all || details {
        Details::Always
    } else {
        Details::Flagged
    };
    let found = whois::whois(
        &ids,
        &lock,
        &loaded.config.sources,
        &index,
        client.as_ref(),
        mode,
        &PublicHosts::default(),
    )
    .await;
    let flagged = found.iter().filter(|w| w.flagged).count();

    #[derive(Serialize)]
    struct Doc<'a> {
        schema_version: u32,
        assets: &'a [whois::Whois],
    }
    if format.is_json() {
        rbx_core::output::emit(&Doc {
            schema_version: SCHEMA_VERSION,
            assets: &found,
        })?;
    } else if all {
        for w in found.iter().filter(|w| w.flagged) {
            show(w);
        }
        println!("{} id(s) swept, {flagged} flagged.", found.len());
    } else {
        for w in &found {
            show(w);
        }
    }
    if flagged > 0 {
        Err(Drift::new(format!("{flagged} id(s) Blocked or Rejected")).into())
    } else {
        Ok(())
    }
}

fn show(w: &whois::Whois) {
    let head = if w.flagged {
        format!("{} {}", w.id, "FLAGGED".red().bold())
    } else {
        w.id.to_string()
    };
    println!("{}", head.bold());
    match &w.lock {
        Some(l) => {
            println!(
                "  lock     section `{}`, {} {}, hash {}",
                l.label,
                l.entry.kind,
                l.entry.recipe(),
                l.hash
            );
            println!(
                "           uploaded {}, path at upload {}, last state {}",
                l.entry.uploaded.as_deref().unwrap_or("unknown"),
                l.entry.path.as_deref().unwrap_or("unknown"),
                print::state(l.entry.moderation.as_ref())
            );
        }
        None => println!("  lock     not in the lock"),
    }
    match &w.source {
        Some((id, Some(info))) => println!(
            "  source   {id}: {}, licence {}{}",
            info.name,
            info.licence,
            info.url
                .as_deref()
                .map(|u| format!(", {u}"))
                .unwrap_or_default()
        ),
        Some((id, None)) => println!("  source   {id} (no [sources] entry describes it)"),
        None => println!("  source   unknown"),
    }
    if w.lock.is_some() {
        if w.files.is_empty() {
            println!("  files    no file with this content in the working tree");
        } else {
            println!("  files    {}", w.files.join(", "));
        }
    }
    match (&w.cloud.value, &w.cloud.unavailable) {
        (Some(c), _) => println!(
            "  cloud    {}, {}, named \"{}\"",
            c.moderation.as_deref().unwrap_or("no state"),
            c.state.as_deref().unwrap_or("no state"),
            c.display_name.as_deref().unwrap_or("")
        ),
        (None, Some(why)) => println!("  cloud    unavailable: {why}"),
        _ => {}
    }
    match (&w.thumbnail.value, &w.thumbnail.unavailable) {
        (Some(t), _) => println!("  public   thumbnail {}", t.state),
        (None, Some(why)) => println!("  public   thumbnail unavailable: {why}"),
        _ => {}
    }
    match (&w.details.value, &w.details.unavailable) {
        (Some(d), _) => println!(
            "  details  \"{}\", type {}, creator {}, created {}",
            d.name,
            d.asset_type_id,
            d.creator
                .as_ref()
                .map(|c| format!("{} {} ({})", c.creator_type, c.target_id, c.name))
                .unwrap_or_else(|| "unknown".into()),
            d.created.as_deref().unwrap_or("unknown")
        ),
        (None, Some(why)) => println!("  details  {why}"),
        _ => {}
    }
}
