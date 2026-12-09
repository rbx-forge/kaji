//! `rbx-ops sessions` : find a player's session, then read what their client
//! logged during it.
//!
//! `servers` sees an experience from the server side. This is the client side:
//! one row per player connection, with its device, its lowest frame rate and
//! peak memory, how it ended, and the client log. Roblox keeps sessions for 31
//! days.

pub mod api;
pub mod json;
pub mod model;

use anyhow::{bail, Context, Result};
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use clap::{Args, Subcommand};
use colored::Colorize;

use rbx_core::api::{require_api_key, ApiBase};
use rbx_core::output::{self, OutputFormat};
use rbx_core::GlobalFlags;

use crate::api::{SessionsApi, MAX_PAGE_SIZE};
use crate::json::{ClientLogsDocument, PlacesDocument, SessionTarget, SessionsDocument};
use crate::model::{
    severity_from_name, severity_label, ClientLog, ExitReason, OperatingSystem, Platform,
    PlaySession, PlaySessionQuery, Range, MAX_SESSIONS, TOTAL_COUNT_CAP,
};

/// How far back Roblox lets a query reach.
const RETENTION_DAYS: i64 = 31;

#[derive(Args, Debug)]
pub struct SessionsCli {
    #[command(subcommand)]
    command: Command,

    /// Override the API host. For testing against a mock server.
    #[arg(long, hide = true, global = true)]
    base_url: Option<String>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// List the places that had sessions in the last 30 days, with their versions
    Places {
        /// Write the result to stdout as one JSON document. Field names are
        /// documented in <https://rbx-forge.github.io/kaji/rbx-ops/sessions/>.
        #[arg(long)]
        json: bool,
    },

    /// Find sessions, newest first
    ///
    /// Every filter is optional and they combine with AND; a filter given
    /// several times matches any of its values. Without `--place` or
    /// `--place-id` every place of the universe is searched. Roblox returns at
    /// most 500 sessions and says how many matched: narrow the filters to see
    /// past the first 500.
    Query(Box<QueryArgs>),

    /// Show what a client logged during one session, oldest first
    ///
    /// Takes the session id alone: the place and the server it ran on are
    /// looked up from the session, since a wrong one is answered with an
    /// empty log rather than an error.
    Logs {
        /// Session id, in full. Get it from `sessions query --full`.
        session_id: String,

        /// Only this severity: `output`, `info`, `warn`, `error`.
        #[arg(long)]
        severity: Option<String>,

        /// Only lines containing this text, case-insensitive. Matched by
        /// Roblox, so it searches the whole log rather than the lines fetched.
        #[arg(long)]
        search: Option<String>,

        /// Maximum lines to fetch.
        #[arg(long, default_value_t = 200, value_parser = clap::value_parser!(u32).range(1..))]
        limit: u32,

        /// Emit CSV instead of formatted lines.
        #[arg(long)]
        csv: bool,

        /// Write the result to stdout as one JSON document. Field names are
        /// documented in <https://rbx-forge.github.io/kaji/rbx-ops/sessions/>.
        #[arg(long, conflicts_with = "csv")]
        json: bool,
    },
}

#[derive(Args, Debug, Default)]
struct QueryArgs {
    /// Sessions started after this: a duration back from now (`30m`, `6h`,
    /// `2d`, `1w`) or an RFC 3339 time. Defaults to 31 days, the most Roblox
    /// keeps.
    #[arg(long, value_name = "WHEN")]
    since: Option<String>,

    /// Sessions started before this, in the same forms as `--since`.
    #[arg(long, value_name = "WHEN")]
    until: Option<String>,

    /// Place version. Repeatable.
    #[arg(long = "version", value_name = "N")]
    versions: Vec<i64>,

    /// Session id, in full. Repeatable.
    #[arg(long = "session", value_name = "ID")]
    sessions: Vec<String>,

    /// Server job id, in full, as `servers list --full` prints it. Repeatable.
    #[arg(long = "job", value_name = "ID")]
    jobs: Vec<String>,

    /// Device kind. Repeatable.
    #[arg(long = "platform", value_enum, value_name = "KIND")]
    platforms: Vec<Platform>,

    /// Operating system. Repeatable.
    #[arg(long = "os", value_enum)]
    operating_systems: Vec<OperatingSystem>,

