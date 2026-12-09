//! What `rbx-ops sessions places|query|logs --json` write to stdout.
//!
//! Same envelope as every `--json` document of this tool: `schema_version`
//! first, a `totals` object, then the rows. Separate from `model` for the
//! reason `servers` gives: `model` is what Roblox sends, this is what we
//! promise, and field names here are documented in `docs/sessions.md`.
//!
//! Ids stay strings: Roblox sends place ids as strings and they exceed 2^53.

use serde::Serialize;

use rbx_core::output::SCHEMA_VERSION;

use crate::model::{
    severity_label, ClientLog, FunnelProgress, PlaySession, SessionPlace, TOTAL_COUNT_CAP,
};

/// One `sessions places` invocation.
#[derive(Debug, Serialize)]
pub struct PlacesDocument {
    pub schema_version: u32,
    /// Places with sessions in the last 30 days, most played first.
    pub places: Vec<Place>,
}

#[derive(Debug, Serialize)]
pub struct Place {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place_name: Option<String>,
    /// Up to 100 of the most played versions, newest first.
    pub versions: Vec<i64>,
}

impl PlacesDocument {
    pub fn new(places: &[SessionPlace]) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            places: places
                .iter()
                .map(|place| Place {
                    place_id: place.place_id.clone(),
                    place_name: place.place_name.clone().filter(|name| !name.is_empty()),
                    versions: place.versions.clone(),
                })
                .collect(),
        }
    }
}

/// One `sessions query` invocation.
#[derive(Debug, Serialize)]
pub struct SessionsDocument {
    pub schema_version: u32,
    /// The lower bound on start time the query used, RFC 3339. **Absent**
    /// when `--since` was not given and Roblox applied its default of 31 days.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    /// The upper bound, likewise. **Absent** means "now".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    /// True when more sessions matched than came back. Roblox returns at most
    /// 500 and offers no next page, so the only way to the rest is narrower
    /// filters.
    pub truncated: bool,
    pub totals: SessionTotals,
    /// Newest first, as Roblox orders them.
    pub sessions: Vec<Session>,
}

#[derive(Debug, Serialize)]
pub struct SessionTotals {
    /// Rows in `sessions`.
    pub returned: usize,
    /// How many sessions matched, as Roblox counts them. **Absent** when it
    /// did not say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched: Option<i64>,
    /// True when `matched` is Roblox's cap of 10,000, which then means
    /// "10,000 or more" rather than an exact count.
    pub matched_is_lower_bound: bool,
    /// How many of `returned` ended in a client crash.
    pub crashed: usize,
}

/// One session. Every field Roblox sends, like the CSV and unlike the table.
/// Nulls are omitted, so `has("min_fps")` tells "never measured" from a value.
#[derive(Debug, Serialize)]
pub struct Session {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place_version: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    /// `Phone`, `Tablet`, `Computer`, `Console`, `VR`, `TV` or `Web`, as
    /// Roblox spells them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_version: Option<String>,
    /// `crashed`, `ended` or `active`, lowercased like the `--exit` values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<String>,
    pub crashed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    /// The lowest frame rate seen, not an average.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_fps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_fps_time: Option<String>,
    /// Peak client memory, in megabytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_mb: Option<i64>,
    /// Peak client memory as a fraction of the device RAM, `0.08` for 8 %.
    /// Roblox calls it a percentage and sends a fraction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_ratio: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_ram_mb: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub funnels: Option<Vec<FunnelProgress>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub support_request_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_session_log: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_microprofiler: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_scene_analysis: Option<bool>,
}

