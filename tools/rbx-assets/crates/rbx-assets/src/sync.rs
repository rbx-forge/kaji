//! Executing a plan against Roblox: settle what is pending, then send the
//! batches, each batch's moderation awaited before the next, the lock written
//! after every finished create.
//!
//! Stops, in the order they can happen:
//!
//! - **Before anything is sent**: a blocked item, a file whose bytes changed
//!   since the plan was made, a pending entry that turns out `Rejected`, or a
//!   pending entry still in review at the end of the wait.
//! - **After a batch**: a create refused or unconfirmed, a `Rejected` state,
//!   or the wait running out. The creates already in flight finish and are
//!   recorded; no new create starts.

use std::path::Path;

use anyhow::{bail, Context, Result};
use futures_util::stream::{FuturesUnordered, StreamExt};
use rbx_core::api::assets::ModerationState;
use serde::Serialize;

use crate::batching::WaitFor;
use crate::engine::{CreateError, Engine, Upload, WaitOutcome};
use crate::kind::Kinds;
use crate::lock::{Entry, GuardLeft, Lock, LockStore};
use crate::naming::Naming;
use crate::plan::{Action, Plan, PlanItem, Target};

/// What a sync reports as it goes, for a caller to print.
#[derive(Debug)]
pub enum Event<'a> {
    /// Entries already uploaded and not yet `Approved` are read first.
    Settling {
        count: usize,
    },
    BatchStarted {
        number: usize,
        of: usize,
        size: usize,
    },
    Created {
        item: &'a PlanItem,
        id: u64,
        state: Option<&'a ModerationState>,
    },
    CreateFailed {
        item: &'a PlanItem,
        error: String,
    },
    /// Uploaded by another run since the plan was made: not sent again.
    Skipped {
        item: &'a PlanItem,
        id: u64,
    },
    Waiting {
        ids: usize,
    },
    StateRead {
        id: u64,
        state: &'a ModerationState,
    },
}

/// Hears a sync's progress.
pub trait Observer {
    fn on(&mut self, event: Event<'_>);
}

impl<F: FnMut(Event<'_>)> Observer for F {
    fn on(&mut self, event: Event<'_>) {
        self(event)
    }
}

/// How a sync ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// Every batch sent and settled as the policy asks.
    Done,
    /// Moderation rejected an asset. The API gives no reason.
    Rejected {
        id: u64,
        hash: String,
        paths: Vec<String>,
    },
    /// The wait ran out with ids still in review; they stay `Reviewing` in
    /// the lock and the next sync reads them first.
    TimedOut { pending: Vec<u64> },
    /// A create failed; `unconfirmed` when an asset may exist all the same.
    CreateFailed {
        paths: Vec<String>,
        error: String,
        unconfirmed: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub uploaded: Vec<UploadedAsset>,
    pub batches_sent: usize,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UploadedAsset {
    pub hash: String,
    pub id: u64,
    pub paths: Vec<String>,
}

/// What a sync needs besides the plan.
pub struct Sync<'a> {
    pub root: &'a Path,
    pub kinds: &'a Kinds,
    pub naming: &'a dyn Naming,
    pub engine: &'a Engine,
    pub store: &'a dyn LockStore,
    /// `YYYY-MM-DD`, stamped on new entries and state changes.
    pub today: String,
}

impl std::fmt::Debug for Sync<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sync")
            .field("root", &self.root)
            .field("lock", &self.store.describe())
            .finish_non_exhaustive()
    }
}

