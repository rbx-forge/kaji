//! The creating and renaming calls with an Open Cloud API key, and the cookie
//! they fall back to when Roblox refuses it.
//!
//! Roblox documented on 2026-12-10, as Experimental, that the two creation
//! routes this crate has always called with the session cookie also take an
//! `x-api-key`: `universes/create` with `universe:write`, and
//! `user/universes/{id}/places` with `universe.place:write`. Renaming goes
//! through `PATCH /cloud/v2/universes/{u}/places/{p}` with the latter, which
//! renames a root place and, through it, the universe.
//!
//! Measured on 2026-12-11 with user-owned keys, and what the code below rests
//! on:
//!
//! - Both scopes have to be granted on **all experiences**. A `universe:write`
//!   narrowed to one experience is refused universe creation (`403 Scope must
//!   be configured to allow all resources.`), and a `universe.place:write`
//!   narrowed to the very universe in the path is refused place creation
//!   (`403 Resources not authorized.`).
//! - A key without the scope answers `403 Scope not authorized.`, no key
//!   `403 Invalid authentication data provided`, a bad key `401 Invalid API
//!   Key`. With a valid key and a bad template, the answers are a 400 and a
//!   bare 500: the key is checked first, so a 401 or a 403 means nothing was
//!   created. That is the whole case for the fallback below, and why it never
//!   follows any other answer.

use anyhow::{anyhow, Context, Result};
use colored::Colorize;
use reqwest::{Response, StatusCode};

use rbx_core::api::{
    api_status, execute_create_with_retry_policy, execute_with_retry, may_have_landed,
    roblox_message, unconfirmed, ApiError, RetryPolicy,
};

use super::places::CreatePlaceResponse;
use super::universes::{CreateUniverseResponse, DEFAULT_TEMPLATE_PLACE_ID};
use super::RbxClient;

/// A cookie a run can use without asking anybody.
///
/// Two sources qualify: an explicit `--cookie` / `RBX_COOKIE` with a value,
/// and `--auto-cookie`, the standing yes to a signed-in Studio. An interactive
/// run with neither would be asked about Studio, and a refused key is not the
/// moment for a new question: the run was confirmed for the key, and the
/// answer to a credential prompt in the middle of it is too easy to give
/// without reading. So a run without one of the two stops instead, and says
/// how to get either.
///
/// Decided from the flags, resolved only when a key is refused: a run whose
/// key is accepted never looks a cookie up, and so never prints the notice
/// that it used one.
#[derive(Debug, Clone)]
pub(crate) struct QuietCookie {
    explicit: Option<String>,
    no_auto: bool,
    auto: bool,
}

impl QuietCookie {
    /// The cookie `global` names without a prompt, or `None` when it names
    /// none: no cookie flag at all, `RBX_COOKIE=`, or Studio without
    /// `--auto-cookie`.
    pub(crate) fn from_flags(global: &rbx_core::GlobalFlags) -> Option<Self> {
        let available = match global.cookie.as_deref() {
            Some(cookie) => !rbx_core::env::cookie_refused(Some(cookie)),
            None => global.auto_cookie && !global.no_auto_cookie,
        };
        available.then(|| Self {
            explicit: global.cookie.clone(),
            no_auto: global.no_auto_cookie,
            auto: global.auto_cookie,
        })
    }

    /// The cookie itself. `None` when `--auto-cookie` found no Studio.
    ///
    /// The same chain as every other cookie in the suite, so it announces an
    /// auto-detected one the same way. It cannot prompt: an explicit value is
    /// returned as it is, and the Studio lookup is reached only with the
    /// standing yes.
    fn resolve(&self) -> Option<String> {
        rbx_core::env::resolve_cookie(self.explicit.as_deref(), self.no_auto, self.auto)
    }
}

/// A write the key was asked to make, for what a refusal says.
#[derive(Debug, Clone, Copy)]
enum KeyedWrite {
    CreateUniverse,
    CreatePlace,
    RenamePlace,
}

