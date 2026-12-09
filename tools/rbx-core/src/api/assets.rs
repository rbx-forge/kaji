//! The Open Cloud Assets API, typed and nothing more: create an asset, read
//! an operation, read an asset, rename one.
//!
//! A thin client in the manner of [`ConfigsClient`](super::ConfigsClient):
//! no batching, no polling loop, no lockfile. Whoever uploads many assets
//! (`rbx-assets`) or one (`rbx-meta`'s place media) builds its policy on top,
//! so every asset call of the suite goes through the same requests and the
//! same retry rules.
//!
//! The rules that matter:
//!
//! - **A create is never sent twice on a doubt.** It goes through
//!   [`execute_create_with_retry_policy`]: resent on a 429 or a failure to
//!   connect, never after a 5xx or a timeout, because an uploaded asset cannot
//!   be deleted and a second copy is a second moderation exposure. Such a
//!   failure reaches the caller, and [`may_have_landed`](super::may_have_landed)
//!   tells it the asset may exist.
//! - **A read and a rename are retried.** A rename sets two values outright,
//!   so its second arrival changes nothing.
//! - **A refusal names its scope.** `asset:write` for a create, an operation
//!   and a rename; `asset:read` for a read.
//!
//! Routes and fields are the vendored spec's (`Assets_CreateAsset`,
//! `Assets_GetOperation`, `Assets_GetAsset`, `Assets_UpdateAsset`).

use std::fmt;

use anyhow::{bail, Context, Result};
use reqwest::{multipart, Client};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    build_client, execute_create_with_retry_policy, execute_with_retry_policy, needs_scope,
    ApiBase, RetryPolicy,
};

/// Who an asset belongs to. Sent as a decimal string, as the API takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "id", rename_all = "lowercase")]
pub enum Creator {
    User(u64),
    Group(u64),
}

impl Creator {
    fn to_json(self) -> Value {
        match self {
            Creator::User(id) => serde_json::json!({ "userId": id.to_string() }),
            Creator::Group(id) => serde_json::json!({ "groupId": id.to_string() }),
        }
    }

    /// `user` or `group`, as `rbxplace.toml` spells it.
    pub fn kind(self) -> &'static str {
        match self {
            Creator::User(_) => "user",
            Creator::Group(_) => "group",
        }
    }

    pub fn id(self) -> u64 {
        match self {
            Creator::User(id) | Creator::Group(id) => id,
        }
    }
}

impl fmt::Display for Creator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.kind(), self.id())
    }
}

impl From<crate::owner::Owner> for Creator {
    fn from(owner: crate::owner::Owner) -> Self {
        match owner.kind {
            crate::owner::OwnerType::User => Creator::User(owner.id),
            crate::owner::OwnerType::Group => Creator::Group(owner.id),
        }
    }
}

/// `creationContext.assetPrivacy`. `Unspecified` is left out: it is the
/// API's "not set", which the caller says by passing `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetPrivacy {
    Default,
    OpenUse,
    Restricted,
}

impl AssetPrivacy {
    pub fn as_str(self) -> &'static str {
        match self {
            AssetPrivacy::Default => "Default",
            AssetPrivacy::OpenUse => "OpenUse",
            AssetPrivacy::Restricted => "Restricted",
        }
    }
}

/// `moderationResult.moderationState`. The API documents four values and no
/// reason field; anything else it may add later is kept as written rather
/// than read as one of these.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(from = "String", into = "String")]
pub enum ModerationState {
    Unspecified,
    Reviewing,
    Rejected,
    Approved,
    Other(String),
}

impl ModerationState {
    pub fn as_str(&self) -> &str {
        match self {
            ModerationState::Unspecified => "Unspecified",
            ModerationState::Reviewing => "Reviewing",
            ModerationState::Rejected => "Rejected",
            ModerationState::Approved => "Approved",
            ModerationState::Other(other) => other,
        }
    }
}

impl From<String> for ModerationState {
    fn from(value: String) -> Self {
        match value.as_str() {
            "Unspecified" => ModerationState::Unspecified,
            "Reviewing" => ModerationState::Reviewing,
            "Rejected" => ModerationState::Rejected,
            "Approved" => ModerationState::Approved,
            _ => ModerationState::Other(value),
        }
    }
}

impl From<ModerationState> for String {
    fn from(value: ModerationState) -> Self {
        value.as_str().to_string()
    }
}

