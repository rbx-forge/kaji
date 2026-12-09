//! The upload engine: create an asset and follow its operation, read
//! moderation states until they settle, rename an asset.
//!
//! It knows nothing of a CLI, a config file or a lock: it takes prepared bytes
//! and names, and answers ids and states. Another tool uploads through it the
//! way `rbx-assets` does. The HTTP calls are `rbx_core::api::assets`; this
//! adds the waiting.
//!
//! Waiting, as measured and decided:
//!
//! - An operation is polled from 1 s, doubling, capped at 8 s, for 2 minutes.
//! - A moderation wait reads each id with GetAsset from 5 s, doubling to 60 s,
//!   until every id is `Approved`, one is `Rejected`, or the time is up.
//!   `Unspecified`, a missing state, a 429 or a 5xx is read again next round;
//!   a 401, 403 or 404 stops the wait, and is never taken for approval.

use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::{anyhow, Result};
use rbx_core::api::assets::{
    AssetPrivacy, AssetRecord, AssetsClient, Creator, ModerationState, NewAsset, Operation,
};
use rbx_core::api::{api_status, may_have_landed};
use tokio::time::Instant;

use crate::kind::Prepared;
use crate::naming::Names;

/// How long the engine waits, and how often it asks.
#[derive(Debug, Clone)]
pub struct Timing {
    pub operation_first: Duration,
    pub operation_cap: Duration,
    pub operation_total: Duration,
    pub moderation_first: Duration,
    pub moderation_cap: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            operation_first: Duration::from_secs(1),
            operation_cap: Duration::from_secs(8),
            operation_total: Duration::from_secs(120),
            moderation_first: Duration::from_secs(5),
            moderation_cap: Duration::from_secs(60),
        }
    }
}

impl Timing {
    /// Milliseconds instead of seconds, for tests.
    pub fn instant() -> Self {
        Self {
            operation_first: Duration::from_millis(1),
            operation_cap: Duration::from_millis(2),
            operation_total: Duration::from_millis(500),
            moderation_first: Duration::from_millis(1),
            moderation_cap: Duration::from_millis(2),
        }
    }
}

/// One asset to create.
#[derive(Debug, Clone)]
pub struct Upload {
    pub asset_type: String,
    pub names: Names,
    pub privacy: Option<AssetPrivacy>,
    pub prepared: Prepared,
}

/// An asset Roblox made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub id: u64,
    /// The state the finished operation reported, if any.
    pub moderation: Option<ModerationState>,
}

/// Why a create did not give an id.
#[derive(Debug)]
pub enum CreateError {
    /// Roblox refused it: nothing was made.
    Refused(anyhow::Error),
    /// The request left and no answer says what became of it: an asset may
    /// exist. It is not sent again.
    Unconfirmed(anyhow::Error),
}

impl std::fmt::Display for CreateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CreateError::Refused(e) => write!(f, "{e:#}"),
            CreateError::Unconfirmed(e) => write!(
                f,
                "{e:#}. The upload may have gone through: an asset may exist that the lock \
                 does not record. Open Cloud has no call to list a creator's assets, so check \
                 the Creator Hub before sending this file again"
            ),
        }
    }
}

impl std::error::Error for CreateError {}

/// How a moderation wait ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitOutcome {
    AllApproved,
    Rejected { id: u64 },
    TimedOut { pending: Vec<u64> },
}

#[derive(Debug, Clone)]
pub struct Engine {
    client: AssetsClient,
    creator: Creator,
    timing: Timing,
}

impl Engine {
    pub fn new(client: AssetsClient, creator: Creator) -> Self {
        Self {
            client,
            creator,
            timing: Timing::default(),
        }
    }

    pub fn with_timing(mut self, timing: Timing) -> Self {
        self.timing = timing;
        self
    }

    pub fn creator(&self) -> Creator {
        self.creator
    }

    pub fn client(&self) -> &AssetsClient {
        &self.client
    }