impl From<&PlaySession> for Session {
    fn from(session: &PlaySession) -> Self {
        Self {
            session_id: session.play_session_id.clone(),
            first_session_id: session.first_play_session_id.clone(),
            place_id: session.place_id.clone(),
            place_name: session.place_name.clone(),
            place_version: session.place_version,
            job_id: session.job_id.clone(),
            platform: session.platform.clone(),
            os: session.os.clone(),
            client_version: session.client_roblox_version.clone(),
            exit: session.exit_reason.as_deref().map(str::to_ascii_lowercase),
            crashed: session.crashed(),
            active: session.is_active_session,
            started_time: session.started_time.clone(),
            stopped_time: session.stopped_time.clone(),
            duration_ms: session.duration_milliseconds,
            min_fps: session.min_fps,
            min_fps_time: session.min_fps_time.clone(),
            memory_mb: session.client_used_memory_megabytes,
            memory_ratio: session.client_used_memory_percentage,
            memory_time: session.client_used_memory_time.clone(),
            device_ram_mb: session.client_device_ram_megabytes,
            events: session.custom_event_names.clone(),
            funnels: session.funnel_progresses.clone(),
            support_request_ids: session.player_support_request_ids.clone(),
            has_session_log: session.has_session_log,
            has_microprofiler: session.has_micro_profiler,
            has_scene_analysis: session.has_scene_analysis,
        }
    }
}

impl SessionsDocument {
    pub fn new(
        sessions: &[PlaySession],
        matched: Option<i64>,
        start_time: Option<String>,
        end_time: Option<String>,
    ) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            start_time,
            end_time,
            truncated: matched.is_some_and(|count| count > sessions.len() as i64),
            totals: SessionTotals {
                returned: sessions.len(),
                matched,
                matched_is_lower_bound: matched == Some(TOTAL_COUNT_CAP),
                crashed: sessions.iter().filter(|s| s.crashed()).count(),
            },
            sessions: sessions.iter().map(Session::from).collect(),
        }
    }
}

/// One `sessions logs` invocation.
#[derive(Debug, Serialize)]
pub struct ClientLogsDocument {
    pub schema_version: u32,
    pub session_id: String,
    /// The place and server the session ran on, looked up from the session.
    /// They are what `servers logs` needs for the server side of it.
    pub place_id: String,
    pub job_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place_version: Option<i64>,
    /// The `--severity` in force. **Absent** when none was asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity_filter: Option<&'static str>,
    /// The `--search` text in force. **Absent** when none was asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    pub limit: u32,
    /// True when the log goes on past `--limit`. A log that ends at exactly
    /// `--limit` lines is complete, and this is false.
    pub limit_reached: bool,
    pub totals: ClientLogTotals,
    /// Oldest first.
    pub lines: Vec<ClientLogLine>,
}

#[derive(Debug, Serialize)]
pub struct ClientLogTotals {
    pub returned: usize,
    pub errors: usize,
}

#[derive(Debug, Serialize)]
pub struct ClientLogLine {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    /// `output`, `info`, `warn`, `error`, or `unknown`.
    pub severity: &'static str,
    /// The raw integer, for the same reason `servers logs` keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity_code: Option<i32>,
    pub error: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Dropped rather than emitted as `""`, which is what Roblox sends when
    /// there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_trace: Option<String>,
    /// Duplicates Roblox folded into this line. **Absent** when zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeated: Option<i64>,
    /// Lines Roblox dropped after this one for rate limiting. **Absent** when
    /// zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_limited: Option<i64>,
}

impl From<&ClientLog> for ClientLogLine {
    fn from(line: &ClientLog) -> Self {
        Self {
            time: line.message_timestamp_ms.clone(),
            severity: severity_label(line.severity),
            severity_code: line.severity,
            error: line.is_error(),
            message: line.message.clone(),
            stack_trace: line.stack_trace.clone().filter(|trace| !trace.is_empty()),
            repeated: line.skipped_count.filter(|count| *count > 0),
            rate_limited: line.rate_limited_count.filter(|count| *count > 0),
        }
    }
}

/// Where a session's client logs were read from.
#[derive(Debug, Clone)]
pub struct SessionTarget {
    pub session_id: String,
    pub place_id: String,
    pub job_id: String,
    pub place_version: Option<i64>,
}