impl fmt::Display for ModerationState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One new asset: its metadata and its file.
#[derive(Clone)]
pub struct NewAsset {
    /// `assetType`: `Image`, `Audio`, ...
    pub asset_type: String,
    pub display_name: String,
    pub description: String,
    pub creator: Creator,
    pub privacy: Option<AssetPrivacy>,
    /// The name the file part carries. Roblox reads the type from the MIME,
    /// and the name is not shown anywhere, so callers pass a neutral one.
    pub file_name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// Hand-written so a `{:?}` does not dump megabytes of file content.
impl fmt::Debug for NewAsset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewAsset")
            .field("asset_type", &self.asset_type)
            .field("display_name", &self.display_name)
            .field("creator", &self.creator)
            .field("privacy", &self.privacy)
            .field("mime", &self.mime)
            .field("bytes", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// An asset as the API describes it, reduced to the fields read here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetRecord {
    pub asset_id: Option<u64>,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub asset_type: Option<String>,
    pub moderation: Option<ModerationState>,
    /// `Active` or `Archived`.
    pub state: Option<String>,
}

impl AssetRecord {
    fn from_json(value: &Value) -> Self {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        let asset_id = value.get("assetId").and_then(|id| match id {
            Value::String(s) => s.parse().ok(),
            Value::Number(n) => n.as_u64(),
            _ => None,
        });
        let asset_id = asset_id.or_else(|| {
            value
                .get("path")
                .and_then(Value::as_str)
                .and_then(|p| p.strip_prefix("assets/"))
                .and_then(|id| id.parse().ok())
        });
        Self {
            asset_id,
            display_name: text("displayName"),
            description: text("description"),
            asset_type: text("assetType"),
            moderation: value
                .pointer("/moderationResult/moderationState")
                .and_then(Value::as_str)
                .map(|s| ModerationState::from(s.to_string())),
            state: text("state"),
        }
    }
}

/// A long-running operation. `id` is what [`AssetsClient::operation`] takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    pub id: String,
    pub done: bool,
    /// The `error` status, as Roblox wrote it, when the operation failed.
    pub error: Option<Value>,
    /// The asset, once the operation is done.
    pub response: Option<AssetRecord>,
}

impl Operation {
    fn from_body(body: &str, what: &str) -> Result<Self> {
        let value: Value = serde_json::from_str(body)
            .with_context(|| format!("reading the answer to {what}: {body}"))?;
        // `operationId` is required since the 2026-12-05 spec and `path`
        // nullable, so the bare id is read first and the path second.
        let id = value
            .get("operationId")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_string)
            .or_else(|| {
                value
                    .get("path")
                    .and_then(Value::as_str)
                    .and_then(|p| p.strip_prefix("operations/"))
                    .filter(|id| !id.is_empty())
                    .map(str::to_string)
            });
        let Some(id) = id else {
            bail!("Roblox answered {what} with no operation to follow: {body}");
        };
        Ok(Self {
            id,
            done: value.get("done").and_then(Value::as_bool).unwrap_or(false),
            error: value.get("error").filter(|e| !e.is_null()).cloned(),
            response: value
                .get("response")
                .filter(|r| r.is_object())
                .map(AssetRecord::from_json),
        })
    }
}

/// The Assets API with an API key.
#[derive(Clone)]
pub struct AssetsClient {
    client: Client,
    api_key: String,
    base: ApiBase,
    retry: RetryPolicy,
}

