//! How uploads are grouped, and what a batch waits for before the next one.
//!
//! Every batch's moderation is awaited before the next batch starts, and the
//! run stops at the first rejection. Up to a batch's size of assets are in
//! flight when one is rejected, so the batch size is the real cap on how many
//! strikes one bad batch can cost: an unknown source goes one at a time
//! (`batch_size = 1` on its input), a vetted pack ten at a time.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::plan::PlanItem;

/// What a batch waits for before the next one starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WaitFor {
    /// Every new id read with GetAsset until `Approved`.
    Approved,
    /// The upload operation done; `Reviewing` is accepted and recorded.
    Operation,
}

impl std::fmt::Display for WaitFor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            WaitFor::Approved => "approved",
            WaitFor::Operation => "operation",
        })
    }
}

/// The batching settings a run uses, as the plan prints them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchPolicy {
    pub size: usize,
    /// Per-input sizes that replace `size` for that input's files.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub per_input: BTreeMap<String, usize>,
    pub wait: WaitFor,
    pub timeout_secs: u64,
}

impl BatchPolicy {
    pub fn timeout(&self) -> Duration {
        Duration::from_secs(self.timeout_secs)
    }

    pub fn size_for(&self, input: &str) -> usize {
        self.per_input
            .get(input)
            .copied()
            .unwrap_or(self.size)
            .max(1)
    }
}

/// Splits the uploads of a plan into batches.
pub trait Batching: Send + Sync {
    /// `uploads` are indices into `items`, in plan order. Every index must
    /// land in exactly one batch. `policy` is the one the plan records and
    /// the sync follows, so the sizes split and the sizes shown cannot
    /// disagree.
    fn split(&self, policy: &BatchPolicy, items: &[PlanItem], uploads: &[usize])
        -> Vec<Vec<usize>>;
}

/// Fixed-size batches that never mix inputs, each input at its own size.
#[derive(Debug, Clone, Copy, Default)]
pub struct FixedBatches;

impl Batching for FixedBatches {
    fn split(
        &self,
        policy: &BatchPolicy,
        items: &[PlanItem],
        uploads: &[usize],
    ) -> Vec<Vec<usize>> {
        let mut batches: Vec<Vec<usize>> = Vec::new();
        let mut current_input: Option<&str> = None;
        for &index in uploads {
            let input = items[index].input.as_str();
            let size = policy.size_for(input);
            let start_new = match (current_input, batches.last()) {
                (Some(previous), Some(last)) => previous != input || last.len() >= size,
                _ => true,
            };
            if start_new {
                batches.push(Vec::new());
            }
            if let Some(last) = batches.last_mut() {
                last.push(index);
            }
            current_input = Some(input);
        }
        batches
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Recipe;
    use crate::plan::{Action, UploadReason};

    fn item(input: &str) -> PlanItem {
        PlanItem {
            input: input.into(),
            paths: vec![],
            hash: String::new(),
            kind: "image".into(),
            recipe: Recipe::default(),
            privacy: None,
            source: "s".into(),
            bytes: 0,
            names: None,
            action: Action::Upload {
                reason: UploadReason::New,
            },
        }
    }

    #[test]
    fn batches_follow_each_inputs_size_and_never_mix_inputs() {
        let items = vec![item("a"), item("a"), item("a"), item("b"), item("b")];
        let policy = BatchPolicy {
            size: 2,
            per_input: BTreeMap::from([("b".to_string(), 1)]),
            wait: WaitFor::Approved,
            timeout_secs: 600,
        };
        let batches = FixedBatches.split(&policy, &items, &[0, 1, 2, 3, 4]);
        assert_eq!(batches, vec![vec![0, 1], vec![2], vec![3], vec![4]]);
    }
}