impl KeyedWrite {
    fn scope(self) -> &'static str {
        match self {
            Self::CreateUniverse => "universe:write",
            Self::CreatePlace | Self::RenamePlace => "universe.place:write",
        }
    }

    fn what(self) -> &'static str {
        match self {
            Self::CreateUniverse => "creating a universe",
            Self::CreatePlace => "creating a place",
            Self::RenamePlace => "renaming a place",
        }
    }
}

/// Advice on a keyed create that may have gone through.
const UNIVERSE_UNCONFIRMED: &str = "Roblox may have created the universe before the answer was \
     lost. Check the owner's experiences on the Creator Dashboard before running this again: a \
     universe cannot be deleted.";

const PLACE_UNCONFIRMED: &str = "Roblox may have created the place before the answer was lost. \
     Check the universe with `rbx init list-places --universe-id <id>` before running this \
     again.";

impl RbxClient {
    /// Create a universe with the key when the run has one, with the cookie
    /// otherwise, and with the cookie after a refused key when it may.
    pub async fn create_universe(
        &self,
        template_place_id: Option<u64>,
        group_id: Option<u64>,
    ) -> Result<CreateUniverseResponse> {
        let Some(key) = self.api_key.as_deref() else {
            return self
                .create_universe_with_cookie(template_place_id, group_id)
                .await;
        };
        match self
            .create_universe_with_key(key, template_place_id, group_id)
            .await
        {
            Ok(created) => Ok(created),
            Err(error) => {
                self.after_key_failure(error, KeyedWrite::CreateUniverse)
                    .await?
                    .create_universe_with_cookie(template_place_id, group_id)
                    .await
            }
        }
    }

    /// Create a place, choosing the credential as [`Self::create_universe`]
    /// does.
    pub async fn create_place(
        &self,
        universe_id: u64,
        template_place_id: Option<u64>,
    ) -> Result<CreatePlaceResponse> {
        let Some(key) = self.api_key.as_deref() else {
            return self
                .create_place_with_cookie(universe_id, template_place_id)
                .await;
        };
        match self
            .create_place_with_key(key, universe_id, template_place_id)
            .await
        {
            Ok(created) => Ok(created),
            Err(error) => {
                self.after_key_failure(error, KeyedWrite::CreatePlace)
                    .await?
                    .create_place_with_cookie(universe_id, template_place_id)
                    .await
            }
        }
    }

    /// Rename a place, choosing the credential as [`Self::create_universe`]
    /// does.
    ///
    /// `universe_id` is what the Open Cloud route is addressed by, and the
    /// legacy one does not need: a keyed client without it is a caller's bug,
    /// since `rename-place` resolves it before asking anything.
    pub async fn rename_place(
        &self,
        universe_id: Option<u64>,
        place_id: u64,
        name: &str,
    ) -> Result<()> {
        let Some(key) = self.api_key.as_deref() else {
            return self.rename_place_with_cookie(place_id, name).await;
        };
        let universe_id = universe_id.ok_or_else(|| {
            anyhow!("renaming place {place_id} with an API key needs its universe id")
        })?;
        match self
            .rename_place_with_key(key, universe_id, place_id, name)
            .await
        {
            Ok(()) => Ok(()),
            Err(error) => {
                self.after_key_failure(error, KeyedWrite::RenamePlace)
                    .await?
                    .rename_place_with_cookie(place_id, name)
                    .await
            }
        }
    }

