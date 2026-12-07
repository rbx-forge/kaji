//! The client against recorded production responses.
//!
//! The fixtures came off the live API on a staging universe, with the
//! universe, place, session and job ids replaced, and the account name in a
//! log message replaced. They keep what a hand-written fixture would not: the
//! `null` support request list, the fraction Roblox calls a percentage, the
//! empty `stackTrace` strings, and a place version that is a number in one
//! service and a string in the other.

#![allow(clippy::unwrap_used)]

use rbx_core::api::ApiBase;
use rbx_sessions::api::SessionsApi;
use rbx_sessions::model::{ExitReason, PlaySessionQuery, Range};
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const UNIVERSE: u64 = 5544332211;
const PLACE: &str = "55443322110099";
const SESSION: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
const JOB: &str = "11111111-2222-3333-4444-555555555555";

fn fixture(name: &str) -> serde_json::Value {
    let raw = std::fs::read_to_string(format!("tests/fixtures/{name}"))
        .unwrap_or_else(|e| panic!("reading fixture {name}: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parsing fixture {name}: {e}"))
}

fn api(server: &MockServer) -> SessionsApi {
    SessionsApi::new("test-key", ApiBase::new(server.uri()))
}

#[tokio::test]
async fn places_list_their_played_versions() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/universe-session-metadata-service/v1/universes/{UNIVERSE}/places"
        )))
        .and(header("x-api-key", "test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("session_places.json")))
        .mount(&server)
        .await;

    let places = api(&server).places(UNIVERSE).await.unwrap().places;

    assert_eq!(places.len(), 1);
    assert_eq!(places[0].place_id.as_deref(), Some(PLACE));
    assert_eq!(places[0].versions, vec![5]);
}

#[tokio::test]
async fn a_query_posts_its_filters_and_parses_a_live_session() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!(
            "/universe-session-metadata-service/v1/universes/{UNIVERSE}/play-sessions/query"
        )))
        .and(header("x-api-key", "test-key"))
        .and(body_json(serde_json::json!({
            "placeVersions": [5],
            "exitReasons": ["Ended"],
            "minFps": {"min": 20.0}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("play_sessions.json")))
        .mount(&server)
        .await;

    let query = PlaySessionQuery {
        place_versions: vec![5],
        exit_reasons: vec![ExitReason::Ended],
        min_fps: Range::from_bounds(Some(20.0), None),
        ..Default::default()
    };
    let page = api(&server).query(UNIVERSE, &query).await.unwrap();

    assert_eq!(page.total_count, Some(1));
    let session = &page.play_sessions[0];
    assert_eq!(session.play_session_id.as_deref(), Some(SESSION));
    assert_eq!(session.job_id.as_deref(), Some(JOB));
    assert_eq!(session.place_version, Some(5));
    assert_eq!(session.exit_reason.as_deref(), Some("Ended"));
    assert!(!session.crashed());
    assert!(session.min_fps.unwrap() > 0.0);
    // Recorded as a fraction, under a name that says percentage.
    assert!(session.client_used_memory_percentage.unwrap() < 1.0);
    // Recorded as null, not [].
    assert!(session.player_support_request_ids.is_none());
    assert!(!session.funnel_progresses.as_ref().unwrap().is_empty());
}

#[tokio::test]
async fn client_logs_ask_for_oldest_first_and_pass_the_filter_through() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/server-management/v1/universes/{UNIVERSE}/places/{PLACE}/game-servers/{JOB}\
             /client-sessions/{SESSION}/logs"
        )))
        .and(query_param("OrderBy", "message_timestamp"))
        .and(query_param("Filter", "severity == 3"))
        .and(query_param("MaxPageSize", "100"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("client_logs.json")))
        .mount(&server)
        .await;

    let page = api(&server)
        .client_logs(
            UNIVERSE,
            PLACE,
            JOB,
            SESSION,
            Some("severity == 3"),
            200,
            None,
        )
        .await
        .unwrap();

    assert_eq!(page.client_logs.len(), 2);
    // Recorded with the same `OrderBy`: oldest first. Without it Roblox sent
    // these two the other way round.
    assert!(page.client_logs[0].message_timestamp_ms < page.client_logs[1].message_timestamp_ms);
    assert_eq!(page.next_token(), None);
    let error = page.client_logs.iter().find(|l| l.is_error()).unwrap();
    assert_eq!(error.place_version.as_deref(), Some("5"));
    assert_eq!(error.stack_trace.as_deref(), Some(""));
}