/// Refuse a plan that cannot be sent as it is: a blocked item, a local plan,
/// a file whose content is no longer the one planned, or an upload the lock
/// already holds. The last one is a plan older than the lock (saved, then
/// replayed after another run): sending it would upload the same content
/// twice, and an asset cannot be deleted.
pub fn verify(plan: &Plan, root: &Path, lock: &Lock) -> Result<()> {
    if plan.target != Target::Cloud {
        bail!("this plan is for the local target, which uploads nothing");
    }
    let blocked = plan.blocked();
    if !blocked.is_empty() {
        let lines: Vec<String> = blocked
            .iter()
            .map(|i| match &i.action {
                Action::Blocked { why } => format!("  {}: {why}", i.path()),
                Action::Rejected { id } => {
                    format!("  {}: asset {id} was rejected by moderation", i.path())
                }
                _ => String::new(),
            })
            .collect();
        bail!(
            "{} file(s) cannot be sent, so nothing is:\n{}",
            blocked.len(),
            lines.join("\n")
        );
    }
    let label = plan.creator.label.as_str();
    let mut held = Vec::new();
    for &index in plan.batches.iter().flatten() {
        let item = plan
            .items
            .get(index)
            .context("the plan names an item it does not hold")?;
        if let Some(entry) = already_held(lock, label, item) {
            held.push(format!("  {}: asset {}", item.path(), entry.id));
        }
    }
    if !held.is_empty() {
        bail!(
            "{} upload(s) of this plan are already in the lock, so the plan is older than the \
             lock and sending it would upload them twice. Nothing was sent; build the plan \
             again.\n{}",
            held.len(),
            held.join("\n")
        );
    }
    for &index in plan.batches.iter().flatten() {
        let item = &plan.items[index];
        let bytes = std::fs::read(root.join(item.path()))
            .with_context(|| format!("reading {}", item.path()))?;
        if rbx_core::image::hash_bytes(&bytes) != item.hash {
            bail!(
                "{} changed since the plan was made; build the plan again",
                item.path()
            );
        }
    }
    Ok(())
}

/// The lock entry that already gives `item` an id with its recipe.
fn already_held<'l>(lock: &'l Lock, label: &str, item: &PlanItem) -> Option<&'l Entry> {
    lock.get(label, &item.hash)
        .filter(|e| e.recipe() == item.recipe)
}