    async fn create_universe_with_key(
        &self,
        key: &str,
        template_place_id: Option<u64>,
        group_id: Option<u64>,
    ) -> Result<CreateUniverseResponse> {
        let template = template_place_id.unwrap_or(DEFAULT_TEMPLATE_PLACE_ID);
        // Bound first so the receiver sits on the line with `.join(`, which is
        // where `rbx-spec-drift` reads the host from.
        let apis = &self.hosts().apis;
        let mut url = apis.join("/universes/v1/universes/create");
        if let Some(gid) = group_id {
            url.push_str(&format!("?groupId={gid}"));
        }
        // The cookie path's body, unchanged: `isPublish` is left to Roblox's
        // default, which is what every universe this tool made got.
        let body = serde_json::json!({ "templatePlaceId": template });
        // Sent once: after a 5xx or a timeout the universe may exist, and a
        // second request would make a second one that cannot be deleted.
        let response = execute_create_with_retry_policy(
            || self.client.post(&url).header("x-api-key", key).json(&body),
            &RetryPolicy::default(),
        )
        .await
        .map_err(|error| unconfirmed(error, UNIVERSE_UNCONFIRMED))
        .context("Failed to create universe")?;
        parse(response).await
    }

    async fn create_place_with_key(
        &self,
        key: &str,
        universe_id: u64,
        template_place_id: Option<u64>,
    ) -> Result<CreatePlaceResponse> {
        let template = template_place_id.unwrap_or(DEFAULT_TEMPLATE_PLACE_ID);
        let apis = &self.hosts().apis;
        let url = apis.join(&format!(
            "/universes/v1/user/universes/{universe_id}/places"
        ));
        // `anyLatestVersion` is left out, as on the cookie path.
        let body = serde_json::json!({ "templatePlaceId": template });
        let response = execute_create_with_retry_policy(
            || self.client.post(&url).header("x-api-key", key).json(&body),
            &RetryPolicy::default(),
        )
        .await
        .map_err(|error| unconfirmed(error, PLACE_UNCONFIRMED))
        .context("Failed to create place")?;
        parse(response).await
    }

    /// `PATCH` the place's `displayName`. Retried like any write that sets a
    /// value outright: a second arrival sets the same name.
    async fn rename_place_with_key(
        &self,
        key: &str,
        universe_id: u64,
        place_id: u64,
        name: &str,
    ) -> Result<()> {
        let apis = &self.hosts().apis;
        let url = apis.join(&format!(
            "/cloud/v2/universes/{universe_id}/places/{place_id}?updateMask=displayName"
        ));
        let body = serde_json::json!({ "displayName": name });
        execute_with_retry(|| async {
            Ok(self
                .client
                .patch(&url)
                .header("x-api-key", key)
                .json(&body)
                .send()
                .await?)
        })
        .await
        .with_context(|| format!("Failed to rename place {place_id}"))?;
        Ok(())
    }

    /// What follows a keyed write that failed: the cookie client to do it
    /// again with, or the error to stop on.
    ///
    /// Only a refusal of the key falls back, a 401 or a 403 that came
    /// straight from the route: Roblox checks the key before anything else,
    /// so nothing was made. Any other failure (a 400, a 5xx, a network error,
    /// a redirect) is returned as it is, because a create may have gone
    /// through behind it, and doing it again with the cookie would make a
    /// second one.
    async fn after_key_failure(
        &self,
        error: anyhow::Error,
        write: KeyedWrite,
    ) -> Result<RbxClient> {
        if !key_refused(&error) {
            return Err(error);
        }
        let why = refusal(&error, write);
        let Some(cookie) = self.fallback.as_ref().and_then(QuietCookie::resolve) else {
            return Err(error.context(format!(
                "{why}\n  Nothing was {done}. Either give the key `{scope}` on all \
                 experiences, or unset RBX_API_KEY (and drop --api-key) to use the session \
                 cookie. With --cookie, RBX_COOKIE or --auto-cookie set, rbx falls back to the \
                 cookie on its own.",
                done = done(write),
                scope = write.scope(),
            )));
        };

        let mut client = RbxClient::new(Some(cookie));
        client.hosts = self.hosts.clone();
        client
            .require_valid_session()
            .await
            .map_err(|e| e.context(why.clone()))?;
        let account = client
            .known_account()
            .await
            .map(|a| format!(" as {}", a.label()))
            .unwrap_or_default();
        eprintln!(
            "{} {why} Falling back to the session cookie{account}.",
            "warning:".yellow().bold(),
        );
        Ok(client)
    }
}

