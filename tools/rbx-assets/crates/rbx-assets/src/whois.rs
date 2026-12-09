//! Who and what an asset id is, for answering a moderation notice.
//!
//! A notice gives an id and little else. This joins every source that knows
//! something about it, each section marked when it could not be read:
//!
//! | Source | Gives |
//! |---|---|
//! | the lock | hash, kind, path and date at upload, source id, last state |
//! | the sources table | pack name, licence, url |
//! | the working tree | where a file with that content is now |
//! | Open Cloud GetAsset (key) | moderation state, display name, active or archived |
//! | public thumbnails | `Blocked` once moderation removed it |
//! | public economy details | name, type, creator, dates, for any id |
//!
//! The public reads are best effort: undocumented, and never a gate for a
//! sync. A thumbnail `Blocked` or a GetAsset `Rejected` marks the id flagged.

use std::collections::BTreeMap;

use rbx_core::api::assets::{AssetRecord, AssetsClient, ModerationState};
use rbx_core::public::{AssetDetails, AssetThumbnail};
use serde::{Deserialize, Serialize};

use crate::lock::{Entry, Lock};

/// Where a pack of files came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceInfo {
    pub name: String,
    pub licence: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// One section of the answer: the value, or why there is none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Section<T> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
}

impl<T> Section<T> {
    pub fn found(value: T) -> Self {
        Self {
            value: Some(value),
            unavailable: None,
        }
    }

    pub fn missing(why: impl Into<String>) -> Self {
        Self {
            value: None,
            unavailable: Some(why.into()),
        }
    }
}

/// What the lock says about the id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LockFacts {
    pub label: String,
    pub hash: String,
    #[serde(flatten)]
    pub entry: Entry,
}

/// What GetAsset says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CloudFacts {
    pub moderation: Option<String>,
    pub display_name: Option<String>,
    pub state: Option<String>,
}

impl From<AssetRecord> for CloudFacts {
    fn from(record: AssetRecord) -> Self {
        Self {
            moderation: record.moderation.map(|m| m.to_string()),
            display_name: record.display_name,
            state: record.state,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Whois {
    pub id: u64,
    pub lock: Option<LockFacts>,
    pub source: Option<(String, Option<SourceInfo>)>,
    /// Files in the working tree with the locked content.
    pub files: Vec<String>,
    pub cloud: Section<CloudFacts>,
    pub thumbnail: Section<AssetThumbnail>,
    pub details: Section<AssetDetails>,
    pub flagged: bool,
}

/// When the economy details are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Details {
    /// For every id: a single `whois`.
    Always,
    /// For flagged ids only: the `--all` sweep, one call per id against an
    /// unpublished limit, spent where it matters.
    Flagged,
}

/// The public hosts, for tests.
#[derive(Debug, Clone)]
pub struct PublicHosts {
    pub thumbnails: String,
    pub economy: String,
}

impl Default for PublicHosts {
    fn default() -> Self {
        Self {
            thumbnails: rbx_core::public::THUMBNAILS_HOST.to_string(),
            economy: rbx_core::public::ECONOMY_HOST.to_string(),
        }
    }
}

/// Everything known about `ids`. `index` maps a content hash to the files
/// that hold it now. `engine` is `None` without a key.
pub async fn whois(
    ids: &[u64],
    lock: &Lock,
    sources: &BTreeMap<String, SourceInfo>,
    index: &BTreeMap<String, Vec<String>>,
    client: Option<&AssetsClient>,
    details: Details,
    hosts: &PublicHosts,
) -> Vec<Whois> {
    let thumbnails: Result<BTreeMap<u64, AssetThumbnail>, String> =
        rbx_core::public::asset_thumbnails_from(&hosts.thumbnails, ids)
            .await
            .map(|list| list.into_iter().map(|t| (t.target_id, t)).collect())
            .map_err(|e| format!("{e:#}"));

    let mut out = Vec::with_capacity(ids.len());
    for &id in ids {
        let lock_facts = lock.find_id(id).map(|(label, hash, entry)| LockFacts {
            label: label.to_string(),
            hash: hash.to_string(),
            entry: entry.clone(),
        });
        let source = lock_facts
            .as_ref()
            .and_then(|f| f.entry.source.clone())
            .map(|s| {
                let info = sources.get(&s).cloned();
                (s, info)
            });
        let files = lock_facts
            .as_ref()
            .and_then(|f| index.get(&f.hash).cloned())
            .unwrap_or_default();
        let cloud = match client {
            None => Section::missing("no API key: pass --api-key or set RBX_API_KEY"),
            Some(client) => match client.get(id).await {
                Ok(record) => Section::found(CloudFacts::from(record)),
                Err(e) => Section::missing(format!("{e:#}")),
            },
        };
        let thumbnail = match &thumbnails {
            Ok(map) => match map.get(&id) {
                Some(t) => Section::found(t.clone()),
                None => Section::missing("the thumbnail service did not list this id"),
            },
            Err(e) => Section::missing(e.clone()),
        };
        let flagged = thumbnail
            .value
            .as_ref()
            .is_some_and(|t| t.state == "Blocked")
            || cloud.value.as_ref().is_some_and(|c| {
                c.moderation.as_deref() == Some(ModerationState::Rejected.as_str())
            });
        let details = if details == Details::Always || flagged {
            match rbx_core::public::asset_details_from(&hosts.economy, id).await {
                Ok(d) => Section::found(d),
                Err(e) => Section::missing(format!("{e:#}")),
            }
        } else {
            Section::missing("not read in a sweep unless flagged (pass --details)")
        };
        out.push(Whois {
            id,
            lock: lock_facts,
            source,
            files,
            cloud,
            thumbnail,
            details,
            flagged,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn a_blocked_thumbnail_flags_the_id_and_reads_its_details() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/assets"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [
                    { "targetId": 1, "state": "Blocked" },
                    { "targetId": 2, "state": "Completed" }
                ]
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v2/assets/1/details"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "AssetId": 1, "Name": "Image", "AssetTypeId": 1
            })))
            .mount(&server)
            .await;

        let mut lock = Lock::new();
        lock.section_mut("owner").insert(
            "h".into(),
            Entry {
                id: 1,
                kind: "image".into(),
                bleed: Some(false),
                moderation: None,
                since: None,
                uploaded: Some("2026-12-09".into()),
                path: Some("art/a.png".into()),
                source: Some("pack".into()),
                also: vec![],
            },
        );
        let sources = BTreeMap::from([(
            "pack".to_string(),
            SourceInfo {
                name: "A pack".into(),
                licence: "CC0-1.0".into(),
                url: None,
            },
        )]);
        let index = BTreeMap::from([("h".to_string(), vec!["art/moved.png".to_string()])]);
        let hosts = PublicHosts {
            thumbnails: server.uri(),
            economy: server.uri(),
        };
        let out = whois(
            &[1, 2],
            &lock,
            &sources,
            &index,
            None,
            Details::Flagged,
            &hosts,
        )
        .await;

        assert!(out[0].flagged);
        assert_eq!(out[0].files, ["art/moved.png"]);
        assert_eq!(
            out[0].source.as_ref().unwrap().1.as_ref().unwrap().licence,
            "CC0-1.0"
        );
        assert_eq!(out[0].details.value.as_ref().unwrap().name, "Image");
        assert!(!out[1].flagged);
        assert!(out[1].details.value.is_none());
        assert!(out[1].lock.is_none());
    }
}