    /// How the session ended. Repeatable.
    #[arg(long = "exit", value_enum, value_name = "REASON")]
    exits: Vec<ExitReason>,

    /// Custom analytics event the session fired. Repeatable; any one matches.
    #[arg(long = "event", value_name = "NAME")]
    events: Vec<String>,

    /// Funnel the session took part in.
    #[arg(long)]
    funnel: Option<String>,

    /// Exact largest step reached in `--funnel`.
    #[arg(long, requires = "funnel")]
    step: Option<i32>,

    /// Lowest frame rate at or below this.
    #[arg(long, value_name = "FPS")]
    fps_below: Option<f64>,

    /// Lowest frame rate at or above this.
    #[arg(long, value_name = "FPS")]
    fps_above: Option<f64>,

    /// Peak client memory at or above this many megabytes.
    #[arg(long, value_name = "MB")]
    memory_above: Option<f64>,

    /// Device RAM at or below this many megabytes.
    #[arg(long, value_name = "MB")]
    ram_below: Option<f64>,

    /// Sessions that lasted at least this long (`30s`, `5m`, `1h`).
    #[arg(long, value_name = "DURATION")]
    longer_than: Option<String>,

    /// Sessions that lasted at most this long.
    #[arg(long, value_name = "DURATION")]
    shorter_than: Option<String>,

    /// Only sessions with a player support request.
    #[arg(long)]
    with_support_request: bool,

    /// Only sessions with a MicroProfiler capture. The capture itself is not
    /// downloadable through the API.
    #[arg(long)]
    with_microprofiler: bool,

    /// Only sessions with a Scene Analysis capture. Not downloadable either.
    #[arg(long)]
    with_scene_analysis: bool,

    /// Show whole session ids rather than the first eight characters.
    ///
    /// `sessions logs` needs the whole one.
    #[arg(long)]
    full: bool,

    /// Emit CSV instead of a table, with every field Roblox returns.
    #[arg(long, conflicts_with = "full")]
    csv: bool,

    /// Write the result to stdout as one JSON document. Field names are
    /// documented in <https://rbx-forge.github.io/kaji/rbx-ops/sessions/>.
    #[arg(long, conflicts_with_all = ["csv", "full"])]
    json: bool,
}

pub async fn run(cli: SessionsCli, global: &GlobalFlags) -> Result<()> {
    let universe_id = global.single_universe()?;
    let api_key = require_api_key(global.api_key.as_deref())?;
    let base = match &cli.base_url {
        Some(url) => ApiBase::new(url.clone()),
        None => ApiBase::default(),
    };
    let api = SessionsApi::new(api_key, base);

    match cli.command {
        Command::Places { json } => {
            let format = OutputFormat::from_json_flag(json);
            let places = api.places(universe_id).await?.places;
            if format.is_json() {
                output::emit(&PlacesDocument::new(&places))?;
                return Ok(());
            }
            if places.is_empty() {
                println!("{}", "No place had a session in the last 30 days.".dimmed());
                return Ok(());
            }
            println!("{}", "places with sessions (most played first)".bold());
            for place in &places {
                let name = place
                    .place_name
                    .as_deref()
                    .filter(|name| !name.is_empty())
                    .unwrap_or("-");
                let versions = place
                    .versions
                    .iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                println!(
                    "  {}  {name}  {}",
                    place.place_id.as_deref().unwrap_or("-"),
                    format!("versions {versions}").dimmed()
                );
            }
        }

        Command::Query(args) => {
            let format = OutputFormat::from_json_flag(args.json);
            let place_ids = place_filter(global)?;
            let query = build_query(&args, place_ids, Utc::now())?;
            let page = api.query(universe_id, &query).await?;

            if format.is_json() {
                output::emit(&SessionsDocument::new(
                    &page.play_sessions,
                    page.total_count,
                    query.start_time.clone(),
                    query.end_time.clone(),
                ))?;
            } else if args.csv {
                render_csv(&page.play_sessions);
            } else {
                render(&page.play_sessions, page.total_count, args.full);
            }
        }

        Command::Logs {
            session_id,
            severity,
            search,
            limit,
            csv,
            json,
        } => {
            let format = OutputFormat::from_json_flag(json);
            let wanted = match severity.as_deref() {
                Some(name) => Some(severity_from_name(name).with_context(|| {
                    format!("`{name}` is not a severity. Use output, info, warn or error.")
                })?),
                None => None,
            };
            let filter = log_filter(wanted, search.as_deref())?;
            let target = find_session(&api, universe_id, &session_id).await?;

            let mut lines: Vec<ClientLog> = Vec::new();
            let mut token: Option<String> = None;
            // Whether Roblox offered another page when the walk stopped. A log
            // that ends at exactly `--limit` lines is complete, not cut.
            let mut more = false;
            // The three pagination rules `servers` documents on `walk_servers`:
            // a fixed page size, a truncate after, and an empty page ends it.
            let page_size = 1u32.max(limit.min(MAX_PAGE_SIZE));
            while (lines.len() as u32) < limit {
                let page = api
                    .client_logs(
                        universe_id,
                        &target.place_id,
                        &target.job_id,
                        &target.session_id,
                        filter.as_deref(),
                        page_size,
                        token.as_deref(),
                    )
                    .await?;
                let next = page.next_token().map(str::to_string);
                let page_was_empty = page.client_logs.is_empty();
                lines.extend(page.client_logs);
                match next {
                    Some(value) if !page_was_empty => {
                        token = Some(value);
                        more = true;
                    }
                    _ => {
                        more = false;
                        break;
                    }
                }
            }
            let fetched = lines.len() as u32;
            let limit_reached = fetched > limit || (fetched == limit && more);
            lines.truncate(limit as usize);

            if lines.is_empty() {
                // stderr under `--csv` too: a sentence above the header is a
                // file whose first row is prose.
                let note = "No client logs for that session, or none matching the filters.";
                if csv {
                    eprintln!("{}", note.dimmed());
                } else {
                    format.note(note.dimmed());
                }
            }
            if format.is_json() {
                output::emit(&ClientLogsDocument::new(
                    &lines,
                    target,
                    wanted,
                    search,
                    limit,
                    limit_reached,
                ))?;
            } else if csv {
                render_logs_csv(&lines);
            } else if !lines.is_empty() {
                render_logs(&lines, &target, universe_id, limit, limit_reached);
            }
        }
    }

    Ok(())
}