/// Whether `error` is Roblox refusing the key, and nothing else: a 401 or a
/// 403, from the route itself rather than after a redirect.
fn key_refused(error: &anyhow::Error) -> bool {
    !may_have_landed(error)
        && matches!(
            api_status(error),
            Some(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
        )
}

/// One sentence on why the key was refused, with Roblox's own words.
fn refusal(error: &anyhow::Error, write: KeyedWrite) -> String {
    let said = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<ApiError>())
        .map(|e| roblox_message(e.body()).unwrap_or_else(|| e.body().trim().to_string()))
        .filter(|message| !message.is_empty())
        .map(|message| format!(" ({message})"))
        .unwrap_or_default();
    if api_status(error) == Some(StatusCode::UNAUTHORIZED) {
        return format!(
            "Roblox did not accept the API key for {}{said}: it is wrong, expired or revoked.",
            write.what()
        );
    }
    format!(
        "Roblox refused the API key for {}{said}: the key needs `{}` granted on all \
         experiences, since Roblox refuses this route to a key narrowed to some of them.",
        write.what(),
        write.scope()
    )
}

fn done(write: KeyedWrite) -> &'static str {
    match write {
        KeyedWrite::CreateUniverse | KeyedWrite::CreatePlace => "created",
        KeyedWrite::RenamePlace => "renamed",
    }
}