impl ClientLogsDocument {
    pub fn new(
        lines: &[ClientLog],
        target: SessionTarget,
        severity: Option<i32>,
        search: Option<String>,
        limit: u32,
        limit_reached: bool,
    ) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            session_id: target.session_id,
            place_id: target.place_id,
            job_id: target.job_id,
            place_version: target.place_version,
            severity_filter: severity.map(|code| severity_label(Some(code))),
            search,
            limit,
            limit_reached,
            totals: ClientLogTotals {
                returned: lines.len(),
                errors: lines.iter().filter(|line| line.is_error()).count(),
            },
            lines: lines.iter().map(ClientLogLine::from).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ClientLogPage, PlaySessionPage};

    fn parsed(document: &impl Serialize) -> serde_json::Value {
        let mut buf = Vec::new();
        rbx_core::output::write_json(&mut buf, document).expect("write");
        serde_json::from_slice(&buf).expect("the document must be valid JSON")
    }

    #[test]
    fn a_session_document_carries_the_documented_fields() {
        let page: PlaySessionPage = serde_json::from_str(
            r#"{"playSessions":[
                {"playSessionId":"s1","placeId":"123","placeVersion":5,"jobId":"j1",
                 "exitReason":"Crashed","minFps":12.5,"clientUsedMemoryPercentage":0.08,
                 "playerSupportRequestIds":null},
                {"playSessionId":"s2","exitReason":"Ended"}
            ],"totalCount":740}"#,
        )
        .unwrap();
        let doc = parsed(&SessionsDocument::new(
            &page.play_sessions,
            page.total_count,
            Some("2026-01-01T00:00:00Z".into()),
            None,
        ));

        assert_eq!(doc["schema_version"], SCHEMA_VERSION);
        assert_eq!(doc["start_time"], "2026-01-01T00:00:00Z");
        assert!(doc.get("end_time").is_none());
        assert_eq!(doc["truncated"], true);
        assert_eq!(doc["totals"]["returned"], 2);
        assert_eq!(doc["totals"]["matched"], 740);
        assert_eq!(doc["totals"]["matched_is_lower_bound"], false);
        assert_eq!(doc["totals"]["crashed"], 1);
        let first = &doc["sessions"][0];
        assert_eq!(first["exit"], "crashed");
        assert_eq!(first["crashed"], true);
        assert_eq!(first["memory_ratio"], 0.08);
        assert_eq!(first["place_id"], "123");
        // A null from Roblox is omitted, not emitted.
        assert!(first.get("support_request_ids").is_none());
        assert!(doc["sessions"][1].get("min_fps").is_none());
    }

    #[test]
    fn the_count_cap_is_flagged_as_a_floor() {
        let doc = parsed(&SessionsDocument::new(
            &[],
            Some(TOTAL_COUNT_CAP),
            None,
            None,
        ));
        assert_eq!(doc["totals"]["matched_is_lower_bound"], true);
    }

    #[test]
    fn a_log_document_drops_empty_traces_and_zero_counts() {
        let page: ClientLogPage = serde_json::from_str(
            r#"{"clientLogs":[
                {"messageTimestampMs":"2026-01-01T00:00:01Z","severity":3,"message":"boom",
                 "stackTrace":"","skippedCount":0,"rateLimitedCount":0},
                {"severity":2,"message":"careful","stackTrace":"Script:1","skippedCount":4}
            ],"nextPageToken":null}"#,
        )
        .unwrap();
        let target = SessionTarget {
            session_id: "s1".into(),
            place_id: "123".into(),
            job_id: "j1".into(),
            place_version: Some(5),
        };
        let doc = parsed(&ClientLogsDocument::new(
            &page.client_logs,
            target,
            Some(3),
            Some("boom".into()),
            200,
            false,
        ));

        assert_eq!(doc["session_id"], "s1");
        assert_eq!(doc["job_id"], "j1");
        assert_eq!(doc["severity_filter"], "error");
        assert_eq!(doc["search"], "boom");
        assert_eq!(doc["limit_reached"], false);
        assert_eq!(doc["totals"]["errors"], 1);
        assert!(doc["lines"][0].get("stack_trace").is_none());
        assert!(doc["lines"][0].get("repeated").is_none());
        assert_eq!(doc["lines"][1]["stack_trace"], "Script:1");
        assert_eq!(doc["lines"][1]["repeated"], 4);
    }
}