/// The places to search: only those the user named.
///
/// Unlike `servers`, which needs one place, a session search spans the
/// universe, and `--env` alone must not narrow it to the env's main place
/// behind the user's back. So `--place` or `--place-id` narrows; `--env`
/// alone does not.
fn place_filter(global: &GlobalFlags) -> Result<Vec<i64>> {
    if !global.place_id.is_empty() {
        return global
            .place_id
            .iter()
            .map(|id| i64::try_from(*id).context("place id out of range"))
            .collect();
    }
    if global.place.is_some() {
        let id = global.single_place()?;
        return Ok(vec![i64::try_from(id).context("place id out of range")?]);
    }
    Ok(Vec::new())
}

/// Turn the flags into the request body. Pure, given `now`, so it is tested
/// without a clock or a server.
fn build_query(
    args: &QueryArgs,
    place_ids: Vec<i64>,
    now: DateTime<Utc>,
) -> Result<PlaySessionQuery> {
    let oldest = now - Duration::days(RETENTION_DAYS);
    let start = args
        .since
        .as_deref()
        .map(|text| parse_when(text, now).with_context(|| format!("--since {text}")))
        .transpose()?;
    let end = args
        .until
        .as_deref()
        .map(|text| parse_when(text, now).with_context(|| format!("--until {text}")))
        .transpose()?;

    // Checked here because Roblox's own refusal is a bare 400.
    //
    // `--since 31d` is the natural way to ask for the whole window, and it
    // lands exactly on the edge: Roblox measures its 31 days when the request
    // arrives, a moment later, and refuses it. So a start within an hour past
    // the edge is moved just inside it, and only a start further back is an
    // error.
    let start = match start {
        Some(start) if start < oldest - Duration::hours(1) => {
            bail!("--since reaches past the {RETENTION_DAYS} days Roblox keeps sessions for")
        }
        Some(start) if start < oldest + Duration::minutes(1) => Some(oldest + Duration::minutes(1)),
        other => other,
    };
    if end.is_some_and(|end| end < oldest) {
        bail!("--until is older than the {RETENTION_DAYS} days Roblox keeps sessions for");
    }
    if let (Some(start), Some(end)) = (start, end) {
        if start > end {
            bail!("--since is after --until");
        }
    }
    for (flag, ids) in [("--session", &args.sessions), ("--job", &args.jobs)] {
        if let Some(bad) = ids.iter().find(|id| !is_whole_uuid(id)) {
            bail!(
                "{flag} `{bad}` is not a whole id. Ids are 36-character UUIDs, and the table \
                 shortens them: `--full` prints them whole."
            );
        }
    }
    for (flag, value) in [
        ("--fps-below", args.fps_below),
        ("--fps-above", args.fps_above),
        ("--memory-above", args.memory_above),
        ("--ram-below", args.ram_below),
    ] {
        if value.is_some_and(|v| v < 0.0 || !v.is_finite()) {
            bail!("{flag} must be zero or more");
        }
    }

    let longer = args
        .longer_than
        .as_deref()
        .map(|text| parse_span(text).with_context(|| format!("--longer-than {text}")))
        .transpose()?;
    let shorter = args
        .shorter_than
        .as_deref()
        .map(|text| parse_span(text).with_context(|| format!("--shorter-than {text}")))
        .transpose()?;

    let iso = |time: DateTime<Utc>| time.to_rfc3339_opts(SecondsFormat::Secs, true);
    let millis = |span: Duration| span.num_milliseconds() as f64;
    Ok(PlaySessionQuery {
        start_time: start.map(iso),
        end_time: end.map(iso),
        play_session_ids: args.sessions.clone(),
        place_ids,
        place_versions: args.versions.clone(),
        job_ids: args.jobs.clone(),
        platforms: args.platforms.clone(),
        operating_systems: args.operating_systems.clone(),
        exit_reasons: args.exits.clone(),
        custom_event_names: args.events.clone(),
        funnel_name: args.funnel.clone(),
        largest_step: args.step,
        has_player_support_request: args.with_support_request.then_some(true),
        has_session_log: None,
        has_micro_profiler: args.with_microprofiler.then_some(true),
        has_scene_analysis: args.with_scene_analysis.then_some(true),
        min_fps: Range::from_bounds(args.fps_above, args.fps_below),
        client_used_memory_megabytes: Range::from_bounds(args.memory_above, None),
        client_device_ram_megabytes: Range::from_bounds(None, args.ram_below),
        duration_milliseconds: Range::from_bounds(longer.map(millis), shorter.map(millis)),
    })
}

