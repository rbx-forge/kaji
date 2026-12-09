//! Reading the moderation state of assets uploaded before.
//!
//! Each id is read on its own: one that cannot be read (archived, another
//! creator's, a 404) is reported beside the others and never taken as
//! approved, and it does not stop the rest. After an asphalt import that is
//! hundreds of reads, where one bad id must not hide every other answer.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use rbx_core::api::assets::{AssetsClient, ModerationState};
use serde::Serialize;

use crate::lock::{Lock, LockStore};

/// What a refresh read.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Refreshed {
    /// Ids read.
    pub read: usize,
    /// Ids whose state changed, with the state now recorded.
    pub changed: Vec<(u64, ModerationState)>,
    /// Ids that could not be read, with why.
    pub unreadable: BTreeMap<u64, String>,
    /// The lock as written.
    #[serde(skip)]
    pub lock: Lock,
}

/// Read again every entry of section `label` that is not `Approved`; only
/// the contents in `only` when it is given (the ones a project uses). The
/// states read are written in one lock update, stamped `today`.
pub async fn refresh(
    client: &AssetsClient,
    store: &dyn LockStore,
    label: &str,
    only: Option<&BTreeSet<String>>,
    today: &str,
) -> Result<Refreshed> {
    let lock = store.load()?;
    let ids: Vec<u64> = lock
        .section(label)
        .into_iter()
        .flatten()
        .filter(|(hash, e)| !e.is_approved() && only.is_none_or(|o| o.contains(*hash)))
        .map(|(_, e)| e.id)
        .collect();

    let mut out = Refreshed::default();
    let mut states = BTreeMap::new();
    for id in ids {
        match client.get(id).await {
            Ok(record) => {
                out.read += 1;
                if let Some(state) = record.moderation {
                    states.insert(id, state);
                }
            }
            Err(e) => {
                out.unreadable.insert(id, format!("{e:#}"));
            }
        }
    }

    let mut changed = Vec::new();
    out.lock = if states.is_empty() {
        lock
    } else {
        store.update(&mut |lock: &mut Lock| {
            changed.clear();
            for entry in lock.section_mut(label).values_mut() {
                if let Some(state) = states.get(&entry.id) {
                    if entry.moderation.as_ref() != Some(state) {
                        entry.observe(state.clone(), today);
                        changed.push((entry.id, state.clone()));
                    }
                }
            }
            Ok(())
        })?
    };
    out.changed = changed;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock::{Entry, MemoryLock};
    use rbx_core::api::{ApiBase, RetryPolicy};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn entry(id: u64) -> Entry {
        Entry {
            id,
            kind: "image".into(),
            bleed: Some(false),
            moderation: Some(ModerationState::Reviewing),
            since: None,
            uploaded: None,
            path: None,
            source: None,
            also: vec![],
        }
    }

    /// A 404 on one id is reported; the other ids are still read and
    /// recorded.
    #[tokio::test]
    async fn one_unreadable_id_does_not_stop_the_others() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/assets/v1/assets/1"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        for id in [2, 3] {
            Mock::given(method("GET"))
                .and(path(format!("/assets/v1/assets/{id}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "moderationResult": { "moderationState": "Approved" }
                })))
                .mount(&server)
                .await;
        }
        let store = MemoryLock::default();
        let mut lock = Lock::new();
        for id in [1, 2, 3] {
            lock.section_mut("owner")
                .insert(format!("h{id}"), entry(id));
        }
        store.save(&lock).unwrap();
        let client = AssetsClient::new("secret")
            .with_base(ApiBase::new(server.uri()))
            .with_retry(RetryPolicy {
                max_retries: 0,
                base_backoff_secs: 0,
            });

        // `h3` is not used by the project: not read.
        let used = BTreeSet::from(["h1".to_string(), "h2".to_string()]);
        let out = refresh(&client, &store, "owner", Some(&used), "2026-12-09")
            .await
            .unwrap();
        assert_eq!(out.read, 1);
        assert_eq!(out.unreadable.keys().copied().collect::<Vec<_>>(), vec![1]);
        assert_eq!(out.changed, vec![(2, ModerationState::Approved)]);
        let lock = store.load().unwrap();
        assert!(lock.get("owner", "h2").unwrap().is_approved());
        assert!(!lock.get("owner", "h1").unwrap().is_approved());
        assert!(!lock.get("owner", "h3").unwrap().is_approved());
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
    }
}