    /// Create one asset and follow its operation to the end.
    pub async fn create(&self, upload: Upload) -> Result<Created, CreateError> {
        let asset = NewAsset {
            asset_type: upload.asset_type,
            display_name: upload.names.display_name,
            description: upload.names.description,
            creator: self.creator,
            privacy: upload.privacy,
            // Neutral: the file part's name is not the place to carry a path.
            file_name: format!("asset.{}", upload.prepared.extension),
            mime: upload.prepared.mime.to_string(),
            bytes: upload.prepared.bytes,
        };
        let operation = self.client.create(&asset).await.map_err(|e| {
            if may_have_landed(&e) {
                CreateError::Unconfirmed(e)
            } else {
                CreateError::Refused(e)
            }
        })?;
        let done = self
            .follow(operation)
            .await
            .map_err(CreateError::Unconfirmed)?;
        if let Some(error) = done.error {
            return Err(CreateError::Refused(anyhow!(
                "Roblox reported the upload as failed: {error}"
            )));
        }
        let record = done.response.unwrap_or_default();
        let Some(id) = record.asset_id else {
            return Err(CreateError::Unconfirmed(anyhow!(
                "the finished upload (operation {}) names no asset id",
                done.id
            )));
        };
        Ok(Created {
            id,
            moderation: record.moderation,
        })
    }