/// `30m`, `6h`, `2d`, `1w` back from `now`, or an RFC 3339 time.
fn parse_when(text: &str, now: DateTime<Utc>) -> Result<DateTime<Utc>> {
    if let Ok(time) = DateTime::parse_from_rfc3339(text.trim()) {
        return Ok(time.with_timezone(&Utc));
    }
    let span = parse_span(text).with_context(|| {
        format!("`{text}` is neither a duration (30m, 6h, 2d) nor an RFC 3339 time")
    })?;
    Ok(now - span)
}

/// `90s`, `30m`, `6h`, `2d`, `1w`. A bare number is seconds.
fn parse_span(text: &str) -> Result<Duration> {
    let text = text.trim().to_ascii_lowercase();
    let (number, unit) = match text.char_indices().last() {
        None => bail!("empty duration"),
        Some((_, last)) if last.is_ascii_digit() => (text.as_str(), 's'),
        Some((index, last)) => (&text[..index], last),
    };
    let amount: i64 = number
        .parse()
        .ok()
        .filter(|n| *n >= 0)
        .with_context(|| format!("`{text}` is not a duration. Try 30m, 6h, 2d."))?;
    let seconds_per_unit = match unit {
        's' => 1,
        'm' => 60,
        'h' => 3_600,
        'd' => 86_400,
        'w' => 604_800,
        other => bail!("unknown duration unit `{other}`. Use s, m, h, d or w."),
    };
    // Anything past the retention window is refused later anyway; this only
    // keeps the arithmetic from overflowing on a typo.
    let seconds = amount
        .checked_mul(seconds_per_unit)
        .filter(|s| *s <= 100 * 365 * 86_400)
        .with_context(|| format!("`{text}` is too long"))?;
    Ok(Duration::seconds(seconds))
}

