//! The lines a person reads. Under `--json` none of this runs: the plan or
//! the report is the document.

use colored::Colorize;
use rbx_assets::plan::{Action, Plan, Target, UploadReason};
use rbx_assets::ModerationState;

use crate::context::Resolved;

pub fn kib(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    }
}

pub fn state(state: Option<&ModerationState>) -> String {
    match state {
        Some(ModerationState::Approved) => "Approved".green().to_string(),
        Some(ModerationState::Rejected) => "Rejected".red().to_string(),
        Some(other) => other.as_str().yellow().to_string(),
        None => "unknown".yellow().to_string(),
    }
}

/// The plan, as `sync` and `sync --dry-run` show it.
pub fn plan(plan: &Plan, who: &Resolved) {
    match plan.target {
        Target::Cloud => {
            let creator = match who.creator {
                Some(c) => format!("{c} (from {})", who.from),
                None => "unresolved".red().to_string(),
            };
            println!(
                "{} upload to Roblox for {creator}, lock section `{}`",
                "Plan:".bold(),
                plan.creator.label
            );
            let b = &plan.policy.batching;
            let mut sizes = format!("batches of {}", b.size);
            for (input, size) in &b.per_input {
                sizes.push_str(&format!(", `{input}` {size}"));
            }
            println!(
                "Policy: {sizes}; each batch waits for `{}` (at most {} s)",
                b.wait, b.timeout_secs
            );
            // Every distinct name sent, per kind; the constant policy gives one.
            let mut names = std::collections::BTreeMap::new();
            for item in &plan.items {
                if let Some(n) = &item.names {
                    names
                        .entry(item.kind.as_str())
                        .or_insert_with(std::collections::BTreeSet::new)
                        .insert((n.display_name.as_str(), n.description.as_str()));
                }
            }
            for (kind, set) in names {
                if set.len() == 1 {
                    let (name, description) = set.first().copied().unwrap_or_default();
                    println!("Names: {kind} assets as \"{name}\" / \"{description}\"");
                } else {
                    println!(
                        "Names: {kind} assets under {} names (one per asset)",
                        set.len()
                    );
                }
            }
        }
        Target::Local => println!(
            "{} copy into Studio's content folder, nothing uploaded; lock section `{}` gives \
             the cloud ids kept",
            "Plan:".bold(),
            plan.creator.label
        ),
    }

    let mut batch_of = vec![0usize; plan.items.len()];
    for (n, batch) in plan.batches.iter().enumerate() {
        for &i in batch {
            batch_of[i] = n + 1;
        }
    }
    let mut approved = 0;
    for (i, item) in plan.items.iter().enumerate() {
        let more = if item.paths.len() > 1 {
            format!(" (+{} same content)", item.paths.len() - 1)
        } else {
            String::new()
        };
        match &item.action {
            Action::Upload { reason } => {
                let why = match reason {
                    UploadReason::New => "new",
                    UploadReason::RecipeChanged => "recipe changed",
                };
                println!(
                    "  {} {}{more}  {} {}, {}, {why}, batch {}",
                    "upload ".cyan(),
                    item.path(),
                    item.kind,
                    item.recipe,
                    kib(item.bytes),
                    batch_of[i]
                );
            }
            Action::CopyLocal => println!(
                "  {} {}{more}  {}, {}",
                "copy   ".cyan(),
                item.path(),
                item.kind,
                kib(item.bytes)
            ),
            Action::Unchanged { id, moderation } => {
                if moderation.as_ref() == Some(&ModerationState::Approved) {
                    approved += 1;
                } else {
                    println!(
                        "  {} {}{more}  id {id}, {}: read again first",
                        "pending".yellow(),
                        item.path(),
                        state(moderation.as_ref())
                    );
                }
            }
            Action::Blocked { why } => {
                println!("  {} {}{more}  {why}", "blocked".red(), item.path())
            }
            Action::Rejected { id } => println!(
                "  {} {}{more}  asset {id} was rejected by moderation; replace the file, then \
                 `rbx-assets forget {}`",
                "blocked".red(),
                item.path(),
                item.hash
            ),
        }
    }

    let blocked = plan.blocked().len();
    match plan.target {
        Target::Cloud => println!(
            "{} at most {} upload(s) in {} batch(es), {}; {} unchanged ({approved} approved); \
             {blocked} blocked; {} orphan entr(ies) kept",
            "Totals:".bold(),
            plan.uploads(),
            plan.batches.len(),
            kib(plan.upload_bytes()),
            plan.unchanged(),
            plan.orphans.len()
        ),
        Target::Local => println!(
            "{} {} cop(ies); {} with a cloud id; {blocked} blocked",
            "Totals:".bold(),
            plan.copies(),
            plan.unchanged()
        ),
    }
    for warning in &plan.warnings {
        eprintln!("{} {warning}", "warning:".yellow());
    }
}
