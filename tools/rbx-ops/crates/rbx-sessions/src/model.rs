//! What Roblox sends for play sessions and their client logs.
//!
//! Two services answer here. Sessions come from
//! `universe-session-metadata-service/v1`, client logs from
//! `server-management/v1`, the family `servers logs` reads. Neither lives under
//! `cloud/v2`, and both accept an API key with `universe:read`, which was
//! checked against a live universe rather than taken from the spec.
//!
//! Every field is optional. The spec marks most of them nullable, and a field
//! Roblox drops one day should blank one column, not fail the command.

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

/// One play session: one player connected to one server, from join to leave.
///
/// The response never names the player. What identifies a session to a person
/// is when it started and on what device, which is what the table shows.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaySession {
    #[serde(default)]
    pub play_session_id: Option<String>,
    /// The first session of a reconnect chain. Equal to `play_session_id` for
    /// a session that is not a reconnect.
    #[serde(default)]
    pub first_play_session_id: Option<String>,
    #[serde(default)]
    pub universe_id: Option<String>,
    /// A string on the wire. `-1` is a place created while the experience runs.
    #[serde(default)]
    pub place_id: Option<String>,
    #[serde(default)]
    pub place_name: Option<String>,
    /// A number here, where `servers` gets a string for the same idea.
    #[serde(default)]
    pub place_version: Option<i64>,
    /// The server the session ran on. `sessions logs` needs it, and it is the
    /// bridge to `servers logs` for the server side of the same session.
    #[serde(default)]
    pub job_id: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub os: Option<String>,
    #[serde(default)]
    pub client_roblox_version: Option<String>,
    /// `Crashed`, `Ended` or `Active`.
    #[serde(default)]
    pub exit_reason: Option<String>,
    #[serde(default)]
    pub is_active_session: Option<bool>,
    #[serde(default)]
    pub started_time: Option<String>,
    #[serde(default)]
    pub stopped_time: Option<String>,
    #[serde(default)]
    pub duration_milliseconds: Option<i64>,
    /// The lowest frame rate seen during the session, not an average.
    #[serde(default)]
    pub min_fps: Option<f64>,
    #[serde(default)]
    pub min_fps_time: Option<String>,
    /// Peak, not average.
    #[serde(default)]
    pub client_used_memory_megabytes: Option<i64>,
    /// A fraction despite the name: `0.0798` is 8 %, observed live.
    #[serde(default)]
    pub client_used_memory_percentage: Option<f64>,
    #[serde(default)]
    pub client_used_memory_time: Option<String>,
    #[serde(default)]
    pub client_device_ram_megabytes: Option<i64>,
    #[serde(default)]
    pub custom_event_names: Option<Vec<String>>,
    #[serde(default)]
    pub funnel_progresses: Option<Vec<FunnelProgress>>,
    /// `null` rather than `[]` when there is none, observed live.
    #[serde(default)]
    pub player_support_request_ids: Option<Vec<String>>,
    /// Whether a session log exists. The log itself is not served by any
    /// endpoint; the client logs `sessions logs` reads are a different thing.
    #[serde(default)]
    pub has_session_log: Option<bool>,
    #[serde(default)]
    pub has_micro_profiler: Option<bool>,
    #[serde(default)]
    pub has_scene_analysis: Option<bool>,
}

impl PlaySession {
    pub fn crashed(&self) -> bool {
        self.exit_reason.as_deref() == Some("Crashed")
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunnelProgress {
    #[serde(default)]
    pub funnel_name: Option<String>,
    #[serde(default)]
    pub step: Option<i32>,
    #[serde(default)]
    pub step_name: Option<String>,
}

/// The answer to one query. There is no page token: Roblox returns at most 500
/// sessions and says how many matched, so narrowing the filters is the only
/// way to see past the first 500.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaySessionPage {
    #[serde(default)]
    pub play_sessions: Vec<PlaySession>,
    /// Exact up to 10,000. A value of 10,000 means "10,000 or more".
    #[serde(default)]
    pub total_count: Option<i64>,
}

/// The cap Roblox puts on `total_count`: at this value the count is a floor.
pub const TOTAL_COUNT_CAP: i64 = 10_000;

/// The cap Roblox puts on one answer.
pub const MAX_SESSIONS: usize = 500;

/// The places that had sessions in the last 30 days, most played first.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionPlaces {
    #[serde(default)]
    pub places: Vec<SessionPlace>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionPlace {
    #[serde(default)]
    pub place_id: Option<String>,
    #[serde(default)]
    pub place_name: Option<String>,
    /// Up to 100 of the most played versions, newest first.
    #[serde(default)]
    pub versions: Vec<i64>,
}

/// The body of a query. Everything optional; `None` is left out of the JSON
/// rather than sent as `null`, so Roblox applies its own default.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaySessionQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub play_session_ids: Vec<String>,
    /// Numbers. Roblox also takes strings here, but the spec says numbers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub place_ids: Vec<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub place_versions: Vec<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub job_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<Platform>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub operating_systems: Vec<OperatingSystem>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exit_reasons: Vec<ExitReason>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub custom_event_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub funnel_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub largest_step: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_player_support_request: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_session_log: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_micro_profiler: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_scene_analysis: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_fps: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_used_memory_megabytes: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_device_ram_megabytes: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_milliseconds: Option<Range>,
}

