//! `--json` on `sessions query` and `sessions logs`, against the real binary.
//!
//! Its own file for the reason `json_ops.rs` gives, and for the same contract:
//! stdout carries the document and nothing else.

#![allow(clippy::unwrap_used)]

use assert_cmd::Command;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const UNIVERSE: u64 = 5544332211;
const OTHER_PLACE: &str = "55443322110100";
const SESSION: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
const JOB: &str = "11111111-2222-3333-4444-555555555555";

/// Two places in the env, so a test can tell "the main place" from "every
/// place".
const PLACES: &str = r#"
[owner]
type = "group"
id = 1234567

[prod]
universe_id = 5544332211
[prod.places]
main = 55443322110099
lobby = 55443322110100
"#;

fn places_file(dir: &tempfile::TempDir) -> std::path::PathBuf {
    let path = dir.path().join("rbxplace.toml");
    std::fs::write(&path, PLACES).unwrap();
    path
}

fn run_json(args: &[&str]) -> (serde_json::Value, String) {
    let output = Command::cargo_bin("rbx-ops")
        .unwrap()
        .args(args)
        .assert()
        .success()
        .get_output()
        .clone();
    let stdout = output.stdout.clone();
    let document: serde_json::Value = serde_json::from_slice(&stdout).unwrap_or_else(|e| {
        panic!(
            "stdout must be one JSON document and nothing else ({e}). It was:\n{}",
            String::from_utf8_lossy(&stdout)
        )
    });
    (
        document,
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn session_body() -> serde_json::Value {
    serde_json::json!({
        "playSessions": [{
            "playSessionId": SESSION,
            "placeId": OTHER_PLACE,
            "placeVersion": 7,
            "jobId": JOB,
            "exitReason": "Crashed",
            "minFps": 11.5
        }],
        "totalCount": 1
    })
}

/// `--env` alone searches the whole universe. Narrowing to the env's main
/// place without being asked would hide every session in its other places.
#[tokio::test(flavor = "multi_thread")]
async fn query_with_an_env_alone_searches_every_place() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!(
            "/universe-session-metadata-service/v1/universes/{UNIVERSE}/play-sessions/query"
        )))
        .and(body_json(serde_json::json!({"exitReasons": ["Crashed"]})))
        .respond_with(ResponseTemplate::new(200).set_body_json(session_body()))
        .mount(&server)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let places = places_file(&dir);
    let uri = server.uri();
    let (doc, _) = run_json(&[
        "--places",
        places.to_str().unwrap(),
        "--api-key",
        "test-key",
        "--env",
        "prod",
        "sessions",
        "query",
        "--exit",
        "crashed",
        "--base-url",
        &uri,
        "--json",
    ]);

    assert_eq!(doc["schema_version"], 1);
    assert_eq!(doc["truncated"], false);
    assert_eq!(doc["totals"]["returned"], 1);
    assert_eq!(doc["totals"]["crashed"], 1);
    assert_eq!(doc["sessions"][0]["session_id"], SESSION);
    assert_eq!(doc["sessions"][0]["exit"], "crashed");
}

/// `--place` narrows, to the place it names.
#[tokio::test(flavor = "multi_thread")]
async fn query_with_a_place_narrows_to_it() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!(
            "/universe-session-metadata-service/v1/universes/{UNIVERSE}/play-sessions/query"
        )))
        .and(body_json(
            serde_json::json!({"placeIds": [55443322110100_i64]}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(session_body()))
        .mount(&server)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let places = places_file(&dir);
    let uri = server.uri();
    let (doc, _) = run_json(&[
        "--places",
        places.to_str().unwrap(),
        "--api-key",
        "test-key",
        "--env",
        "prod",
        "--place",
        "lobby",
        "sessions",
        "query",
        "--base-url",
        &uri,
        "--json",
    ]);
    assert_eq!(doc["totals"]["returned"], 1);
}

/// The log command takes the session id alone and finds the place and the
/// server from the session, here a place that is not the env's main one.
#[tokio::test(flavor = "multi_thread")]
async fn logs_locate_the_session_then_read_its_client_log() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!(
            "/universe-session-metadata-service/v1/universes/{UNIVERSE}/play-sessions/query"
        )))
        .and(body_json(serde_json::json!({"playSessionIds": [SESSION]})))
        .respond_with(ResponseTemplate::new(200).set_body_json(session_body()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/server-management/v1/universes/{UNIVERSE}/places/{OTHER_PLACE}/game-servers/{JOB}\
             /client-sessions/{SESSION}/logs"
        )))
        .and(query_param("Filter", "severity == 3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "clientLogs": [{
                "messageTimestampMs": "2026-01-01T00:00:01Z",
                "severity": 3,
                "message": "attempt to index nil",
                "stackTrace": "Script 'X', Line 4",
                "skippedCount": 2,
                "rateLimitedCount": 0
            }],
            "nextPageToken": null
        })))
        .mount(&server)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let places = places_file(&dir);
    let uri = server.uri();
    let (doc, _) = run_json(&[
        "--places",
        places.to_str().unwrap(),
        "--api-key",
        "test-key",
        "--env",
        "prod",
        "sessions",
        "logs",
        SESSION,
        "--severity",
        "error",
        "--base-url",
        &uri,
        "--json",
    ]);

    assert_eq!(doc["session_id"], SESSION);
    assert_eq!(doc["place_id"], OTHER_PLACE);
    assert_eq!(doc["job_id"], JOB);
    assert_eq!(doc["place_version"], 7);
    assert_eq!(doc["severity_filter"], "error");
    assert_eq!(doc["totals"]["errors"], 1);
    assert_eq!(doc["lines"][0]["stack_trace"], "Script 'X', Line 4");
    assert_eq!(doc["lines"][0]["repeated"], 2);
    assert!(doc["lines"][0].get("rate_limited").is_none(), "{doc}");
}

/// A truncated id, as the table prints it, is refused before any request,
/// with the way to get the whole one.
#[test]
fn logs_refuse_a_truncated_session_id() {
    let output = Command::cargo_bin("rbx-ops")
        .unwrap()
        .args([
            "--api-key",
            "test-key",
            "--universe-id",
            "5544332211",
            "sessions",
            "logs",
            "aaaaaaaa",
            "--base-url",
            "http://127.0.0.1:9",
        ])
        .assert()
        .failure()
        .get_output()
        .clone();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--full"), "{stderr}");
}

/// A session that is not in this universe is an error naming the likely
/// cause, not an empty log.
#[tokio::test(flavor = "multi_thread")]
async fn logs_for_an_unknown_session_fail_with_the_reason() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!(
            "/universe-session-metadata-service/v1/universes/{UNIVERSE}/play-sessions/query"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "playSessions": [], "totalCount": 0
        })))
        .mount(&server)
        .await;

    let uri = server.uri();
    let output = Command::cargo_bin("rbx-ops")
        .unwrap()
        .args([
            "--api-key",
            "test-key",
            "--universe-id",
            "5544332211",
            "sessions",
            "logs",
            SESSION,
            "--base-url",
            &uri,
        ])
        .assert()
        .failure()
        .get_output()
        .clone();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no session"), "{stderr}");
}