/// Find where a session ran.
///
/// The log endpoint wants the place and the job besides the session id, and
/// answers a wrong one with an empty page, so they are read off the session
/// itself rather than asked of the user.
async fn find_session(
    api: &SessionsApi,
    universe_id: u64,
    session_id: &str,
) -> Result<SessionTarget> {
    let session_id = session_id.trim();
    if !is_whole_uuid(session_id) {
        bail!(
            "`{session_id}` is not a whole session id. Session ids are 36-character UUIDs; \
             `sessions query --full` prints them whole."
        );
    }
    let query = PlaySessionQuery {
        play_session_ids: vec![session_id.to_string()],
        ..Default::default()
    };
    let page = api.query(universe_id, &query).await?;
    let Some(session) = page.play_sessions.into_iter().next() else {
        bail!(
            "no session {session_id} in universe {universe_id} in the last {RETENTION_DAYS} days. \
             Check the env: a session belongs to one universe."
        );
    };
    let (Some(place_id), Some(job_id)) = (session.place_id.clone(), session.job_id.clone()) else {
        bail!("Roblox returned session {session_id} without its place or server, so its logs cannot be located");
    };
    Ok(SessionTarget {
        session_id: session_id.to_string(),
        place_id,
        job_id,
        place_version: session.place_version,
    })
}

