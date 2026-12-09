//! The `rbx-assets` command line: a thin layer over the `rbx-assets` library.
//!
//! This crate reads `rbxassets.toml`, resolves the creator and the key, prints,
//! asks, and maps outcomes to exit codes. Everything that decides what is
//! uploaded, and how, is the library's: another tool gets the same behaviour
//! by building a `Project` in code.
//!
//! Exit codes: 0 done or clean; 1 an error, a refusal, or a sync stopped
//! partway; 2 `check`, `codegen --check`, `moderation` or `whois` found
//! something to act on.

mod commands;
pub mod config;
pub mod context;
mod print;

use std::fmt;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "rbx-assets",
    version,
    about = "Upload a Roblox game's images, sounds and models once per content, in moderated batches",
    long_about = "Upload the files rbxassets.toml names to Roblox through Open Cloud, once per \
                  content, in batches whose moderation is awaited before the next one, and \
                  record each id in rbxassets.lock.toml. Every asset gets the same neutral \
                  name. `sync --dry-run` prints exactly what `sync` sends.\n\n\
                  Per-command help: `rbx-assets <command> --help`."
)]
pub struct Cli {
    #[command(flatten)]
    pub global: Global,

    #[command(subcommand)]
    pub command: Command,
}

/// The flags every command takes.
#[derive(clap::Args, Clone)]
pub struct Global {
    /// Path to rbxassets.toml. Its folder is the project root.
    #[arg(long, global = true, default_value = config::CONFIG_FILE)]
    pub config: PathBuf,

    /// Env in rbxplace.toml whose owner uploads.
    #[arg(long, short = 'e', global = true)]
    pub env: Option<String>,

    /// Path to rbxplace.toml.
    #[arg(long, global = true, default_value = rbx_core::places::PLACES_FILE)]
    pub places: PathBuf,

    /// Open Cloud API key, with `asset:read` and `asset:write`.
    // `hide_env_values` keeps the key out of `--help`.
    #[arg(
        long,
        short = 'a',
        env = "RBX_API_KEY",
        hide_env_values = true,
        global = true
    )]
    pub api_key: Option<String>,

    /// Print one JSON document on stdout instead of the lines for reading.
    #[arg(long, global = true)]
    pub json: bool,
}

/// Hand-written: the derive would print the key.
impl fmt::Debug for Global {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Global")
            .field("config", &self.config)
            .field("env", &self.env)
            .field("places", &self.places)
            .field(
                "api_key",
                &if self.api_key.is_some() {
                    "Some(<redacted>)"
                } else {
                    "None"
                },
            )
            .field("json", &self.json)
            .finish()
    }
}

impl fmt::Debug for Cli {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cli")
            .field("global", &self.global)
            .field("command", &self.command)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TargetArg {
    Cloud,
    Local,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Write rbxassets.toml with every default spelled out.
    Init {
        /// Replace an existing file.
        #[arg(long)]
        force: bool,
    },

    /// Plan, print, ask, then upload in batches and regenerate the modules.
    ///
    /// Entries uploaded before and not yet Approved are read first; a
    /// Rejected one refuses the run. Each batch's moderation is awaited before
    /// the next; the run stops at the first rejection.
    Sync {
        /// Print the plan and send nothing.
        #[arg(long)]
        dry_run: bool,
        /// Batch size for this run, replacing every configured size.
        #[arg(long, value_name = "N")]
        batch: Option<usize>,
        /// Only these inputs, or files matching these globs. Repeatable.
        #[arg(long, value_name = "INPUT_OR_GLOB")]
        only: Vec<String>,
        /// Like --only, with the paths read from a file: one per line, blank
        /// lines and `#` comments ignored, `-` for stdin. Repeatable; adds to
        /// --only.
        #[arg(long, value_name = "FILE")]
        only_from: Vec<PathBuf>,
        /// Save the plan as JSON.
        #[arg(long, value_name = "FILE")]
        plan_out: Option<PathBuf>,
        /// Send exactly a plan saved with --plan-out; refused if a file changed.
        #[arg(long, value_name = "FILE", conflicts_with_all = ["only", "only_from", "batch"])]
        plan: Option<PathBuf>,
        /// Upload without asking first.
        #[arg(short = 'y', long)]
        yes: bool,
        /// `local` copies the files into Studio's content folder and uploads nothing.
        #[arg(long, value_enum, default_value_t = TargetArg::Cloud)]
        target: TargetArg,
        /// Studio's content folder, for --target local.
        #[arg(long, value_name = "DIR")]
        content_dir: Option<PathBuf>,
    },

    /// Offline publish gate: exit 2 when anything is not ready.
    ///
    /// A file not uploaded, a used entry not Approved, a stale module, a local
    /// Studio id in a module or a scanned folder, or a lock entry naming an
    /// undescribed source.
    Check {
        /// Read the entries that are not Approved again first (needs a key).
        #[arg(long)]
        live: bool,
    },

    /// Read every entry that is not Approved again, and print the table.
    Moderation,

    /// Give every asset of the lock the configured name and description.
    Rename {
        /// List what would change and send nothing.
        #[arg(long)]
        dry_run: bool,
        /// Rename without asking first.
        #[arg(short = 'y', long)]
        yes: bool,
    },

    /// Import ids from another tool's lock.
    #[command(subcommand)]
    Import(ImportCommand),

    /// Write the id modules, or compare them with --check.
    Codegen {
        /// Compare instead of writing; exit 2 when a module is stale.
        #[arg(long)]
        check: bool,
        /// `local` maps files without a cloud id to their local copy.
        #[arg(long, value_enum, default_value_t = TargetArg::Cloud)]
        target: TargetArg,
        /// Studio's content folder, for --target local.
        #[arg(long, value_name = "DIR")]
        content_dir: Option<PathBuf>,
    },

    /// Drop entries from the lock, by hash or by file, and print their ids.
    ///
    /// Nothing is sent. For a content rejected by moderation, once the file
    /// is replaced.
    Forget {
        #[arg(required = true, value_name = "HASH_OR_PATH")]
        targets: Vec<String>,
    },

    /// Who and what an asset id is: lock, source, files, Open Cloud and the
    /// public endpoints. Exit 2 when one is Blocked or Rejected.
    Whois {
        #[arg(value_name = "ID", required_unless_present = "all")]
        ids: Vec<u64>,
        /// Every id in the lock.
        #[arg(long, conflicts_with = "ids")]
        all: bool,
        /// With --all, read the public details of every id, not only flagged ones.
        #[arg(long, requires = "all")]
        details: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum ImportCommand {
    /// Read asphalt.toml and the asphalt.lock.toml beside it.
    Asphalt {
        /// Path to asphalt.toml.
        // Not `config`: that id is the global --config, and clap would merge them.
        #[arg(default_value = "asphalt.toml", value_name = "ASPHALT_TOML")]
        asphalt: PathBuf,
    },
}

pub async fn run(cli: Cli) -> Result<()> {
    commands::run(cli).await
}