impl Sync<'_> {
    /// Send `plan`. The lock is loaded from the store and written back after
    /// every change.
    pub async fn run(&self, plan: &Plan, observer: &mut dyn Observer) -> Result<Report> {
        let label = plan.creator.label.as_str();
        Lock::check_label(label)?;
        let mut lock = self.store.load()?;
        verify(plan, self.root, &lock)?;
        let mut report = Report {
            uploaded: Vec::new(),
            batches_sent: 0,
            outcome: Outcome::Done,
        };

        // Settle what is pending first.
        let pending: Vec<&PlanItem> = plan.pending();
        if !pending.is_empty() {
            observer.on(Event::Settling {
                count: pending.len(),
            });
            let ids: Vec<u64> = pending
                .iter()
                .filter_map(|i| match i.action {
                    Action::Unchanged { id, .. } => Some(id),
                    _ => None,
                })
                .collect();
            if let Some(outcome) = self.settle(plan, &ids, &mut lock, label, observer).await? {
                report.outcome = outcome;
                return Ok(report);
            }
        }

        let total = plan.batches.len();
        for (n, batch) in plan.batches.iter().enumerate() {
            // Another run on this repository may have uploaded some of these
            // since: the lock on disk says so, and they are not sent again.
            // What they uploaded is awaited like this batch's own uploads, so
            // a run that ends Done leaves nothing of its plan pending.
            lock = self.store.load()?;
            let mut created_ids = Vec::new();
            let batch: Vec<usize> = batch
                .iter()
                .copied()
                .filter(|&index| {
                    let item = &plan.items[index];
                    match already_held(&lock, label, item) {
                        Some(entry) => {
                            observer.on(Event::Skipped { item, id: entry.id });
                            if !entry.is_approved() {
                                created_ids.push(entry.id);
                            }
                            false
                        }
                        None => true,
                    }
                })
                .collect();
            observer.on(Event::BatchStarted {
                number: n + 1,
                of: total,
                size: batch.len(),
            });
            let mut failure: Option<Outcome> = None;
            let mut sends = FuturesUnordered::new();
            for &index in &batch {
                let item = &plan.items[index];
                let upload = self.upload_for(item)?;
                sends.push(async move { (item, self.engine.create(upload).await) });
            }
            while let Some((item, result)) = sends.next().await {
                match result {
                    Ok(created) => {
                        lock = self
                            .store
                            .update(&mut |lock: &mut Lock| {
                                let entries = lock.section_mut(label);
                                let mut also = Vec::new();
                                if let Some(old) = entries.get(&item.hash) {
                                    also.push(old.id);
                                    also.extend(old.also.iter().copied());
                                }
                                let mut entry = Entry {
                                    id: created.id,
                                    kind: item.kind.clone(),
                                    bleed: item.recipe.bleed,
                                    moderation: None,
                                    since: None,
                                    uploaded: Some(self.today.clone()),
                                    path: Some(item.path().to_string()),
                                    source: Some(item.source.clone()),
                                    also,
                                };
                                if let Some(state) = &created.moderation {
                                    entry.observe(state.clone(), &self.today);
                                }
                                entries.insert(item.hash.clone(), entry);
                                Ok(())
                            })
                            .map_err(|e| {
                                let what = if e.downcast_ref::<GuardLeft>().is_some() {
                                    "and recorded in the lock, then the run stopped"
                                } else {
                                    "but the lock could not be written"
                                };
                                e.context(format!(
                                    "asset {} was created for {} {what}",
                                    created.id,
                                    item.path()
                                ))
                            })?;
                        observer.on(Event::Created {
                            item,
                            id: created.id,
                            state: created.moderation.as_ref(),
                        });
                        report.uploaded.push(UploadedAsset {
                            hash: item.hash.clone(),
                            id: created.id,
                            paths: item.paths.clone(),
                        });
                        if created.moderation == Some(ModerationState::Rejected) {
                            failure.get_or_insert(rejected(item, created.id));
                        } else {
                            created_ids.push(created.id);
                        }
                    }
                    Err(error) => {
                        let unconfirmed = matches!(error, CreateError::Unconfirmed(_));
                        let text = error.to_string();
                        observer.on(Event::CreateFailed {
                            item,
                            error: text.clone(),
                        });
                        failure.get_or_insert(Outcome::CreateFailed {
                            paths: item.paths.clone(),
                            error: text,
                            unconfirmed,
                        });
                    }
                }
            }
            drop(sends);
            report.batches_sent += 1;
            if let Some(outcome) = failure {
                report.outcome = outcome;
                return Ok(report);
            }
            if plan.policy.batching.wait == WaitFor::Approved {
                let waiting: Vec<u64> = created_ids
                    .into_iter()
                    .filter(|id| {
                        lock.find_id(*id)
                            .map(|(_, _, e)| !e.is_approved())
                            .unwrap_or(true)
                    })
                    .collect();
                if let Some(outcome) = self
                    .wait(plan, &waiting, &mut lock, label, observer)
                    .await?
                {
                    report.outcome = outcome;
                    return Ok(report);
                }
            }
        }
        Ok(report)
    }

    fn upload_for(&self, item: &PlanItem) -> Result<Upload> {
        let kind = self.kinds.get(&item.kind)?;
        let bytes = std::fs::read(self.root.join(item.path()))
            .with_context(|| format!("reading {}", item.path()))?;
        // Read again for this batch, maybe minutes after the plan: the bytes
        // sent must be the content the lock records them under.
        if rbx_core::image::hash_bytes(&bytes) != item.hash {
            bail!(
                "{} changed during the run; nothing more was sent. The ids so far are in the \
                 lock",
                item.path()
            );
        }
        let extension = Path::new(item.path())
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let prepared = kind
            .prepare(&extension, &bytes, &item.recipe)
            .with_context(|| format!("preparing {}", item.path()))?;
        // The names the plan printed, so the dry run is what is sent.
        let names = match &item.names {
            Some(names) => names.clone(),
            None => self.naming.names(&item.kind, &item.hash)?,
        };
        Ok(Upload {
            asset_type: kind.spec().asset_type.to_string(),
            names,
            privacy: item.privacy,
            prepared,
        })
    }

    /// Entries already uploaded and not `Approved`: under `wait = approved`,
    /// the same wait as a batch; under `wait = operation`, one read each, so a
    /// `Rejected` still refuses the run.
    async fn settle(
        &self,
        plan: &Plan,
        ids: &[u64],
        lock: &mut Lock,
        label: &str,
        observer: &mut dyn Observer,
    ) -> Result<Option<Outcome>> {
        if plan.policy.batching.wait == WaitFor::Approved {
            return self.wait(plan, ids, lock, label, observer).await;
        }
        for (id, read) in self.engine.read_states(ids).await {
            let record = read?;
            if let Some(state) = record.moderation {
                self.record(lock, label, id, &state)?;
                observer.on(Event::StateRead { id, state: &state });
                if state == ModerationState::Rejected {
                    return Ok(Some(self.rejected_id(plan, lock, label, id)));
                }
            }
        }
        Ok(None)
    }

    async fn wait(
        &self,
        plan: &Plan,
        ids: &[u64],
        lock: &mut Lock,
        label: &str,
        observer: &mut dyn Observer,
    ) -> Result<Option<Outcome>> {
        if ids.is_empty() {
            return Ok(None);
        }
        observer.on(Event::Waiting { ids: ids.len() });
        let outcome = self
            .engine
            .wait_approved(ids, plan.policy.batching.timeout(), |id, state| {
                self.record(lock, label, id, state)?;
                observer.on(Event::StateRead { id, state });
                Ok(())
            })
            .await?;
        Ok(match outcome {
            WaitOutcome::AllApproved => None,
            WaitOutcome::Rejected { id } => Some(self.rejected_id(plan, lock, label, id)),
            WaitOutcome::TimedOut { pending } => Some(Outcome::TimedOut { pending }),
        })
    }

    /// Write a state read into the lock, saving only when it changed.
    fn record(&self, lock: &mut Lock, label: &str, id: u64, state: &ModerationState) -> Result<()> {
        let known = lock
            .section(label)
            .and_then(|s| s.values().find(|e| e.id == id))
            .map(|e| e.moderation.as_ref() == Some(state));
        if known != Some(false) {
            return Ok(());
        }
        *lock = self.store.update(&mut |lock: &mut Lock| {
            if let Some(entry) = lock.section_mut(label).values_mut().find(|e| e.id == id) {
                entry.observe(state.clone(), &self.today);
            }
            Ok(())
        })?;
        Ok(())
    }

    fn rejected_id(&self, plan: &Plan, lock: &Lock, label: &str, id: u64) -> Outcome {
        let hash = lock
            .section(label)
            .and_then(|s| s.iter().find(|(_, e)| e.id == id))
            .map(|(h, _)| h.clone())
            .unwrap_or_default();
        let paths = plan
            .items
            .iter()
            .find(|i| i.hash == hash)
            .map(|i| i.paths.clone())
            .unwrap_or_default();
        Outcome::Rejected { id, hash, paths }
    }
}