/// A whole session or job id: a hyphenated UUID, as Roblox requires. The
/// table prints the first eight characters, which match nothing.
fn is_whole_uuid(id: &str) -> bool {
    id.len() == 36
        && id.char_indices().all(|(index, c)| match index {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// The CEL filter for the log endpoint, or `None` for no filter.
fn log_filter(severity: Option<i32>, search: Option<&str>) -> Result<Option<String>> {
    let mut clauses = Vec::new();
    if let Some(code) = severity {
        clauses.push(format!("severity == {code}"));
    }
    if let Some(text) = search {
        // A CEL string literal: backslash and quote escaped, and the control
        // characters a pasted fragment carries written as escapes, since a
        // raw newline makes the whole filter invalid.
        let mut escaped = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '\\' => escaped.push_str("\\\\"),
                '"' => escaped.push_str("\\\""),
                '\n' => escaped.push_str("\\n"),
                '\r' => escaped.push_str("\\r"),
                '\t' => escaped.push_str("\\t"),
                c if c.is_control() => bail!("--search cannot contain control characters"),
                c => escaped.push(c),
            }
        }
        clauses.push(format!("search == \"{escaped}\""));
    }
    Ok((!clauses.is_empty()).then(|| clauses.join(" && ")))
}

/// `2026-11-09T11:20:11.385+00:00` as `2026-11-09 11:20:11`, in UTC.
fn short_time(text: Option<&str>) -> String {
    text.and_then(|t| DateTime::parse_from_rfc3339(t).ok())
        .map(|t| {
            t.with_timezone(&Utc)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "-".into())
}

/// `206199` ms as `3m 26s`.
fn format_millis(millis: i64) -> String {
    let total = millis.max(0) / 1000;
    let (days, hours, minutes, seconds) = (
        total / 86_400,
        total % 86_400 / 3_600,
        total % 3_600 / 60,
        total % 60,
    );
    if days > 0 {
        format!("{days}d {hours:02}h")
    } else if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}

fn render(sessions: &[PlaySession], matched: Option<i64>, full: bool) {
    if sessions.is_empty() {
        println!("{}", "No sessions matched.".dimmed());
        return;
    }

    // A place column only when the rows span several places: most queries are
    // about one, and the column would repeat the same name on every row.
    let mut places: Vec<&str> = sessions
        .iter()
        .filter_map(|s| s.place_id.as_deref())
        .collect();
    places.sort_unstable();
    places.dedup();
    let show_place = places.len() > 1;

    let id_width = if full { 36 } else { 8 };
    let mut header = format!(
        "{:<19}  {:<id_width$}  {:>5}  {:>8}  {:>7}  {:>7}  {:<18}  {:<7}",
        "STARTED (UTC)", "SESSION", "VER", "DURATION", "MIN FPS", "MEMORY", "DEVICE", "EXIT"
    );
    if show_place {
        header.push_str("  PLACE");
    }
    println!("{}", header.bold());

    for session in sessions {
        let id = session
            .play_session_id
            .as_deref()
            .map(|id| {
                if full {
                    id.to_string()
                } else {
                    id.chars().take(8).collect()
                }
            })
            .unwrap_or_else(|| "-".into());
        let version = session
            .place_version
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".into());
        let duration = session
            .duration_milliseconds
            .map(format_millis)
            .unwrap_or_else(|| "-".into());
        let fps = session
            .min_fps
            .map(|fps| format!("{fps:.0}"))
            .unwrap_or_else(|| "-".into());
        let memory = session
            .client_used_memory_megabytes
            .map(|mb| format!("{mb} MB"))
            .unwrap_or_else(|| "-".into());
        let device = match (session.platform.as_deref(), session.os.as_deref()) {
            (Some(platform), Some(os)) => format!("{platform}/{os}"),
            (Some(one), None) | (None, Some(one)) => one.to_string(),
            (None, None) => "-".into(),
        };
        let exit_text = session
            .exit_reason
            .as_deref()
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "-".into());
        // Padded before colouring: `{:<7}` would count the escape codes.
        let exit_padded = format!("{exit_text:<7}");
        let exit = if session.crashed() {
            exit_padded.red().bold()
        } else if exit_text == "active" {
            exit_padded.green()
        } else {
            exit_padded.normal()
        };
        let mut row = format!(
            "{:<19}  {id:<id_width$}  {version:>5}  {duration:>8}  {fps:>7}  {memory:>7}  {device:<18}  {exit}",
            short_time(session.started_time.as_deref()),
        );
        if show_place {
            row.push_str("  ");
            row.push_str(session.place_name.as_deref().unwrap_or("-"));
        }
        println!("{row}");
    }

    println!();
    print!("{} sessions", sessions.len());
    if let Some(count) = matched {
        if count >= TOTAL_COUNT_CAP {
            print!(", {count} or more matched");
        } else {
            print!(", {count} matched");
        }
        if count > sessions.len() as i64 {
            print!(
                " ({})",
                format!(
                    "Roblox returns at most {MAX_SESSIONS}: narrow the filters to see the rest"
                )
                .yellow()
            );
        }
    }
    println!();
    let crashed = sessions.iter().filter(|s| s.crashed()).count();
    if crashed > 0 {
        println!(
            "{}",
            format!("{crashed} ended in a client crash").red().bold()
        );
    }
}

/// Quote a CSV field: messages carry commas and quotes, traces carry newlines.
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn print_csv_row(cells: &[String]) {
    println!(
        "{}",
        cells
            .iter()
            .map(|c| csv_field(c))
            .collect::<Vec<_>>()
            .join(",")
    );
}

fn render_csv(sessions: &[PlaySession]) {
    println!(
        "sessionId,firstSessionId,placeId,placeName,placeVersion,jobId,platform,os,clientVersion,\
         exit,startedTime,stoppedTime,durationMs,minFps,minFpsTime,memoryMb,memoryRatio,\
         deviceRamMb,events,funnels,supportRequests,hasSessionLog,hasMicroProfiler,hasSceneAnalysis"
    );
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    let show = |value: Option<String>| value.unwrap_or_default();
    for s in sessions {
        print_csv_row(&[
            text(&s.play_session_id),
            text(&s.first_play_session_id),
            text(&s.place_id),
            text(&s.place_name),
            show(s.place_version.map(|v| v.to_string())),
            text(&s.job_id),
            text(&s.platform),
            text(&s.os),
            text(&s.client_roblox_version),
            show(s.exit_reason.as_deref().map(str::to_ascii_lowercase)),
            text(&s.started_time),
            text(&s.stopped_time),
            show(s.duration_milliseconds.map(|v| v.to_string())),
            show(s.min_fps.map(|v| v.to_string())),
            text(&s.min_fps_time),
            show(s.client_used_memory_megabytes.map(|v| v.to_string())),
            show(s.client_used_memory_percentage.map(|v| v.to_string())),
            show(s.client_device_ram_megabytes.map(|v| v.to_string())),
            // `;` inside a cell, so a list stays one column.
            show(s.custom_event_names.as_ref().map(|names| names.join(";"))),
            show(s.funnel_progresses.as_ref().map(|funnels| {
                funnels
                    .iter()
                    .map(|f| {
                        format!(
                            "{}:{}",
                            f.funnel_name.as_deref().unwrap_or(""),
                            f.step.map(|s| s.to_string()).unwrap_or_default()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(";")
            })),
            show(
                s.player_support_request_ids
                    .as_ref()
                    .map(|ids| ids.join(";")),
            ),
            show(s.has_session_log.map(|v| v.to_string())),
            show(s.has_micro_profiler.map(|v| v.to_string())),
            show(s.has_scene_analysis.map(|v| v.to_string())),
        ]);
    }
}

fn render_logs_csv(lines: &[ClientLog]) {
    println!("time,severity,message,stackTrace,repeated,rateLimited");
    for line in lines {
        print_csv_row(&[
            line.message_timestamp_ms.clone().unwrap_or_default(),
            severity_label(line.severity).to_string(),
            line.message.clone().unwrap_or_default(),
            line.stack_trace.clone().unwrap_or_default(),
            line.skipped_count
                .map(|v| v.to_string())
                .unwrap_or_default(),
            line.rate_limited_count
                .map(|v| v.to_string())
                .unwrap_or_default(),
        ]);
    }
}

fn render_logs(
    lines: &[ClientLog],
    target: &SessionTarget,
    universe_id: u64,
    limit: u32,
    limit_reached: bool,
) {
    for line in lines {
        let severity = severity_label(line.severity);
        let padded = format!("{severity:<7}");
        let tag = match severity {
            "error" => padded.red().bold(),
            "warn" => padded.yellow(),
            _ => padded.dimmed(),
        };
        // Parsed rather than cut out of the text: Roblox sends `Z` with and
        // without a fraction, and an offset would otherwise end up in the
        // column.
        let when = line
            .message_timestamp_ms
            .as_deref()
            .and_then(|stamp| DateTime::parse_from_rfc3339(stamp).ok())
            .map(|time| time.with_timezone(&Utc).format("%H:%M:%S").to_string())
            .unwrap_or_else(|| "--:--:--".into());
        let mut message = line.message.clone().unwrap_or_default();
        if let Some(count) = line.skipped_count.filter(|count| *count > 0) {
            message.push_str(&format!(
                " {}",
                format!("(x{} repeated)", count + 1).dimmed()
            ));
        }
        println!("{when}  {tag}  {message}");
        // Never truncated: the trace is the reason to read an error at all.
        if let Some(trace) = line.stack_trace.as_deref().filter(|t| !t.is_empty()) {
            for trace_line in trace.lines() {
                println!("          {}", trace_line.dimmed());
            }
        }
        if let Some(count) = line.rate_limited_count.filter(|count| *count > 0) {
            println!(
                "          {}",
                format!("{count} lines dropped by Roblox's rate limit").yellow()
            );
        }
    }
    println!();
    print!("{} lines for session {}", lines.len(), target.session_id);
    if limit_reached {
        print!(" ({})", format!("--limit {limit} reached").yellow());
    }
    println!();
    // The server side of the same session is one command away. Not for a
    // place created while the experience runs: its id is `-1`, which
    // `--place-id` cannot take.
    if target.place_id.parse::<u64>().is_ok_and(|id| id > 0) {
        let version = target
            .place_version
            .map(|v| format!(" --version {v}"))
            .unwrap_or_default();
        println!(
            "{}",
            format!(
                "server side: rbx-ops servers logs {} --universe-id {universe_id} --place-id {}{version}",
                target.job_id, target.place_id
            )
            .dimmed()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-06-15T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn durations_parse_in_every_unit() {
        assert_eq!(parse_span("90").unwrap(), Duration::seconds(90));
        assert_eq!(parse_span("30m").unwrap(), Duration::minutes(30));
        assert_eq!(parse_span("6H").unwrap(), Duration::hours(6));
        assert_eq!(parse_span("2d").unwrap(), Duration::days(2));
        assert_eq!(parse_span("1w").unwrap(), Duration::weeks(1));
        assert!(parse_span("").is_err());
        assert!(parse_span("-3h").is_err());
        assert!(parse_span("3y").is_err());
        assert!(parse_span("99999999999999w").is_err());
    }

    #[test]
    fn when_takes_a_duration_or_a_timestamp() {
        assert_eq!(parse_when("1h", now()).unwrap(), now() - Duration::hours(1));
        let stamped = parse_when("2026-06-15T10:00:00+02:00", now()).unwrap();
        assert_eq!(stamped.to_rfc3339(), "2026-06-15T08:00:00+00:00");
        assert!(parse_when("yesterday", now()).is_err());
    }

    #[test]
    fn no_flags_build_an_empty_body() {
        let query = build_query(&QueryArgs::default(), Vec::new(), now()).unwrap();
        assert_eq!(serde_json::to_string(&query).unwrap(), "{}");
    }

    #[test]
    fn flags_land_in_the_fields_roblox_reads() {
        let args = QueryArgs {
            since: Some("1h".into()),
            versions: vec![5],
            exits: vec![ExitReason::Crashed],
            fps_below: Some(20.0),
            longer_than: Some("5m".into()),
            with_support_request: true,
            funnel: Some("Onboarding".into()),
            step: Some(3),
            ..Default::default()
        };
        let value = serde_json::to_value(build_query(&args, vec![123], now()).unwrap()).unwrap();
        assert_eq!(value["startTime"], "2026-06-15T11:00:00Z");
        assert!(value.get("endTime").is_none());
        assert_eq!(value["placeIds"], serde_json::json!([123]));
        assert_eq!(value["placeVersions"], serde_json::json!([5]));
        assert_eq!(value["exitReasons"], serde_json::json!(["Crashed"]));
        // "FPS below 20" is the upper bound of the minimum-FPS range.
        assert_eq!(value["minFps"], serde_json::json!({"max": 20.0}));
        assert_eq!(
            value["durationMilliseconds"],
            serde_json::json!({"min": 300000.0})
        );
        assert_eq!(value["hasPlayerSupportRequest"], true);
        assert!(value.get("hasMicroProfiler").is_none());
        assert_eq!(value["funnelName"], "Onboarding");
        assert_eq!(value["largestStep"], 3);
    }

    #[test]
    fn a_window_past_retention_is_refused_before_the_request() {
        let args = QueryArgs {
            since: Some("32d".into()),
            ..Default::default()
        };
        let error = build_query(&args, Vec::new(), now()).unwrap_err();
        assert!(error.to_string().contains("31 days"), "{error}");
    }

    #[test]
    fn an_inverted_window_is_refused() {
        let args = QueryArgs {
            since: Some("1h".into()),
            until: Some("2h".into()),
            ..Default::default()
        };
        assert!(build_query(&args, Vec::new(), now()).is_err());
    }

    #[test]
    fn the_log_filter_combines_and_escapes() {
        assert_eq!(log_filter(None, None).unwrap(), None);
        assert_eq!(log_filter(Some(3), None).unwrap().unwrap(), "severity == 3");
        assert_eq!(
            log_filter(Some(2), Some(r#"say "hi" \o/"#))
                .unwrap()
                .unwrap(),
            r#"severity == 2 && search == "say \"hi\" \\o/""#
        );
        assert_eq!(
            log_filter(None, Some("two\nlines\t")).unwrap().unwrap(),
            r#"search == "two\nlines\t""#
        );
        assert!(log_filter(None, Some("bell\u{7}")).is_err());
    }

    #[test]
    fn only_whole_uuids_are_ids() {
        assert!(is_whole_uuid("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"));
        assert!(!is_whole_uuid("aaaaaaaa"));
        assert!(!is_whole_uuid("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeeg"));
        assert!(!is_whole_uuid("aaaaaaaabbbb-cccc-dddd-eeeeeeeeeeee-"));
    }

    #[test]
    fn a_truncated_id_in_a_filter_is_refused() {
        let args = QueryArgs {
            sessions: vec!["aaaaaaaa".into()],
            ..Default::default()
        };
        let error = build_query(&args, Vec::new(), now()).unwrap_err();
        assert!(error.to_string().contains("--full"), "{error}");
    }

    #[test]
    fn the_whole_window_is_moved_just_inside_the_edge() {
        let args = QueryArgs {
            since: Some("31d".into()),
            ..Default::default()
        };
        let value = serde_json::to_value(build_query(&args, Vec::new(), now()).unwrap()).unwrap();
        assert_eq!(value["startTime"], "2026-05-15T12:01:00Z");
    }

    #[test]
    fn an_end_past_retention_is_refused() {
        let args = QueryArgs {
            until: Some("40d".into()),
            ..Default::default()
        };
        let error = build_query(&args, Vec::new(), now()).unwrap_err();
        assert!(error.to_string().contains("--until"), "{error}");
    }

    #[test]
    fn times_and_durations_render_for_a_reader() {
        assert_eq!(
            short_time(Some("2026-11-09T11:20:11.385+00:00")),
            "2026-11-09 11:20:11"
        );
        assert_eq!(short_time(None), "-");
        assert_eq!(format_millis(206_199), "3m 26s");
        assert_eq!(format_millis(7_000), "7s");
        assert_eq!(format_millis(90_061_000), "1d 01h");
    }
}