async fn parse<T: serde::de::DeserializeOwned>(response: Response) -> Result<T> {
    let body = response.text().await?;
    serde_json::from_str(&body)
        .map_err(|e| anyhow!("Failed to parse response: {}\nBody: {}", e, body))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use serde_json::json;
    use wiremock::matchers::{body_json, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const UNIVERSE: u64 = 66778899001;
    const PLACE: u64 = 109876543210987;
    const TEMPLATE: u64 = 95206881;

    fn keyed(server: &MockServer, fallback: Option<QuietCookie>) -> RbxClient {
        RbxClient::with_api_key("test-key", fallback).with_base_url(server.uri())
    }

    fn explicit_cookie() -> Option<QuietCookie> {
        QuietCookie::from_flags(&rbx_core::GlobalFlags {
            cookie: Some("test-cookie".into()),
            ..rbx_core::GlobalFlags::default()
        })
    }

    async fn answer_create_universe(server: &MockServer, status: u16, body: serde_json::Value) {
        Mock::given(method("POST"))
            .and(path("/universes/v1/universes/create"))
            .and(header("x-api-key", "test-key"))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(server)
            .await;
    }

    async fn answer_session(server: &MockServer) {
        Mock::given(method("GET"))
            .and(path("/v1/users/authenticated"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "id": 1234567890, "name": "builder" })),
            )
            .mount(server)
            .await;
    }

    /// The cookie path's create, answering only to the cookie.
    async fn answer_create_universe_with_cookie(server: &MockServer) {
        Mock::given(method("POST"))
            .and(path("/universes/v1/universes/create"))
            .and(header("cookie", ".ROBLOSECURITY=test-cookie"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "universeId": 2, "rootPlaceId": 3 })),
            )
            .mount(server)
            .await;
    }

    fn scope_refusal() -> serde_json::Value {
        json!({ "errors": [{ "code": 0, "message": "Scope must be configured to allow all resources." }] })
    }

    #[tokio::test]
    async fn a_keyed_create_sends_the_key_and_the_cookie_path_body() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/universes/v1/universes/create"))
            .and(query_param("groupId", "42"))
            .and(header("x-api-key", "test-key"))
            .and(body_json(json!({ "templatePlaceId": TEMPLATE })))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "universeId": UNIVERSE, "rootPlaceId": PLACE })),
            )
            .mount(&server)
            .await;

        let created = keyed(&server, None)
            .create_universe(Some(TEMPLATE), Some(42))
            .await
            .unwrap();

        assert_eq!(created.universe_id, UNIVERSE);
        assert_eq!(created.root_place_id, PLACE);
        let seen = server.received_requests().await.unwrap();
        assert_eq!(seen.len(), 1, "no session check, no CSRF round trip");
        assert!(seen[0].headers.get("cookie").is_none());
        assert!(seen[0].headers.get("x-csrf-token").is_none());
    }

    #[tokio::test]
    async fn a_keyed_place_create_reaches_the_user_route() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(format!(
                "/universes/v1/user/universes/{UNIVERSE}/places"
            )))
            .and(header("x-api-key", "test-key"))
            .and(body_json(json!({ "templatePlaceId": TEMPLATE })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "placeId": PLACE })))
            .mount(&server)
            .await;

        let created = keyed(&server, None)
            .create_place(UNIVERSE, Some(TEMPLATE))
            .await
            .unwrap();

        assert_eq!(created.place_id, PLACE);
    }

    #[tokio::test]
    async fn a_refused_key_falls_back_to_a_cookie_given_outright() {
        let _lock = rbx_core::cookie::test_lock();
        let server = MockServer::start().await;
        answer_create_universe(&server, 403, scope_refusal()).await;
        answer_session(&server).await;
        answer_create_universe_with_cookie(&server).await;

        let created = keyed(&server, explicit_cookie())
            .create_universe(None, None)
            .await
            .unwrap();

        assert_eq!(created.universe_id, 2);
        let creates: Vec<_> = server
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .filter(|r| r.url.path() == "/universes/v1/universes/create")
            .collect();
        assert_eq!(creates.len(), 2, "the key, then the cookie");
        assert!(creates[1].headers.get("x-api-key").is_none());
    }

    #[tokio::test]
    async fn a_refused_key_without_a_quiet_cookie_names_the_scope_and_the_ways_out() {
        let server = MockServer::start().await;
        answer_create_universe(&server, 403, scope_refusal()).await;

        let error = keyed(&server, None)
            .create_universe(None, None)
            .await
            .unwrap_err();
        let shown = format!("{error:#}");

        assert!(shown.contains("`universe:write`"), "{shown}");
        assert!(shown.contains("all experiences"), "{shown}");
        assert!(
            shown.contains("allow all resources"),
            "Roblox's words: {shown}"
        );
        assert!(shown.contains("Nothing was created"), "{shown}");
        assert!(shown.contains("unset RBX_API_KEY"), "{shown}");
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_bad_key_is_called_a_bad_key_rather_than_a_missing_scope() {
        let server = MockServer::start().await;
        answer_create_universe(&server, 401, json!({ "message": "Invalid API Key" })).await;

        let shown = format!(
            "{:#}",
            keyed(&server, None)
                .create_universe(None, None)
                .await
                .unwrap_err()
        );

        assert!(shown.contains("wrong, expired or revoked"), "{shown}");
        assert!(shown.contains("Invalid API Key"), "{shown}");
    }

    /// A 500 may hide a universe that was made. Doing it again with the
    /// cookie would make a second one, so the cookie is not touched even
    /// though the run has one.
    #[tokio::test]
    async fn a_server_error_never_falls_back_and_is_not_resent() {
        let _lock = rbx_core::cookie::test_lock();
        let server = MockServer::start().await;
        answer_create_universe(&server, 500, json!({})).await;
        answer_session(&server).await;
        answer_create_universe_with_cookie(&server).await;

        let error = keyed(&server, explicit_cookie())
            .create_universe(None, None)
            .await
            .unwrap_err();

        let seen = server.received_requests().await.unwrap();
        assert_eq!(seen.len(), 1, "one keyed attempt, nothing else");
        assert!(format!("{error:#}").contains("may have created the universe"));
    }

    /// A 400 is the key accepted and the request refused: a cookie would be
    /// refused the same, and there is no scope to talk about.
    #[tokio::test]
    async fn a_bad_request_never_falls_back() {
        let _lock = rbx_core::cookie::test_lock();
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(format!(
                "/universes/v1/user/universes/{UNIVERSE}/places"
            )))
            .respond_with(ResponseTemplate::new(400).set_body_json(
                json!({ "code": "InvalidRequest", "message": "Invalid template place." }),
            ))
            .mount(&server)
            .await;

        let shown = format!(
            "{:#}",
            keyed(&server, explicit_cookie())
                .create_place(UNIVERSE, Some(1))
                .await
                .unwrap_err()
        );

        assert!(shown.contains("Invalid template place"), "{shown}");
        assert!(!shown.contains("scope"), "{shown}");
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_keyed_rename_patches_the_display_name_through_open_cloud() {
        let server = MockServer::start().await;
        Mock::given(method("PATCH"))
            .and(path(format!(
                "/cloud/v2/universes/{UNIVERSE}/places/{PLACE}"
            )))
            .and(query_param("updateMask", "displayName"))
            .and(header("x-api-key", "test-key"))
            .and(body_json(json!({ "displayName": "Lobby" })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
            .mount(&server)
            .await;

        keyed(&server, None)
            .rename_place(Some(UNIVERSE), PLACE, "Lobby")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_refused_rename_names_the_place_scope() {
        let server = MockServer::start().await;
        Mock::given(method("PATCH"))
            .and(path(format!(
                "/cloud/v2/universes/{UNIVERSE}/places/{PLACE}"
            )))
            .respond_with(ResponseTemplate::new(403).set_body_json(
                json!({ "errors": [{ "code": 0, "message": "Resources not authorized." }] }),
            ))
            .mount(&server)
            .await;

        let shown = format!(
            "{:#}",
            keyed(&server, None)
                .rename_place(Some(UNIVERSE), PLACE, "Lobby")
                .await
                .unwrap_err()
        );

        assert!(shown.contains("`universe.place:write`"), "{shown}");
        assert!(shown.contains("Nothing was renamed"), "{shown}");
    }

    /// No key: the requests these commands always sent, cookie and all.
    #[tokio::test]
    async fn without_a_key_the_cookie_path_is_untouched() {
        let server = MockServer::start().await;
        answer_create_universe_with_cookie(&server).await;

        RbxClient::new(Some("test-cookie".into()))
            .with_base_url(server.uri())
            .create_universe(None, None)
            .await
            .unwrap();

        let seen = server.received_requests().await.unwrap();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].headers.get("x-api-key").is_none());
    }

    #[test]
    fn only_an_explicit_cookie_or_the_standing_yes_is_quiet() {
        let flags = |cookie: Option<&str>, auto: bool| rbx_core::GlobalFlags {
            cookie: cookie.map(str::to_string),
            auto_cookie: auto,
            ..rbx_core::GlobalFlags::default()
        };
        assert!(QuietCookie::from_flags(&flags(Some("c"), false)).is_some());
        assert!(QuietCookie::from_flags(&flags(None, true)).is_some());
        assert!(
            QuietCookie::from_flags(&flags(None, false)).is_none(),
            "Studio without --auto-cookie would ask"
        );
        assert!(
            QuietCookie::from_flags(&flags(Some(""), true)).is_none(),
            "RBX_COOKIE= refuses the cookie"
        );
    }

    #[test]
    fn a_blank_key_is_no_key() {
        let client = RbxClient::for_writes(&rbx_core::GlobalFlags {
            api_key: Some("  ".into()),
            cookie: Some(String::new()),
            ..rbx_core::GlobalFlags::default()
        });
        assert!(!client.uses_api_key());
    }
}
