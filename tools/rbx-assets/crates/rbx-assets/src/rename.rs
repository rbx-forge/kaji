//! Giving assets uploaded before the names the naming policy gives now.
//!
//! Each asset is read first, so one already named is not written again. A
//! rename does not send an asset back to moderation (measured on images).

use anyhow::Result;
use rbx_core::api::assets::AssetsClient;
use serde::Serialize;

use crate::lock::Lock;
use crate::naming::{Names, Naming};

/// One asset whose names differ from the policy's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rename {
    pub id: u64,
    pub hash: String,
    pub names: Names,
    /// The display name it has now.
    pub current: Option<String>,
}

/// What a rename would change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Renames {
    pub todo: Vec<Rename>,
    /// Assets that already carry the policy's names.
    pub already: usize,
    /// Ids that could not be read, with why: not renamed, the others still
    /// read.
    pub unreadable: std::collections::BTreeMap<u64, String>,
}

/// Read every asset of section `label` and list those whose display name or
/// description differs from what `naming` gives.
pub async fn pending(
    client: &AssetsClient,
    lock: &Lock,
    label: &str,
    naming: &dyn Naming,
) -> Result<Renames> {
    let mut out = Renames::default();
    for (hash, entry) in lock.section(label).into_iter().flatten() {
        let names = naming.names(&entry.kind, hash)?;
        let record = match client.get(entry.id).await {
            Ok(record) => record,
            Err(e) => {
                out.unreadable.insert(entry.id, format!("{e:#}"));
                continue;
            }
        };
        if record.display_name.as_deref() == Some(names.display_name.as_str())
            && record.description.as_deref() == Some(names.description.as_str())
        {
            out.already += 1;
        } else {
            out.todo.push(Rename {
                id: entry.id,
                hash: hash.clone(),
                names,
                current: record.display_name,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::engine;
    use crate::lock::Entry;
    use crate::plan::tests::naming;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn entry(id: u64) -> Entry {
        Entry {
            id,
            kind: "image".into(),
            bleed: Some(false),
            moderation: None,
            since: None,
            uploaded: None,
            path: None,
            source: None,
            also: vec![],
        }
    }

    /// Only the asset not yet named is renamed, with the policy's names.
    #[tokio::test]
    async fn only_assets_named_otherwise_are_renamed() {
        let server = MockServer::start().await;
        for (id, name) in [(1, "Image"), (2, "sword_icon")] {
            Mock::given(method("GET"))
                .and(path(format!("/assets/v1/assets/{id}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "assetId": id.to_string(), "displayName": name, "description": "Image"
                })))
                .mount(&server)
                .await;
        }
        Mock::given(method("PATCH"))
            .and(path("/assets/v1/assets/2"))
            .and(query_param("updateMask", "displayName,description"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "operationId": "op", "done": true, "response": { "assetId": "2" }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let mut lock = Lock::new();
        lock.section_mut("owner").insert("h1".into(), entry(1));
        lock.section_mut("owner").insert("h2".into(), entry(2));
        let engine = engine(&server);
        let renames = pending(engine.client(), &lock, "owner", &naming())
            .await
            .unwrap();
        assert_eq!(renames.already, 1);
        assert_eq!(renames.todo.len(), 1);
        assert_eq!(renames.todo[0].id, 2);
        assert_eq!(renames.todo[0].current.as_deref(), Some("sword_icon"));

        engine.rename(2, &renames.todo[0].names).await.unwrap();
        let patch = server
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .find(|r| r.method.as_str() == "PATCH")
            .unwrap();
        let body = String::from_utf8_lossy(&patch.body);
        assert!(
            body.contains("Image") && !body.contains("sword_icon"),
            "{body}"
        );
    }

    /// One unreadable id is listed, and the ids after it are still read.
    #[tokio::test]
    async fn one_unreadable_id_does_not_stop_the_scan() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/assets/v1/assets/1"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/assets/v1/assets/2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "assetId": "2", "displayName": "sword_icon", "description": "Image"
            })))
            .mount(&server)
            .await;
        let mut lock = Lock::new();
        lock.section_mut("owner").insert("h1".into(), entry(1));
        lock.section_mut("owner").insert("h2".into(), entry(2));
        let engine = engine(&server);
        let renames = pending(engine.client(), &lock, "owner", &naming())
            .await
            .unwrap();
        assert_eq!(
            renames.unreadable.keys().copied().collect::<Vec<_>>(),
            vec![1]
        );
        assert_eq!(renames.todo.len(), 1);
        assert_eq!(renames.todo[0].id, 2);
    }
}