/// An inclusive range, either side open. Roblox refuses a negative bound and a
/// `min` above `max`, with a 400 that names the field.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Range {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

impl Range {
    /// `None` when neither side is set, so the field stays out of the body.
    pub fn from_bounds(min: Option<f64>, max: Option<f64>) -> Option<Self> {
        (min.is_some() || max.is_some()).then_some(Self { min, max })
    }
}

// The three enums are validated here rather than passed through as text. A
// value Roblox does not know is not answered with an error naming it: the
// whole body fails to bind and the 400 says "Request body is required", which
// sends the reader looking in the wrong place. Observed live.

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
pub enum Platform {
    Phone,
    Tablet,
    Computer,
    Console,
    #[value(name = "vr")]
    #[serde(rename = "VR")]
    Vr,
    #[value(name = "tv")]
    #[serde(rename = "TV")]
    Tv,
    Web,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
pub enum OperatingSystem {
    Unknown,
    Android,
    #[value(name = "ios")]
    #[serde(rename = "iOS")]
    Ios,
    Windows,
    #[value(name = "osx", alias = "macos")]
    #[serde(rename = "OSX")]
    Osx,
    Xbox,
    #[value(name = "playstation")]
    PlayStation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
pub enum ExitReason {
    Crashed,
    Ended,
    Active,
}

/// One line a client wrote during a session.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientLog {
    /// RFC 3339 despite the `Ms` in the name, as for server logs.
    #[serde(default)]
    pub message_timestamp_ms: Option<String>,
    /// A string here, where the session listing sends a number.
    #[serde(default)]
    pub place_version: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    /// `Output(0)`, `Info(1)`, `Warning(2)`, `Error(3)`.
    #[serde(default)]
    pub severity: Option<i32>,
    #[serde(default)]
    pub message: Option<String>,
    /// Sent as `""` when there is none, observed live.
    #[serde(default)]
    pub stack_trace: Option<String>,
    #[serde(default)]
    pub skipped_count: Option<i64>,
    #[serde(default)]
    pub rate_limited_count: Option<i64>,
}

impl ClientLog {
    pub fn is_error(&self) -> bool {
        self.severity == Some(3)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientLogPage {
    #[serde(default)]
    pub client_logs: Vec<ClientLog>,
    #[serde(default)]
    pub next_page_token: Option<String>,
}

impl ClientLogPage {
    pub fn next_token(&self) -> Option<&str> {
        self.next_page_token
            .as_deref()
            .filter(|token| !token.is_empty())
    }
}

/// Map a severity name a person would type to the number Roblox filters on.
pub fn severity_from_name(name: &str) -> Option<i32> {
    match name.trim().to_ascii_lowercase().as_str() {
        "output" => Some(0),
        "info" => Some(1),
        "warn" | "warning" => Some(2),
        "error" => Some(3),
        _ => None,
    }
}

/// The name a severity code is printed and documented under. `unknown` for a
/// code this build has never seen, as `servers logs` does.
pub fn severity_label(code: Option<i32>) -> &'static str {
    match code {
        Some(0) => "output",
        Some(1) => "info",
        Some(2) => "warn",
        Some(3) => "error",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_query_serialises_to_an_empty_object() {
        // Roblox reads `{}` as "the last 31 days, everything". A `null` for
        // every field would be a different request, and not one it documents.
        let body = serde_json::to_string(&PlaySessionQuery::default()).unwrap();
        assert_eq!(body, "{}");
    }

    #[test]
    fn enums_use_the_spelling_roblox_expects() {
        let query = PlaySessionQuery {
            platforms: vec![Platform::Vr, Platform::Tv, Platform::Computer],
            operating_systems: vec![OperatingSystem::Ios, OperatingSystem::Osx],
            exit_reasons: vec![ExitReason::Crashed],
            ..Default::default()
        };
        let value = serde_json::to_value(&query).unwrap();
        assert_eq!(
            value["platforms"],
            serde_json::json!(["VR", "TV", "Computer"])
        );
        assert_eq!(value["operatingSystems"], serde_json::json!(["iOS", "OSX"]));
        assert_eq!(value["exitReasons"], serde_json::json!(["Crashed"]));
    }

    #[test]
    fn a_range_with_one_side_sends_only_that_side() {
        let range = Range::from_bounds(None, Some(20.0)).unwrap();
        assert_eq!(serde_json::to_string(&range).unwrap(), r#"{"max":20.0}"#);
        assert_eq!(Range::from_bounds(None, None), None);
    }

    #[test]
    fn severities_round_trip_through_their_names() {
        for code in 0..=3 {
            assert_eq!(severity_from_name(severity_label(Some(code))), Some(code));
        }
        assert_eq!(severity_from_name("WARNING"), Some(2));
        assert_eq!(severity_label(Some(9)), "unknown");
    }
}
