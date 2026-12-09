//! Public reads about an asset, from the legacy web hosts, with no credential.
//!
//! Two endpoints, both undocumented and both readable for any asset id:
//!
//! - `thumbnails.roblox.com/v1/assets`: many ids per call, and a `state` per
//!   id. `Blocked` is what a player sees after a moderation removal, so it is
//!   the signal a takedown notice is about, which Open Cloud's own moderation
//!   state may not show.
//! - `economy.roblox.com/v2/assets/{id}/details`: one id per call; name,
//!   description, type and creator, for any asset, which tells whether an id
//!   is ours at all.
//!
//! Every request goes through [`get_without_credentials`], so an API key or a
//! cookie never reaches these hosts, and through the retry layer, so a 429 is
//! waited out on the server's own headers and given up past its cap. They are
//! best effort by nature: a caller shows what they say and never gates a
//! write on them.
//!
//! Other copies of these reads remain, to move here when those tools are
//! next touched: `rbx-observe` calls the same thumbnails route
//! (`/v1/assets`) and economy details route (`/v2/assets/{id}/details`),
//! `rbx-download` calls the economy details route, and `rbx-shop` and
//! `rbx-meta` read other thumbnail routes.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::api::{execute_with_retry, get_without_credentials};

pub const THUMBNAILS_HOST: &str = "https://thumbnails.roblox.com";
pub const ECONOMY_HOST: &str = "https://economy.roblox.com";

/// The most ids sent in one thumbnails call. 100 is the cap in common use;
/// the measurement this rests on is in rbx-assets' documentation.
pub const THUMBNAIL_BATCH: usize = 100;

/// One asset's thumbnail as the public service reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetThumbnail {
    pub target_id: u64,
    /// `Completed`, `Pending`, `Blocked`, `Error`, ...
    pub state: String,
    #[serde(default)]
    pub image_url: Option<String>,
}

#[derive(Deserialize)]
struct ThumbnailPage {
    #[serde(default)]
    data: Vec<AssetThumbnail>,
}

/// The thumbnails of `ids`, in calls of at most [`THUMBNAIL_BATCH`], one after
/// another.
pub async fn asset_thumbnails(ids: &[u64]) -> Result<Vec<AssetThumbnail>> {
    asset_thumbnails_from(THUMBNAILS_HOST, ids).await
}

/// [`asset_thumbnails`] against another host. Tests only.
pub async fn asset_thumbnails_from(host: &str, ids: &[u64]) -> Result<Vec<AssetThumbnail>> {
    let mut out = Vec::with_capacity(ids.len());
    for chunk in ids.chunks(THUMBNAIL_BATCH) {
        let list = chunk
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let url = format!(
            "{}/v1/assets?assetIds={list}&size=150x150&format=Png&isCircular=false",
            host.trim_end_matches('/')
        );
        let response = execute_with_retry(|| get_without_credentials(&url))
            .await
            .context("reading asset thumbnails")?;
        let body = response.text().await?;
        let page: ThumbnailPage = serde_json::from_str(&body)
            .with_context(|| format!("reading the thumbnails answer: {body}"))?;
        out.extend(page.data);
    }
    Ok(out)
}

/// The creator an asset's public details name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetCreator {
    #[serde(rename = "Id", default)]
    pub id: u64,
    #[serde(rename = "Name", default)]
    pub name: String,
    /// `User` or `Group`.
    #[serde(rename = "CreatorType", default)]
    pub creator_type: String,
    /// The user or group id itself (`Id` is an internal agent id).
    #[serde(rename = "CreatorTargetId", default)]
    pub target_id: u64,
}

/// An asset's public details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetDetails {
    #[serde(rename = "AssetId", default)]
    pub asset_id: u64,
    #[serde(rename = "Name", default)]
    pub name: String,
    #[serde(rename = "Description", default)]
    pub description: Option<String>,
    #[serde(rename = "AssetTypeId", default)]
    pub asset_type_id: u32,
    #[serde(rename = "Creator", default)]
    pub creator: Option<AssetCreator>,
    #[serde(rename = "Created", default)]
    pub created: Option<String>,
    #[serde(rename = "Updated", default)]
    pub updated: Option<String>,
}

/// An asset's public details.
pub async fn asset_details(id: u64) -> Result<AssetDetails> {
    asset_details_from(ECONOMY_HOST, id).await
}

/// [`asset_details`] against another host. Tests only.
pub async fn asset_details_from(host: &str, id: u64) -> Result<AssetDetails> {
    let url = format!("{}/v2/assets/{id}/details", host.trim_end_matches('/'));
    let response = execute_with_retry(|| get_without_credentials(&url))
        .await
        .with_context(|| format!("reading the public details of asset {id}"))?;
    let body = response.text().await?;
    serde_json::from_str(&body)
        .with_context(|| format!("reading the public details of asset {id}: {body}"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn thumbnails_go_in_calls_of_one_hundred_ids() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/assets"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{ "targetId": 1, "state": "Blocked", "imageUrl": null }]
            })))
            .mount(&server)
            .await;

        let ids: Vec<u64> = (1..=150).collect();
        let got = asset_thumbnails_from(&server.uri(), &ids).await.unwrap();

        let sent = server.received_requests().await.unwrap();
        assert_eq!(sent.len(), 2);
        let first = sent[0]
            .url
            .query_pairs()
            .find(|(k, _)| k == "assetIds")
            .unwrap()
            .1;
        assert_eq!(first.split(',').count(), 100);
        assert_eq!(got[0].state, "Blocked");
    }

    #[tokio::test]
    async fn no_credential_reaches_the_public_hosts() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/assets/7/details"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "AssetId": 7, "Name": "Image", "AssetTypeId": 1,
                "Creator": { "Id": 1, "Name": "A group", "CreatorType": "Group", "CreatorTargetId": 1234567890 },
                "Created": "2026-12-09T00:00:00Z"
            })))
            .mount(&server)
            .await;

        let details = asset_details_from(&server.uri(), 7).await.unwrap();
        assert_eq!(details.asset_type_id, 1);
        assert_eq!(details.creator.unwrap().target_id, 1234567890);
        let sent = &server.received_requests().await.unwrap()[0];
        assert!(sent.headers.get("x-api-key").is_none());
        assert!(sent.headers.get("cookie").is_none());
    }

    #[tokio::test]
    async fn the_thumbnail_query_names_size_and_format() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(query_param("format", "Png"))
            .and(query_param("size", "150x150"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "data": [] })),
            )
            .mount(&server)
            .await;
        assert!(asset_thumbnails_from(&server.uri(), &[1])
            .await
            .unwrap()
            .is_empty());
    }
}