    /// Poll an operation until it is done.
    async fn follow(&self, mut operation: Operation) -> Result<Operation> {
        let started = Instant::now();
        let mut delay = self.timing.operation_first;
        while !operation.done {
            if started.elapsed() >= self.timing.operation_total {
                return Err(anyhow!(
                    "operation {} was not done after {} s",
                    operation.id,
                    self.timing.operation_total.as_secs()
                ));
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(self.timing.operation_cap);
            operation = self.client.operation(&operation.id).await?;
        }
        Ok(operation)
    }

    /// One read of one asset.
    pub async fn read(&self, id: u64) -> Result<AssetRecord> {
        self.client.get(id).await
    }

    /// Read `ids` until every one is `Approved`, one is `Rejected`, or
    /// `timeout` has passed. `seen` hears every state read, so a caller
    /// records it as it comes.
    pub async fn wait_approved(
        &self,
        ids: &[u64],
        timeout: Duration,
        mut seen: impl FnMut(u64, &ModerationState) -> Result<()>,
    ) -> Result<WaitOutcome> {
        let started = Instant::now();
        let mut pending: Vec<u64> = ids.to_vec();
        let mut delay = self.timing.moderation_first;
        let mut first = true;
        loop {
            if !first {
                if started.elapsed() >= timeout {
                    return Ok(WaitOutcome::TimedOut { pending });
                }
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(self.timing.moderation_cap);
            }
            first = false;
            let mut still = Vec::new();
            for &id in &pending {
                match self.read(id).await {
                    Ok(record) => match record.moderation {
                        Some(ModerationState::Approved) => {
                            seen(id, &ModerationState::Approved)?;
                        }
                        Some(ModerationState::Rejected) => {
                            seen(id, &ModerationState::Rejected)?;
                            return Ok(WaitOutcome::Rejected { id });
                        }
                        Some(other) => {
                            seen(id, &other)?;
                            still.push(id);
                        }
                        None => still.push(id),
                    },
                    Err(e) if read_again(&e) => still.push(id),
                    Err(e) => {
                        return Err(e.context(format!(
                            "reading the moderation state of asset {id}; it is not taken as \
                             approved"
                        )))
                    }
                }
            }
            if still.is_empty() {
                return Ok(WaitOutcome::AllApproved);
            }
            pending = still;
        }
    }

    /// Read each id once.
    pub async fn read_states(&self, ids: &[u64]) -> BTreeMap<u64, Result<AssetRecord>> {
        let mut out = BTreeMap::new();
        for &id in ids {
            out.insert(id, self.read(id).await);
        }
        out
    }

    /// Set an asset's display name and description, and follow the
    /// operation.
    pub async fn rename(&self, id: u64, names: &Names) -> Result<()> {
        let operation = self
            .client
            .rename(id, &names.display_name, &names.description)
            .await?;
        let done = self.follow(operation).await?;
        if let Some(error) = done.error {
            return Err(anyhow!(
                "Roblox reported renaming asset {id} as failed: {error}"
            ));
        }
        Ok(())
    }
}

/// A read failure worth another round: a 429 or 5xx that outlasted the
/// retries, or a transport failure. A refusal is not.
fn read_again(error: &anyhow::Error) -> bool {
    match api_status(error) {
        Some(status) => status.as_u16() == 429 || status.is_server_error(),
        None => error
            .chain()
            .any(|c| c.downcast_ref::<reqwest::Error>().is_some()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rbx_core::api::{ApiBase, RetryPolicy};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    pub(crate) fn engine(server: &MockServer) -> Engine {
        let client = AssetsClient::new("secret")
            .with_base(ApiBase::new(server.uri()))
            .with_retry(RetryPolicy {
                max_retries: 0,
                base_backoff_secs: 0,
            });
        Engine::new(client, Creator::Group(1234567890)).with_timing(Timing::instant())
    }

    fn upload() -> Upload {
        Upload {
            asset_type: "Image".into(),
            names: Names::new("Image", "Image"),
            privacy: None,
            prepared: Prepared {
                bytes: b"PNG".to_vec(),
                mime: "image/png",
                extension: "png",
            },
        }
    }

    #[tokio::test]
    async fn a_create_follows_its_operation_to_the_id() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "operationId": "op", "done": false
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/assets/v1/operations/op"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "operationId": "op", "done": true,
                "response": { "assetId": "42", "moderationResult": { "moderationState": "Approved" } }
            })))
            .mount(&server)
            .await;

        let created = engine(&server).create(upload()).await.unwrap();
        assert_eq!(created.id, 42);
        assert_eq!(created.moderation, Some(ModerationState::Approved));
        let sent = &server.received_requests().await.unwrap()[0];
        let body = String::from_utf8_lossy(&sent.body);
        assert!(body.contains("filename=\"asset.png\""), "{body}");
    }

    #[tokio::test]
    async fn a_server_error_on_create_is_unconfirmed() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(502))
            .mount(&server)
            .await;
        let error = engine(&server).create(upload()).await.unwrap_err();
        assert!(matches!(error, CreateError::Unconfirmed(_)), "{error}");
    }

    #[tokio::test]
    async fn a_400_on_create_is_a_refusal() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(400).set_body_string("{\"message\":\"bad\"}"))
            .mount(&server)
            .await;
        let error = engine(&server).create(upload()).await.unwrap_err();
        assert!(matches!(error, CreateError::Refused(_)), "{error}");
    }

    async fn asset_states(server: &MockServer, id: u64, states: &[&str]) {
        for (i, state) in states.iter().enumerate() {
            let mock = Mock::given(method("GET"))
                .and(path(format!("/assets/v1/assets/{id}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "assetId": id.to_string(), "moderationResult": { "moderationState": state }
                })));
            let mock = if i + 1 < states.len() {
                mock.up_to_n_times(1)
            } else {
                mock
            };
            mock.mount(server).await;
        }
    }

    #[tokio::test]
    async fn a_wait_reads_until_every_id_is_approved() {
        let server = MockServer::start().await;
        asset_states(&server, 1, &["Reviewing", "Approved"]).await;
        asset_states(&server, 2, &["Approved"]).await;
        let mut seen = Vec::new();
        let outcome = engine(&server)
            .wait_approved(&[1, 2], Duration::from_secs(5), |id, s| {
                seen.push((id, s.clone()));
                Ok(())
            })
            .await
            .unwrap();
        assert_eq!(outcome, WaitOutcome::AllApproved);
        assert!(seen.contains(&(1, ModerationState::Reviewing)));
        assert!(seen.contains(&(1, ModerationState::Approved)));
    }

    #[tokio::test]
    async fn a_wait_stops_at_the_first_rejection() {
        let server = MockServer::start().await;
        asset_states(&server, 1, &["Rejected"]).await;
        let outcome = engine(&server)
            .wait_approved(&[1, 2], Duration::from_secs(5), |_, _| Ok(()))
            .await
            .unwrap();
        assert_eq!(outcome, WaitOutcome::Rejected { id: 1 });
    }

    #[tokio::test]
    async fn a_wait_times_out_with_what_is_still_reviewing() {
        let server = MockServer::start().await;
        asset_states(&server, 1, &["Reviewing"]).await;
        let outcome = engine(&server)
            .wait_approved(&[1], Duration::from_millis(20), |_, _| Ok(()))
            .await
            .unwrap();
        assert_eq!(outcome, WaitOutcome::TimedOut { pending: vec![1] });
    }

    /// A 404 is never read as approval.
    #[tokio::test]
    async fn a_refused_read_stops_the_wait() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(404).set_body_string("{}"))
            .mount(&server)
            .await;
        assert!(engine(&server)
            .wait_approved(&[1], Duration::from_secs(5), |_, _| Ok(()))
            .await
            .is_err());
    }

    #[tokio::test]
    async fn a_server_error_on_a_read_is_read_again() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        asset_states(&server, 1, &["Approved"]).await;
        let outcome = engine(&server)
            .wait_approved(&[1], Duration::from_secs(5), |_, _| Ok(()))
            .await
            .unwrap();
        assert_eq!(outcome, WaitOutcome::AllApproved);
    }
}