fn rejected(item: &PlanItem, id: u64) -> Outcome {
    Outcome::Rejected {
        id,
        hash: item.hash.clone(),
        paths: item.paths.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::batching::{FixedBatches, WaitFor};
    use crate::engine::tests::engine;
    use crate::lock::MemoryLock;
    use crate::naming::ConstantNaming;
    use crate::plan::tests::{model_project, naming, options, png, project};
    use crate::plan::{build, Plan};
    use wiremock::matchers::{method, path, path_regex};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    /// Answers every create with a new id, done at once, in `state`.
    struct Creates {
        next: std::sync::atomic::AtomicU64,
        state: &'static str,
    }

    impl Respond for Creates {
        fn respond(&self, _: &Request) -> ResponseTemplate {
            let id = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "operationId": format!("op{id}"), "done": true,
                "response": { "assetId": id.to_string(),
                              "moderationResult": { "moderationState": self.state } }
            }))
        }
    }

    fn files(dir: &Path, count: usize) {
        std::fs::create_dir_all(dir.join("art")).unwrap();
        for n in 0..count {
            let mut bytes = png();
            bytes.extend_from_slice(format!("content {n}").as_bytes());
            std::fs::write(dir.join(format!("art/{n}.png")), bytes).unwrap();
        }
    }

    fn plan_for(dir: &Path, lock: &Lock, size: usize) -> Plan {
        let opts = options(size);
        build(
            &project(dir, "art/**/*.png"),
            lock,
            &Kinds::builtin(),
            &naming(),
            &FixedBatches,
            &opts,
        )
        .unwrap()
    }

    async fn run(server: &MockServer, dir: &Path, plan: &Plan, store: &dyn LockStore) -> Report {
        try_run(server, dir, plan, store).await.unwrap()
    }

    async fn try_run(
        server: &MockServer,
        dir: &Path,
        plan: &Plan,
        store: &dyn LockStore,
    ) -> Result<Report> {
        let kinds = Kinds::builtin();
        let names = naming();
        let engine = engine(server);
        let sync = Sync {
            root: dir,
            kinds: &kinds,
            naming: &names,
            engine: &engine,
            store,
            today: "2026-12-09".into(),
        };
        sync.run(plan, &mut |_: Event<'_>| {}).await
    }

    /// A store another run writes to: from its `at`-th load on, `entry` is
    /// in it under `hash`.
    struct OtherRun {
        inner: MemoryLock,
        loads: std::sync::atomic::AtomicUsize,
        at: usize,
        hash: String,
        entry: Entry,
    }

    impl LockStore for OtherRun {
        fn load(&self) -> Result<Lock> {
            let n = self.loads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            if n == self.at {
                let mut lock = self.inner.load()?;
                lock.section_mut("owner")
                    .insert(self.hash.clone(), self.entry.clone());
                self.inner.save(&lock)?;
            }
            self.inner.load()
        }

        fn save(&self, lock: &Lock) -> Result<()> {
            self.inner.save(lock)
        }

        fn describe(&self) -> String {
            "a lock another run writes to".into()
        }
    }

    /// A content another run uploaded meanwhile, still `Reviewing`, is
    /// awaited like the run's own: the run does not end `Done` with it
    /// pending.
    #[tokio::test]
    async fn a_content_skipped_while_reviewing_is_awaited() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 1);
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/assets/v1/assets/900"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "assetId": "900", "moderationResult": { "moderationState": "Approved" }
            })))
            .expect(1)
            .mount(&server)
            .await;
        let plan = plan_for(dir.path(), &Lock::new(), 1);
        let item = &plan.items[0];
        let store = OtherRun {
            inner: MemoryLock::default(),
            loads: 0.into(),
            at: 2,
            hash: item.hash.clone(),
            entry: Entry {
                id: 900,
                kind: "image".into(),
                bleed: item.recipe.bleed,
                moderation: Some(ModerationState::Reviewing),
                since: None,
                uploaded: None,
                path: None,
                source: None,
                also: vec![],
            },
        };
        let report = run(&server, dir.path(), &plan, &store).await;
        assert_eq!(report.outcome, Outcome::Done);
        assert!(report.uploaded.is_empty());
        let lock = store.inner.load().unwrap();
        assert!(lock.get("owner", &item.hash).unwrap().is_approved());
    }

    /// Saves, then cannot remove its guard.
    #[derive(Default)]
    struct GuardStuck {
        inner: MemoryLock,
    }

    impl LockStore for GuardStuck {
        fn load(&self) -> Result<Lock> {
            self.inner.load()
        }

        fn save(&self, lock: &Lock) -> Result<()> {
            self.inner.save(lock)
        }

        fn update(&self, change: &mut dyn FnMut(&mut Lock) -> Result<()>) -> Result<Lock> {
            let mut lock = self.load()?;
            change(&mut lock)?;
            self.save(&lock)?;
            Err(GuardLeft {
                guard: "rbxassets.lock.toml.guard".into(),
                error: std::io::Error::other("denied"),
            }
            .into())
        }

        fn describe(&self) -> String {
            "a lock whose guard sticks".into()
        }
    }

    /// The id of an asset created just before the guard failed is in the
    /// lock, and the error says so instead of claiming it was not written.
    #[tokio::test]
    async fn an_id_created_before_a_stuck_guard_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 1);
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(Creates {
                next: 100.into(),
                state: "Approved",
            })
            .mount(&server)
            .await;
        let plan = plan_for(dir.path(), &Lock::new(), 1);
        let store = GuardStuck::default();
        let error = try_run(&server, dir.path(), &plan, &store)
            .await
            .unwrap_err();
        let text = format!("{error:#}");
        assert!(text.contains("recorded in the lock"), "{text}");
        assert!(text.contains("could not be removed"), "{text}");
        let lock = store.inner.load().unwrap();
        assert_eq!(lock.get("owner", &plan.items[0].hash).unwrap().id, 100);
    }

    #[tokio::test]
    async fn every_upload_is_recorded_with_the_neutral_name() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 3);
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/assets/v1/assets"))
            .respond_with(Creates {
                next: 100.into(),
                state: "Approved",
            })
            .mount(&server)
            .await;

        let plan = plan_for(dir.path(), &Lock::new(), 2);
        let store = MemoryLock::default();
        let report = run(&server, dir.path(), &plan, &store).await;

        assert_eq!(report.outcome, Outcome::Done);
        assert_eq!(report.uploaded.len(), 3);
        assert_eq!(report.batches_sent, 2);
        let lock = store.load().unwrap();
        let entries = lock.section("owner").unwrap();
        assert_eq!(entries.len(), 3);
        assert!(entries
            .values()
            .all(|e| e.is_approved() && e.source.as_deref() == Some("pack")));
        assert_eq!(store.saves.load(std::sync::atomic::Ordering::SeqCst), 3);

        for request in server.received_requests().await.unwrap() {
            let body = String::from_utf8_lossy(&request.body);
            assert!(body.contains(r#""displayName":"Image""#), "{body}");
            assert!(!body.contains("art/"), "a path reached Roblox: {body}");
        }
    }

    /// The batch that met the rejection finishes; the next one never starts.
    #[tokio::test]
    async fn a_rejection_stops_before_the_next_batch() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 3);
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(Creates {
                next: 100.into(),
                state: "Reviewing",
            })
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path_regex("^/assets/v1/assets/\\d+$"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "moderationResult": { "moderationState": "Rejected" }
            })))
            .mount(&server)
            .await;

        let plan = plan_for(dir.path(), &Lock::new(), 1);
        let store = MemoryLock::default();
        let report = run(&server, dir.path(), &plan, &store).await;

        assert!(
            matches!(report.outcome, Outcome::Rejected { id: 100, .. }),
            "{report:?}"
        );
        let posts = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.method.as_str() == "POST")
            .count();
        assert_eq!(posts, 1);
        let lock = store.load().unwrap();
        let entry = lock.section("owner").unwrap().values().next().unwrap();
        assert_eq!(entry.moderation, Some(ModerationState::Rejected));
    }

    #[tokio::test]
    async fn an_unconfirmed_create_stops_the_run_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 2);
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let plan = plan_for(dir.path(), &Lock::new(), 1);
        let report = run(&server, dir.path(), &plan, &MemoryLock::default()).await;
        assert!(
            matches!(
                report.outcome,
                Outcome::CreateFailed {
                    unconfirmed: true,
                    ..
                }
            ),
            "{report:?}"
        );
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    /// A pending entry is read before anything new goes, and a rejection
    /// there sends nothing.
    #[tokio::test]
    async fn pending_entries_are_settled_first() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 2);
        let first = std::fs::read(dir.path().join("art/0.png")).unwrap();
        let mut lock = Lock::new();
        lock.section_mut("owner").insert(
            rbx_core::image::hash_bytes(&first),
            Entry {
                id: 7,
                kind: "image".into(),
                bleed: Some(false),
                moderation: Some(ModerationState::Reviewing),
                since: None,
                uploaded: None,
                path: None,
                source: None,
                also: vec![],
            },
        );
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/assets/v1/assets/7"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "moderationResult": { "moderationState": "Rejected" }
            })))
            .mount(&server)
            .await;

        let plan = plan_for(dir.path(), &lock, 10);
        let store = MemoryLock::default();
        store.save(&lock).unwrap();
        let report = run(&server, dir.path(), &plan, &store).await;
        assert!(
            matches!(report.outcome, Outcome::Rejected { id: 7, .. }),
            "{report:?}"
        );
        assert!(report.uploaded.is_empty());
    }

    #[tokio::test]
    async fn a_file_changed_since_the_plan_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 1);
        let plan = plan_for(dir.path(), &Lock::new(), 1);
        std::fs::write(dir.path().join("art/0.png"), b"other").unwrap();
        let error = verify(&plan, dir.path(), &Lock::new())
            .unwrap_err()
            .to_string();
        assert!(error.contains("changed since the plan"), "{error}");
    }

    fn sync<'a>(
        dir: &'a Path,
        parts: &'a (Kinds, ConstantNaming, Engine),
        store: &'a MemoryLock,
    ) -> Sync<'a> {
        Sync {
            root: dir,
            kinds: &parts.0,
            naming: &parts.1,
            engine: &parts.2,
            store,
            today: "2026-12-09".into(),
        }
    }

    /// `wait = "operation"` takes `Reviewing` as enough: no state is read,
    /// every batch goes, and the entries stay `Reviewing`.
    #[tokio::test]
    async fn the_operation_wait_does_not_read_states() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 3);
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(Creates {
                next: 100.into(),
                state: "Reviewing",
            })
            .mount(&server)
            .await;
        let mut opts = options(1);
        opts.policy.wait = WaitFor::Operation;
        let plan = build(
            &project(dir.path(), "art/**/*.png"),
            &Lock::new(),
            &Kinds::builtin(),
            &naming(),
            &FixedBatches,
            &opts,
        )
        .unwrap();
        let store = MemoryLock::default();
        let report = run(&server, dir.path(), &plan, &store).await;
        assert_eq!(report.outcome, Outcome::Done);
        assert_eq!(report.batches_sent, 3);
        let requests = server.received_requests().await.unwrap();
        assert!(requests.iter().all(|r| r.method.as_str() == "POST"));
        let lock = store.load().unwrap();
        assert!(lock
            .section("owner")
            .unwrap()
            .values()
            .all(|e| e.moderation == Some(ModerationState::Reviewing)));
    }

    /// Answers the second create of a run with a refusal, the others with an
    /// approved asset.
    struct SecondRefused {
        calls: std::sync::atomic::AtomicU64,
    }

    impl Respond for SecondRefused {
        fn respond(&self, _: &Request) -> ResponseTemplate {
            let n = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if n == 1 {
                return ResponseTemplate::new(400).set_body_json(serde_json::json!({
                    "code": "INVALID_ARGUMENT", "message": "refused"
                }));
            }
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "operationId": format!("op{n}"), "done": true,
                "response": { "assetId": (100 + n).to_string(),
                              "moderationResult": { "moderationState": "Approved" } }
            }))
        }
    }

    /// One refused create in a batch: the others of that batch are recorded,
    /// and the next batch is not sent.
    #[tokio::test]
    async fn a_batch_where_one_upload_fails_keeps_the_others_and_stops() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 4);
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(SecondRefused { calls: 0.into() })
            .mount(&server)
            .await;
        let plan = plan_for(dir.path(), &Lock::new(), 3);
        assert_eq!(plan.batches.len(), 2);
        let store = MemoryLock::default();
        let report = run(&server, dir.path(), &plan, &store).await;
        assert!(
            matches!(
                report.outcome,
                Outcome::CreateFailed {
                    unconfirmed: false,
                    ..
                }
            ),
            "{report:?}"
        );
        assert_eq!(report.uploaded.len(), 2);
        assert_eq!(report.batches_sent, 1);
        assert_eq!(server.received_requests().await.unwrap().len(), 3);
        assert_eq!(store.load().unwrap().section("owner").unwrap().len(), 2);
    }

    /// A plan saved before a run, replayed after it, sends nothing again.
    #[tokio::test]
    async fn a_plan_older_than_the_lock_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 2);
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(Creates {
                next: 100.into(),
                state: "Approved",
            })
            .mount(&server)
            .await;
        let plan = plan_for(dir.path(), &Lock::new(), 10);
        let store = MemoryLock::default();
        let report = run(&server, dir.path(), &plan, &store).await;
        assert_eq!(report.outcome, Outcome::Done);

        let parts = (Kinds::builtin(), naming(), engine(&server));
        let error = sync(dir.path(), &parts, &store)
            .run(&plan, &mut |_: Event<'_>| {})
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("already in the lock"), "{error}");
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
    }

    /// A file rewritten between batches is not sent under its old hash.
    #[tokio::test]
    async fn a_file_changed_during_the_run_is_not_sent() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 2);
        let server = MockServer::start().await;
        let root = dir.path().to_path_buf();
        Mock::given(method("POST"))
            .respond_with(move |_: &Request| {
                // The first create lands, then the other file changes.
                let mut other = png();
                other.extend_from_slice(b"edited meanwhile");
                std::fs::write(root.join("art/1.png"), other).unwrap();
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "operationId": "op", "done": true,
                    "response": { "assetId": "100",
                                  "moderationResult": { "moderationState": "Approved" } }
                }))
            })
            .mount(&server)
            .await;
        let plan = plan_for(dir.path(), &Lock::new(), 1);
        let store = MemoryLock::default();
        let parts = (Kinds::builtin(), naming(), engine(&server));
        let error = sync(dir.path(), &parts, &store)
            .run(&plan, &mut |_: Event<'_>| {})
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("changed during the run"), "{error}");
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
        assert_eq!(store.load().unwrap().section("owner").unwrap().len(), 1);
    }

    /// A model goes as asphalt and the API send it: `assetType` `Model`, the
    /// file part `model/x-rbxm` under a neutral name, the model names, and a
    /// lock entry of kind `model` with no recipe.
    #[tokio::test]
    async fn a_model_is_sent_as_a_model_and_recorded() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        let bytes = crate::kind::model_files::rbxm("Model");
        std::fs::write(dir.path().join("models/crate.rbxm"), &bytes).unwrap();
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/assets/v1/assets"))
            .respond_with(Creates {
                next: 500.into(),
                state: "Approved",
            })
            .expect(1)
            .mount(&server)
            .await;

        let plan = build(
            &model_project(dir.path()),
            &Lock::new(),
            &Kinds::builtin(),
            &naming(),
            &FixedBatches,
            &options(10),
        )
        .unwrap();
        let store = MemoryLock::default();
        let report = run(&server, dir.path(), &plan, &store).await;
        assert_eq!(report.outcome, Outcome::Done);

        let sent = &server.received_requests().await.unwrap()[0];
        let body = String::from_utf8_lossy(&sent.body);
        assert!(body.contains(r#""assetType":"Model""#), "{body}");
        assert!(body.contains(r#""displayName":"Model""#), "{body}");
        assert!(
            body.contains(r#"name="fileContent"; filename="asset.rbxm""#),
            "{body}"
        );
        assert!(body.contains("Content-Type: model/x-rbxm"), "{body}");
        assert!(
            !body.contains("crate"),
            "a file name reached Roblox: {body}"
        );
        // The file goes as it is: no preparation step for models.
        assert!(sent
            .body
            .windows(bytes.len())
            .any(|w| w == bytes.as_slice()));

        let lock = store.load().unwrap();
        let entry = lock.get("owner", &plan.items[0].hash).unwrap();
        assert_eq!((entry.id, entry.kind.as_str()), (500, "model"));
        assert_eq!(entry.bleed, None);
        assert!(entry.is_approved());
        let text = lock.render("");
        assert!(
            text.contains(r#"kind = "model""#) && !text.contains("bleed"),
            "{text}"
        );
    }

    /// A model holding a ModuleScript goes like any model, its source in the
    /// file part, untouched.
    #[tokio::test]
    async fn a_model_holding_a_module_script_is_sent_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        let bytes = crate::kind::model_files::rbxmx_with_module();
        std::fs::write(dir.path().join("models/kit.rbxmx"), &bytes).unwrap();
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/assets/v1/assets"))
            .respond_with(Creates {
                next: 600.into(),
                state: "Approved",
            })
            .expect(1)
            .mount(&server)
            .await;
        let plan = build(
            &model_project(dir.path()),
            &Lock::new(),
            &Kinds::builtin(),
            &naming(),
            &FixedBatches,
            &options(10),
        )
        .unwrap();
        assert_eq!(plan.uploads(), 1);
        let store = MemoryLock::default();
        let report = run(&server, dir.path(), &plan, &store).await;
        assert_eq!(report.outcome, Outcome::Done);

        let sent = &server.received_requests().await.unwrap()[0];
        let body = String::from_utf8_lossy(&sent.body);
        assert!(body.contains(r#""assetType":"Model""#), "{body}");
        assert!(
            body.contains(r#"name="fileContent"; filename="asset.rbxmx""#),
            "{body}"
        );
        assert!(body.contains("Content-Type: model/x-rbxm"), "{body}");
        assert!(body.contains("return { speed = 16 }"), "{body}");
    }
}
