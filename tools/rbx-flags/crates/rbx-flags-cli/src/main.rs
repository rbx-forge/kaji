//! The `rbx-flags` binary: the parser, the output and the exit codes. What
//! the tool does lives in the `rbx-flags` library, which knows nothing of a
//! command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use colored::Colorize;
use serde::Serialize;
use serde_json::Value as Json;

use rbx_core::output::{OutputFormat, SCHEMA_VERSION};
use rbx_flags::config::StudioRunning;
use rbx_flags::names::NameCheck;
use rbx_flags::plan::{Action, Done, Plan, Why};
use rbx_flags::served::{self, ServedRow};
use rbx_flags::time::Utc;
use rbx_flags::{Error, Machine, Options, Project, Shown, Snapshot, CONFIG_FILE};

#[derive(Parser, Debug)]
#[command(
    name = "rbx-flags",
    version,
    about = "Set Roblox Studio's local fast flags and beta features from a project file",
    long_about = "Set Roblox Studio's local fast flags and beta features from rbxflags.toml, a \
                  file the project commits. The flags go to \
                  %LOCALAPPDATA%\\Roblox\\ClientSettings\\ClientAppSettings.json, which Studio \
                  reads at start; the betas to Studio's registry key. Keys rbx-flags did not \
                  write are kept. Roblox Studio only: no claim is made about the Roblox \
                  Player. Windows only for now."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,

    /// The project file.
    #[arg(long, global = true, default_value = CONFIG_FILE, value_name = "PATH")]
    config: PathBuf,

    /// Print one JSON document on stdout instead of the lines for reading.
    /// Notes and warnings stay on stderr.
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Write rbxflags.toml, every policy key spelled out with its meaning.
    Init,
    /// Write the project's flags and betas on this machine.
    ///
    /// Prints the plan, then writes it. Keys of the flags file that
    /// rbx-flags did not write are kept; the ones it wrote for a project that
    /// no longer declares them are put back as they were.
    Apply {
        /// Print the plan and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Overwrite a flag or a beta changed by hand since rbx-flags wrote it.
        #[arg(long)]
        force: bool,
        /// Replace the project's `studio_running` policy for this run.
        #[arg(long, value_enum, value_name = "POLICY")]
        studio_running: Option<RunningArg>,
    },
    /// Compare this machine with the project and write nothing.
    ///
    /// Exit code 0: in step. 3: something differs (`rbx-flags apply` fixes
    /// what it can). 1: could not answer.
    Check {
        /// Also fetch the values Roblox serves for Studio's flags, and say
        /// which forced flags Roblox now serves the same value for.
        #[arg(long)]
        online: bool,
    },
    /// Show the flags file and, with --betas, every beta, as they are.
    Show {
        /// List every beta feature Studio knows, and whether it is on.
        #[arg(long)]
        betas: bool,
    },
    /// Put back every flag and beta rbx-flags wrote, as they were before.
    Reset {
        /// Print the plan and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Also put back a flag or a beta changed by hand since rbx-flags
        /// wrote it.
        #[arg(long)]
        force: bool,
        /// What to do while Studio runs: refuse (the default) or write the
        /// flags alone.
        #[arg(long, value_enum, value_name = "POLICY")]
        studio_running: Option<RunningArg>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum RunningArg {
    Refuse,
    SkipBetas,
}

impl From<RunningArg> for StudioRunning {
    fn from(arg: RunningArg) -> Self {
        match arg {
            RunningArg::Refuse => StudioRunning::Refuse,
            RunningArg::SkipBetas => StudioRunning::SkipBetas,
        }
    }
}

/// Said wherever a beta is written: the account's cloud copy exists and is
/// not touched.
const CLOUD_NOTE: &str = "Studio also keeps a copy of the betas with your account online. \
                          rbx-flags writes the registry only; whether the online copy takes \
                          over at the next start was not measured.";

/// The exit code of a `check` that found drift.
///
/// Not 2: clap exits 2 on a command line it cannot parse, and a launcher that
/// runs `apply` on 2 would then run it after a typo too.
const DRIFT_EXIT_CODE: u8 = 3;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let format = OutputFormat::from_json_flag(cli.json);
    if format.is_json() {
        colored::control::set_override(false);
    }
    match run(&cli, format) {
        Ok(code) => code,
        Err(error) => {
            let text = match error.downcast_ref::<Error>() {
                Some(known) => worded(known),
                None => format!("{error:#}"),
            };
            if format.is_json() {
                let _ = rbx_core::output::emit(&Stopped {
                    schema_version: SCHEMA_VERSION,
                    error: text.clone(),
                });
            }
            eprintln!("{} {text}", "error:".red().bold());
            ExitCode::FAILURE
        }
    }
}

