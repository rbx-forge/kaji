//! Clients for the two services a session is read from.

use anyhow::Result;
use reqwest::Client;

use rbx_core::api::{
    build_client, encode_query_value, execute_json, explain_missing_scope, ApiBase,
};

use crate::model::{ClientLogPage, PlaySessionPage, PlaySessionQuery, SessionPlaces};

/// Roblox caps client log pages at 100, and clamps a larger ask.
pub const MAX_PAGE_SIZE: u32 = 100;

#[derive(Debug, Clone)]
pub struct SessionsApi {
    client: Client,
    base: ApiBase,
    api_key: String,
}

impl SessionsApi {
    pub fn new(api_key: impl Into<String>, base: ApiBase) -> Self {
        Self {
            client: build_client(),
            base,
            api_key: api_key.into(),
        }
    }

    /// The places that had sessions in the last 30 days, with their versions.
    pub async fn places(&self, universe_id: u64) -> Result<SessionPlaces> {
        let url = self.base.join(&format!(
            "/universe-session-metadata-service/v1/universes/{universe_id}/places"
        ));
        execute_json(|| {
            let request = self.client.get(&url).header("x-api-key", &self.api_key);
            async move { request.send().await.map_err(Into::into) }
        })
        .await
        .map_err(explain_missing_scope)
    }

    /// The sessions matching `query`, newest first, at most 500.
    ///
    /// A POST that only reads. Retrying it is as safe as retrying a GET.
    pub async fn query(
        &self,
        universe_id: u64,
        query: &PlaySessionQuery,
    ) -> Result<PlaySessionPage> {
        let url = self.base.join(&format!(
            "/universe-session-metadata-service/v1/universes/{universe_id}/play-sessions/query"
        ));
        execute_json(|| {
            let request = self
                .client
                .post(&url)
                .header("x-api-key", &self.api_key)
                .json(query);
            async move { request.send().await.map_err(Into::into) }
        })
        .await
        .map_err(explain_missing_scope)
    }

    /// One page of what a client logged during a session, oldest first.
    ///
    /// `filter` is a CEL expression, already built. A job id or a place that
    /// does not match the session is answered with an empty page and a 200,
    /// not an error, so callers take both from the session row rather than
    /// from the user.
    #[allow(clippy::too_many_arguments)]
    pub async fn client_logs(
        &self,
        universe_id: u64,
        place_id: &str,
        job_id: &str,
        session_id: &str,
        filter: Option<&str>,
        page_size: u32,
        page_token: Option<&str>,
    ) -> Result<ClientLogPage> {
        let mut url = self.base.join(&format!(
            "/server-management/v1/universes/{universe_id}/places/{}/game-servers/{}\
             /client-sessions/{}/logs",
            encode_query_value(place_id),
            encode_query_value(job_id),
            encode_query_value(session_id),
        ));
        // Ordered explicitly: left to itself this endpoint answers newest
        // first, observed live, and a log read bottom-up is a log misread.
        url.push_str(&format!(
            "?MaxPageSize={}&OrderBy=message_timestamp",
            page_size.min(MAX_PAGE_SIZE)
        ));
        if let Some(filter) = filter {
            url.push_str("&Filter=");
            url.push_str(&encode_query_value(filter));
        }
        if let Some(token) = page_token {
            url.push_str("&PageToken=");
            url.push_str(&encode_query_value(token));
        }

        execute_json(|| {
            let request = self.client.get(&url).header("x-api-key", &self.api_key);
            async move { request.send().await.map_err(Into::into) }
        })
        .await
        .map_err(explain_missing_scope)
    }
}