/// Hand-written rather than derived, because the derive prints the key.
impl fmt::Debug for AssetsClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssetsClient")
            .field("base", &self.base)
            .field("api_key", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl AssetsClient {
    /// The real host, the suite's shared client, and five retries: a batch of
    /// creates meets the rate limit more often than a single call does.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            client: build_client(),
            api_key: api_key.into(),
            base: ApiBase::default(),
            retry: RetryPolicy {
                max_retries: 5,
                base_backoff_secs: 1,
            },
        }
    }

    /// Point at another host. Tests only.
    pub fn with_base(mut self, base: ApiBase) -> Self {
        self.base = base;
        self
    }

    pub fn with_retry(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    /// `POST /assets/v1/assets`. Answers the operation that makes the asset.
    pub async fn create(&self, asset: &NewAsset) -> Result<Operation> {
        // Checked before anything is sent: a part without its MIME would go
        // out without its file name either, and Roblox would guess.
        multipart::Part::bytes(Vec::new())
            .mime_str(&asset.mime)
            .with_context(|| format!("`{}` is not a valid MIME type", asset.mime))?;
        let url = self.base.join("/assets/v1/assets");
        let mut context = serde_json::json!({ "creator": asset.creator.to_json() });
        if let Some(privacy) = asset.privacy {
            context["assetPrivacy"] = Value::from(privacy.as_str());
        }
        let request = serde_json::json!({
            "assetType": asset.asset_type,
            "displayName": asset.display_name,
            "description": asset.description,
            "creationContext": context,
        })
        .to_string();
        let response = execute_create_with_retry_policy(
            || {
                // Rebuilt per attempt: a multipart body is consumed by sending.
                let form = multipart::Form::new()
                    .part(
                        "request",
                        multipart::Part::text(request.clone())
                            .mime_str("application/json")
                            .expect("a fixed MIME parses"),
                    )
                    .part(
                        "fileContent",
                        multipart::Part::bytes(asset.bytes.clone())
                            .file_name(asset.file_name.clone())
                            .mime_str(&asset.mime)
                            .expect("the MIME was checked before the first attempt"),
                    );
                self.client
                    .post(&url)
                    .header("x-api-key", &self.api_key)
                    .multipart(form)
            },
            &self.retry,
        )
        .await
        .map_err(|e| needs_scope(e, "asset:write", "the asset upload"))?;
        let body = response.text().await?;
        Operation::from_body(&body, "the asset upload")
    }

    /// `GET /assets/v1/operations/{id}`.
    pub async fn operation(&self, id: &str) -> Result<Operation> {
        let url = self.base.join(&format!(
            "/assets/v1/operations/{}",
            super::encode_query_value(id)
        ));
        let response = execute_with_retry_policy(
            || async {
                Ok(self
                    .client
                    .get(&url)
                    .header("x-api-key", &self.api_key)
                    .send()
                    .await?)
            },
            &self.retry,
        )
        .await
        .map_err(|e| needs_scope(e, "asset:write", "reading an upload's operation"))?;
        let body = response.text().await?;
        Operation::from_body(&body, "the operation read")
    }

    /// `GET /assets/v1/assets/{id}`: the whole asset, its moderation state
    /// included.
    pub async fn get(&self, asset_id: u64) -> Result<AssetRecord> {
        let url = self.base.join(&format!("/assets/v1/assets/{asset_id}"));
        let response = execute_with_retry_policy(
            || async {
                Ok(self
                    .client
                    .get(&url)
                    .header("x-api-key", &self.api_key)
                    .send()
                    .await?)
            },
            &self.retry,
        )
        .await
        .map_err(|e| needs_scope(e, "asset:read", &format!("reading asset {asset_id}")))?;
        let body = response.text().await?;
        let value: Value = serde_json::from_str(&body)
            .with_context(|| format!("reading asset {asset_id}: {body}"))?;
        Ok(AssetRecord::from_json(&value))
    }

    /// `PATCH /assets/v1/assets/{id}?updateMask=displayName,description`.
    /// Answers the operation that applies it.
    pub async fn rename(
        &self,
        asset_id: u64,
        display_name: &str,
        description: &str,
    ) -> Result<Operation> {
        let url = self.base.join(&format!(
            "/assets/v1/assets/{asset_id}?updateMask=displayName%2Cdescription"
        ));
        let request = serde_json::json!({
            "assetId": asset_id.to_string(),
            "displayName": display_name,
            "description": description,
        })
        .to_string();
        let response = execute_with_retry_policy(
            || async {
                let form = multipart::Form::new().part(
                    "request",
                    multipart::Part::text(request.clone()).mime_str("application/json")?,
                );
                Ok(self
                    .client
                    .patch(&url)
                    .header("x-api-key", &self.api_key)
                    .multipart(form)
                    .send()
                    .await?)
            },
            &self.retry,
        )
        .await
        .map_err(|e| needs_scope(e, "asset:write", &format!("renaming asset {asset_id}")))?;
        let body = response.text().await?;
        Operation::from_body(&body, &format!("renaming asset {asset_id}"))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn client(server: &MockServer) -> AssetsClient {
        AssetsClient::new("secret")
            .with_base(ApiBase::new(server.uri()))
            .with_retry(RetryPolicy {
                max_retries: 2,
                base_backoff_secs: 0,
            })
    }

    fn image() -> NewAsset {
        NewAsset {
            asset_type: "Image".into(),
            display_name: "Image".into(),
            description: "Image".into(),
            creator: Creator::Group(1234567890),
            privacy: Some(AssetPrivacy::Default),
            file_name: "asset.png".into(),
            mime: "image/png".into(),
            bytes: b"PNG".to_vec(),
        }
    }

    /// The body Roblox reads: a `request` part in JSON and the file with its
    /// MIME, the creator id as a decimal string.
    #[tokio::test]
    async fn a_create_sends_the_metadata_and_the_file() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/assets/v1/assets"))
            .and(header("x-api-key", "secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "path": "operations/op-1", "operationId": "op-1", "done": false
            })))
            .mount(&server)
            .await;

        let op = client(&server).create(&image()).await.unwrap();
        assert_eq!(op.id, "op-1");
        assert!(!op.done);

        let sent = &server.received_requests().await.unwrap()[0];
        let body = String::from_utf8_lossy(&sent.body);
        assert!(body.contains(r#""groupId":"1234567890""#), "{body}");
        assert!(body.contains(r#""assetPrivacy":"Default""#), "{body}");
        assert!(body.contains(r#""displayName":"Image""#), "{body}");
        assert!(body.contains("Content-Type: image/png"), "{body}");
    }

    /// An invalid MIME is an error before anything is sent, not a part
    /// silently stripped of its MIME and file name.
    #[tokio::test]
    async fn an_invalid_mime_is_refused_before_sending() {
        let server = MockServer::start().await;
        let mut asset = image();
        asset.mime = "not a mime".into();
        let error = client(&server).create(&asset).await.unwrap_err();
        assert!(format!("{error:#}").contains("not a mime"), "{error:#}");
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    /// A 5xx after the create left may hide an asset that exists: it is not
    /// sent again.
    #[tokio::test]
    async fn a_create_answered_with_a_server_error_is_not_sent_twice() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        let error = client(&server).create(&image()).await.unwrap_err();
        assert!(crate::api::may_have_landed(&error));
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_refused_create_names_the_scope() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(403).set_body_string("{}"))
            .mount(&server)
            .await;

        let error = client(&server).create(&image()).await.unwrap_err();
        assert!(error.to_string().contains("asset:write"), "{error}");
    }

    #[tokio::test]
    async fn a_finished_operation_carries_the_id_and_the_moderation_state() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/assets/v1/operations/op-1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "path": "operations/op-1",
                "done": true,
                "response": {
                    "path": "assets/1234567890",
                    "assetId": "1234567890",
                    "displayName": "Image",
                    "moderationResult": { "moderationState": "Reviewing" }
                }
            })))
            .mount(&server)
            .await;

        let op = client(&server).operation("op-1").await.unwrap();
        assert!(op.done);
        let asset = op.response.unwrap();
        assert_eq!(asset.asset_id, Some(1234567890));
        assert_eq!(asset.moderation, Some(ModerationState::Reviewing));
    }

    #[tokio::test]
    async fn a_read_is_retried_after_a_server_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/assets/v1/assets/7"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "assetId": "7", "state": "Active",
                "moderationResult": { "moderationState": "Approved" }
            })))
            .mount(&server)
            .await;

        let asset = client(&server).get(7).await.unwrap();
        assert_eq!(asset.moderation, Some(ModerationState::Approved));
        assert_eq!(asset.state.as_deref(), Some("Active"));
    }

    #[tokio::test]
    async fn a_read_refused_names_asset_read() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403).set_body_string("{}"))
            .mount(&server)
            .await;
        let error = client(&server).get(7).await.unwrap_err();
        assert!(error.to_string().contains("asset:read"), "{error}");
    }

    #[tokio::test]
    async fn a_rename_patches_the_two_fields_only() {
        let server = MockServer::start().await;
        Mock::given(method("PATCH"))
            .and(path("/assets/v1/assets/7"))
            .and(query_param("updateMask", "displayName,description"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "operationId": "op-2", "done": true
            })))
            .mount(&server)
            .await;

        let op = client(&server).rename(7, "Image", "Image").await.unwrap();
        assert!(op.done);
        let sent = &server.received_requests().await.unwrap()[0];
        let body = String::from_utf8_lossy(&sent.body);
        assert!(body.contains(r#""assetId":"7""#), "{body}");
        assert!(body.contains(r#""description":"Image""#), "{body}");
    }

    #[test]
    fn an_unknown_moderation_state_is_kept_as_written() {
        let state = ModerationState::from("Escalated".to_string());
        assert_eq!(state.as_str(), "Escalated");
        assert_ne!(state, ModerationState::Approved);
    }

    #[test]
    fn debug_hides_the_key_and_the_bytes() {
        let shown = format!("{:?} {:?}", AssetsClient::new("aaaaBBBB"), image());
        assert!(!shown.contains("aaaaBBBB"), "{shown}");
        assert!(!shown.contains("80, 78, 71"), "{shown}");
    }
}