/// A library error, with what to do about it in command-line terms.
fn worded(error: &Error) -> String {
    let hint = match error {
        Error::StudioRunning => {
            "close every Studio, or set `studio_running = \"skip-betas\"` (or pass \
             `--studio-running skip-betas`) to write the flags alone"
        }
        Error::HandEdited => "change the project file to match, or pass --force to overwrite it",
        Error::ChangedMeanwhile(_) => "run it again",
        _ => return error.to_string(),
    };
    format!("{error}. To go on: {hint}.")
}

/// The document of a run that stopped on an error.
#[derive(Serialize)]
struct Stopped {
    schema_version: u32,
    error: String,
}

fn run(cli: &Cli, format: OutputFormat) -> Result<ExitCode> {
    match &cli.command {
        Command::Init => init(&cli.config, format),
        Command::Apply {
            dry_run,
            force,
            studio_running,
        } => {
            let project = load(&cli.config)?;
            let options = Options {
                force: *force,
                studio_running: studio_running.map(Into::into),
            };
            write(format, *dry_run, |machine, snap, now| {
                warn_project(&project);
                rbx_flags::plan_apply(&project, snap, options, now)
                    .map(|plan| (plan, names_warning(machine, &project)))
            })
        }
        Command::Reset {
            dry_run,
            force,
            studio_running,
        } => {
            let options = Options {
                force: *force,
                studio_running: studio_running.map(Into::into),
            };
            write(format, *dry_run, |_, snap, now| {
                rbx_flags::plan_reset(snap, options, now).map(|plan| (plan, None))
            })
        }
        Command::Check { online } => check(&cli.config, *online, format),
        Command::Show { betas } => show(&cli.config, *betas, format),
    }
}

fn load(path: &Path) -> Result<Project> {
    if !path.exists() {
        bail!(
            "no {} here. `rbx-flags init` writes one, or pass --config <path>",
            path.display()
        );
    }
    Ok(Project::load(path)?)
}

fn machine() -> Result<Box<dyn Machine>> {
    Ok(rbx_flags::this_machine()?)
}

fn init(path: &Path, format: OutputFormat) -> Result<ExitCode> {
    if path.exists() {
        bail!("{} already exists: nothing was written", path.display());
    }
    std::fs::write(path, rbx_flags::TEMPLATE)
        .with_context(|| format!("could not write {}", path.display()))?;
    if format.is_json() {
        rbx_core::output::emit(&serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "written": path,
        }))?;
    } else {
        println!(
            "Wrote {}. Add the flags and betas the project needs, then `rbx-flags apply`.",
            path.display()
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn warn_project(project: &Project) {
    for warning in rbx_flags::project_warnings(project) {
        eprintln!("{} {warning}", "warning:".yellow().bold());
    }
}

/// The name check as a warning; a failure to check is a warning too.
fn names_warning(machine: &dyn Machine, project: &Project) -> Option<NameCheck> {
    match rbx_flags::check_names(machine, project) {
        Ok(Some(check)) => {
            if !check.unknown.is_empty() {
                eprintln!(
                    "{} not found in Studio {}: {}. A misspelled or retired flag does nothing. \
                     A flag Roblox stores under a version suffix can also show here.",
                    "warning:".yellow().bold(),
                    check.version,
                    check.unknown.join(", ")
                );
            }
            Some(check)
        }
        Ok(None) => {
            eprintln!(
                "{} no installed Studio recorded: the flag names were not checked",
                "warning:".yellow().bold()
            );
            None
        }
        Err(error) => {
            eprintln!(
                "{} the flag names were not checked: {error}",
                "warning:".yellow().bold()
            );
            None
        }
    }
}

/// The document of `apply` and `reset`.
#[derive(Serialize)]
struct WriteDocument<'a> {
    schema_version: u32,
    dry_run: bool,
    #[serde(flatten)]
    plan: &'a Plan,
    names: Option<&'a NameCheck>,
    /// What was written, also when the run stopped part way.
    done: Option<&'a Done>,
    /// Why the run stopped, after writing what `done` says.
    error: Option<String>,
}

/// Plans, prints the plan, and writes it unless this is a dry run.
fn write(
    format: OutputFormat,
    dry_run: bool,
    make: impl FnOnce(&dyn Machine, &Snapshot, Utc) -> rbx_flags::Result<(Plan, Option<NameCheck>)>,
) -> Result<ExitCode> {
    let machine = machine()?;
    let now = Utc::now();
    let snap = Snapshot::read(machine.as_ref())?;
    let (plan, names) = make(machine.as_ref(), &snap, now)?;
    if !format.is_json() {
        print_plan(&plan);
    }

    let refused = plan.refused;
    let (done, failure) = if dry_run || refused.is_some() || !plan.writes_anything() {
        (None, None)
    } else {
        match rbx_flags::execute(&plan, machine.as_ref(), now) {
            Ok(done) => (Some(done), None),
            Err(stopped) => (Some(stopped.done), Some(worded(&stopped.error))),
        }
    };

    if format.is_json() {
        rbx_core::output::emit(&WriteDocument {
            schema_version: SCHEMA_VERSION,
            dry_run,
            plan: &plan,
            names: names.as_ref(),
            done: done.as_ref(),
            error: failure.clone(),
        })?;
    }
    if let Some(why) = refused {
        let lead = if dry_run {
            "dry run: a run would be refused:"
        } else {
            "refused:"
        };
        eprintln!(
            "{} {} Nothing was written.",
            lead.red().bold(),
            worded(&Error::from(why))
        );
        return Ok(ExitCode::FAILURE);
    }
    if let (Some(error), Some(done)) = (&failure, &done) {
        eprintln!("{} {error}", "stopped:".red().bold());
        let mut wrote = Vec::new();
        if done.wrote_flags {
            wrote.push("the flags file".to_string());
        }
        for path in &done.removed_legacy {
            wrote.push(format!("deleted {}", path.display()));
        }
        if done.wrote_betas {
            wrote.push("the betas".to_string());
        }
        if wrote.is_empty() {
            eprintln!("Nothing was written.");
        } else {
            eprintln!("Written before it stopped: {}.", wrote.join(", "));
        }
        for backup in &done.backups {
            eprintln!("  kept a copy: {}", backup.display());
        }
        return Ok(ExitCode::FAILURE);
    }
    if dry_run {
        format.note(format!("\n{} nothing was written.", "Dry run:".bold()));
        return Ok(ExitCode::SUCCESS);
    }
    match done {
        None => format.note("\nNothing to change."),
        Some(done) => {
            for line in written_lines(&done) {
                format.note(line);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The document of `check`.
#[derive(Serialize)]
struct CheckDocument<'a> {
    schema_version: u32,
    drift: bool,
    #[serde(flatten)]
    plan: &'a Plan,
    names: Option<&'a NameCheck>,
    served: Option<&'a [ServedRow]>,
}

fn check(config: &Path, online: bool, format: OutputFormat) -> Result<ExitCode> {
    let project = load(config)?;
    let machine = machine()?;
    let snap = Snapshot::read(machine.as_ref())?;
    warn_project(&project);
    let plan = rbx_flags::plan_apply(&project, &snap, Options::default(), Utc::now())?;
    let names = names_warning(machine.as_ref(), &project);
    let served = if online {
        let document = fetch_served()?;
        Some(served::compare(&project.flags, &document)?)
    } else {
        None
    };

    let drift = plan.drift();
    if format.is_json() {
        rbx_core::output::emit(&CheckDocument {
            schema_version: SCHEMA_VERSION,
            drift,
            plan: &plan,
            names: names.as_ref(),
            served: served.as_deref(),
        })?;
    } else {
        print_plan(&plan);
        if let Some(rows) = &served {
            print_served(rows);
        }
        if drift {
            println!(
                "\n{} this machine differs from {}. `rbx-flags apply` writes what it can.",
                "Drift:".yellow().bold(),
                config.display()
            );
        } else {
            println!("\n{} with {}.", "In step".green().bold(), config.display());
        }
    }
    Ok(if drift {
        ExitCode::from(DRIFT_EXIT_CODE)
    } else {
        ExitCode::SUCCESS
    })
}

/// The values Roblox serves for Studio, from its public, unauthenticated
/// settings address.
fn fetch_served() -> Result<String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("could not start the HTTP runtime")?;
    runtime
        .block_on(async {
            let client = rbx_core::api::build_client();
            let response = rbx_core::api::execute_with_retry(|| {
                let request = client.get(served::STUDIO_SETTINGS_URL);
                async move { request.send().await.map_err(anyhow::Error::from) }
            })
            .await?;
            response.text().await.map_err(anyhow::Error::from)
        })
        .with_context(|| format!("could not fetch {}", served::STUDIO_SETTINGS_URL))
}

#[derive(Serialize)]
struct ShowDocument<'a> {
    schema_version: u32,
    #[serde(flatten)]
    shown: &'a Shown,
}

fn show(config: &Path, betas: bool, format: OutputFormat) -> Result<ExitCode> {
    // The project file is optional here: with one, each key says whether
    // the project declares it.
    let project = if config.exists() {
        Some(Project::load(config)?)
    } else {
        None
    };
    let machine = machine()?;
    let shown = rbx_flags::show(machine.as_ref(), project.as_ref(), betas)?;
    if format.is_json() {
        rbx_core::output::emit(&ShowDocument {
            schema_version: SCHEMA_VERSION,
            shown: &shown,
        })?;
        return Ok(ExitCode::SUCCESS);
    }

    let exists = if shown.file_exists {
        ""
    } else {
        " (does not exist)"
    };
    println!("{} {}{exists}", "Flags file:".bold(), shown.file.display());
    println!("  {}", read_by_line(shown.read_by));
    if shown.flags.is_empty() {
        println!("  (no flag)");
    }
    for flag in &shown.flags {
        let mut tags = vec![match flag.owner {
            rbx_flags::plan::Owner::RbxFlags => "written by rbx-flags",
            rbx_flags::plan::Owner::Foreign => "not written by rbx-flags",
        }];
        match flag.declared {
            Some(true) => tags.push("declared"),
            Some(false) => tags.push("not declared"),
            None => {}
        }
        println!("  {} = {}  ({})", flag.name, flag.value, tags.join(", "));
    }
    print_duplicates(&shown.duplicate_keys);
    print_legacy_paths(&shown.legacy_files);
    match &shown.studio {
        Some(studio) => println!(
            "{} {} ({}), {}",
            "Studio:".bold(),
            studio.version,
            studio.exe.display(),
            if shown.studio_running {
                "running"
            } else {
                "not running"
            }
        ),
        None => println!("{} no installed Studio recorded", "Studio:".bold()),
    }
    println!("{} {}", "Ledger:".bold(), shown.state_file.display());
    if let Some(betas) = &shown.betas {
        println!("{}", "Betas:".bold());
        if betas.is_empty() {
            println!("  (Studio has not listed any yet)");
        }
        for beta in betas {
            let state = if beta.enabled { "on " } else { "off" };
            let mut tags = Vec::new();
            if beta.owned {
                tags.push("set by rbx-flags");
            }
            if beta.declared == Some(true) {
                tags.push("declared");
            }
            let tags = if tags.is_empty() {
                String::new()
            } else {
                format!("  ({})", tags.join(", "))
            };
            println!("  {state} {}{tags}", beta.id);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn read_by_line(read_by: &[&str]) -> String {
    format!(
        "Read at start by {}. The Roblox Player was not measured: no claim is made about it.",
        read_by.join(", ")
    )
}

fn value(v: Option<&Json>) -> String {
    match v {
        None => "(absent)".to_string(),
        Some(v) => v.to_string(),
    }
}

fn on_off(v: Option<bool>) -> &'static str {
    match v {
        None => "(not listed)",
        Some(true) => "on",
        Some(false) => "off",
    }
}

fn label(action: Action) -> colored::ColoredString {
    let text = format!("{:<9}", format!("{action:?}").to_lowercase());
    match action {
        Action::Set | Action::Remove | Action::Restore => text.green(),
        Action::Conflict | Action::Skipped => text.red(),
        Action::Unchanged | Action::Keep | Action::Release => text.dimmed(),
    }
}

fn print_plan(plan: &Plan) {
    println!("{} {}", "Flags file:".bold(), plan.file.display());
    println!("  {}", read_by_line(plan.read_by));
    if plan.flags.is_empty() {
        println!("  (no flag)");
    }
    for row in &plan.flags {
        let line = match row.action {
            Action::Unchanged | Action::Keep | Action::Conflict | Action::Release => {
                format!("{} = {}", row.name, value(row.before.as_ref()))
            }
            _ => format!(
                "{}: {} -> {}",
                row.name,
                value(row.before.as_ref()),
                value(row.after.as_ref())
            ),
        };
        let note = match row.action {
            Action::Keep => "  (not written by rbx-flags, kept)".dimmed().to_string(),
            Action::Release => "  (changed since rbx-flags wrote it: left, and forgotten)"
                .dimmed()
                .to_string(),
            Action::Conflict => "  (changed by hand since rbx-flags wrote it)".to_string(),
            _ => String::new(),
        };
        println!("  {} {line}{note}", label(row.action));
        if matches!(row.action, Action::Set | Action::Conflict) {
            if let Some(reason) = &row.reason {
                println!("            {}", reason.dimmed());
            }
        }
    }
    if !plan.betas.is_empty() {
        println!(
            "{} HKCU\\{}\\{}",
            "Betas:".bold(),
            rbx_flags::machine::STUDIO_KEY,
            rbx_flags::machine::BETA_VALUE
        );
        for row in &plan.betas {
            let line = if row.before == row.after {
                format!("{} = {}", row.id, on_off(row.before))
            } else {
                format!(
                    "{}: {} -> {}",
                    row.id,
                    on_off(row.before),
                    on_off(row.after)
                )
            };
            println!("  {} {line}", label(row.action));
        }
        if plan
            .betas
            .iter()
            .any(|r| matches!(r.action, Action::Set | Action::Restore))
        {
            println!("  {}", CLOUD_NOTE.dimmed());
        }
    }
    let legacy: Vec<PathBuf> = plan.legacy_files.iter().map(|r| r.path.clone()).collect();
    if let Some(first) = plan.legacy_files.first() {
        print_legacy_paths(&legacy);
        match first.action {
            rbx_flags::config::Legacy::Report => println!(
                "  {} {}",
                "warning:".yellow().bold(),
                "Studio ignores a legacy file while the file above exists (measured), so it is \
                 not drift. `legacy = \"remove\"` has apply delete it, after a copy."
                    .dimmed()
            ),
            rbx_flags::config::Legacy::Remove => {
                println!("  {}", "apply deletes it, after keeping a copy".dimmed())
            }
        }
    }
    print_duplicates(&plan.duplicate_keys);
    for skipped in &plan.skipped {
        let why = match skipped.why {
            Why::StudioRunning => "Roblox Studio is running",
            Why::ChangedByHand => "changed by hand since rbx-flags wrote it",
        };
        println!("{} {}: {why}", "Skipped:".yellow().bold(), skipped.what);
    }
    if plan.removes_file {
        println!(
            "  {}",
            "rbx-flags created this file and nothing is left in it: it is deleted.".dimmed()
        );
    }
    if let Some(notice) = running_notice(plan) {
        println!("{} {notice}", "Studio is running:".yellow().bold());
    }
}

/// What a finished run says after the plan. The plan above it already said
/// whether Studio has to restart and that the betas' online copy was not
/// touched, so neither is said twice.
fn written_lines(done: &Done) -> Vec<String> {
    let mut lines = vec![format!("\n{}", "Written.".green().bold())];
    for backup in &done.backups {
        lines.push(format!("  kept a copy: {}", backup.display()));
    }
    lines
}

/// Said once per plan when a Studio runs: flags go in, betas never do.
fn running_notice(plan: &Plan) -> Option<&'static str> {
    plan.studio_running.then_some(
        "flags are written all the same, and a running Studio reads them at its next start \
         (restart it); betas are never written while Studio runs.",
    )
}

fn print_duplicates(keys: &[String]) {
    if !keys.is_empty() {
        println!(
            "{} the flags file holds {} more than once. The last value is the one shown, and a \
             write by rbx-flags keeps only that one.",
            "warning:".yellow().bold(),
            keys.join(", ")
        );
    }
}

fn print_legacy_paths(paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    println!(
        "{}",
        "Legacy flags files (left in a Studio version folder):".bold()
    );
    for path in paths {
        println!("  {}", path.display());
    }
}

fn print_served(rows: &[ServedRow]) {
    println!(
        "{} {}",
        "Served by Roblox:".bold(),
        served::STUDIO_SETTINGS_URL
    );
    for row in rows {
        let served = row
            .served
            .as_deref()
            .map_or("(not served)".to_string(), |s| format!("{s:?}"));
        let mut notes = Vec::new();
        if row.redundant {
            notes.push("Roblox serves this value: forcing it is redundant".to_string());
        }
        match row.scope {
            rbx_flags::flag::Scope::Dynamic => {
                notes.push("dynamic: Roblox may serve a new value during a session".to_string())
            }
            rbx_flags::flag::Scope::Synchronized => notes.push(
                "synchronized from the game server: a local value is likely ignored".to_string(),
            ),
            rbx_flags::flag::Scope::Fast => {}
        }
        let notes = if notes.is_empty() {
            String::new()
        } else {
            format!("  ({})", notes.join("; "))
        };
        println!(
            "  {}: forced {}, served {served}{notes}",
            row.name, row.forced
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_command_line_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn global_flags_go_before_or_after_the_command() {
        let cli =
            Cli::try_parse_from(["rbx-flags", "--json", "check", "--config", "x.toml"]).unwrap();
        assert!(cli.json);
        assert_eq!(cli.config, PathBuf::from("x.toml"));
        let cli = Cli::try_parse_from([
            "rbx-flags",
            "apply",
            "--dry-run",
            "--studio-running",
            "skip-betas",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Command::Apply {
                dry_run: true,
                studio_running: Some(RunningArg::SkipBetas),
                ..
            }
        ));
    }

    #[test]
    fn drift_has_an_exit_code_of_its_own() {
        let usage = Cli::try_parse_from(["rbx-flags", "check", "--no-such-flag"]).unwrap_err();
        assert_eq!(usage.exit_code(), 2);
        assert_eq!(DRIFT_EXIT_CODE, 3);
        assert_ne!(i32::from(DRIFT_EXIT_CODE), usage.exit_code());
        assert_ne!(ExitCode::from(DRIFT_EXIT_CODE), ExitCode::FAILURE);
    }

    #[test]
    fn refusals_are_worded_with_the_options_that_get_past_them() {
        let running = worded(&Error::StudioRunning);
        assert!(running.contains("--studio-running skip-betas"), "{running}");
        assert!(worded(&Error::HandEdited).contains("--force"));
        // Library errors carry no command-line wording of their own.
        for error in [Error::StudioRunning, Error::HandEdited] {
            assert!(!error.to_string().contains("--"), "{error}");
        }
    }

    #[test]
    fn the_running_studio_notice_is_said_by_the_plan_alone() {
        let done = Done {
            wrote_flags: true,
            backups: vec![PathBuf::from("C:/dev/scratch/backup.json")],
            ..Done::default()
        };
        let lines = written_lines(&done).join("\n");
        assert!(!lines.contains("Studio"), "{lines}");
        assert!(lines.contains("kept a copy"));
    }

    #[test]
    fn init_writes_the_template_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILE);
        let _code = init(&path, OutputFormat::Human).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), rbx_flags::TEMPLATE);
        assert!(init(&path, OutputFormat::Human).is_err());
    }
}
