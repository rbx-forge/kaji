//! The plan: one value that the dry run prints, `--json` serializes,
//! `--plan-out` saves, and `sync` executes.
//!
//! There is no second description of what a sync does. The dry run prints
//! this value and stops; a sync builds the same value (or reads a saved one)
//! and sends exactly its uploads, in its batches. It is an upper bound: a
//! rejection stops the run partway, so a sync sends **at most** what the plan
//! shows.
//!
//! Every file the plan will send is prepared while planning, so the sizes it
//! shows are the bytes that go on the wire.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rbx_core::api::assets::{AssetPrivacy, Creator, ModerationState};
use serde::{Deserialize, Serialize};

use crate::batching::{BatchPolicy, Batching};
use crate::files::{Pattern, SourceFile};
use crate::kind::{Kinds, Recipe};
use crate::lock::Lock;
use crate::naming::{Names, Naming};

/// The plan format. Bumped when a field changes meaning, so `--plan` refuses
/// a file from another build rather than misreading it.
pub const PLAN_FORMAT: u32 = 1;

/// One input of a project, as the caller resolved it. Built in code by any
/// caller: the CLI builds these from `rbxassets.toml`, another tool from its
/// own settings.
#[derive(Debug, Clone)]
pub struct InputSpec {
    pub name: String,
    pub kind: String,
    pub pattern: Pattern,
    pub recipe: Recipe,
    pub privacy: Option<AssetPrivacy>,
    /// The source id every file of this input comes from, unless a rule says
    /// otherwise.
    pub source: String,
    /// Ids that exist already, uploaded by other means, keyed as the module
    /// shows them. They feed codegen only: never the lock, never an upload,
    /// never a rename or a moderation read.
    pub existing: BTreeMap<String, u64>,
}

/// A source rule: files matching `pattern` come from `source`, whatever their
/// input says. The first matching rule wins.
#[derive(Debug, Clone)]
pub struct SourceRule {
    pub pattern: Pattern,
    pub source: String,
}

/// What a plan is built from.
#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub inputs: Vec<InputSpec>,
    pub source_rules: Vec<SourceRule>,
}

impl Project {
    /// The source a file comes from: the first rule that matches, else its
    /// input's.
    pub fn source_of(&self, input: &InputSpec, rel: &str) -> String {
        self.source_rules
            .iter()
            .find(|rule| rule.pattern.is_match(rel))
            .map(|rule| rule.source.clone())
            .unwrap_or_else(|| input.source.clone())
    }

    /// Every file of `input`.
    pub fn files(&self, input: &InputSpec) -> Result<Vec<SourceFile>> {
        input
            .pattern
            .collect(&self.root)
            .with_context(|| format!("finding the files of input `{}`", input.name))
    }

    /// Every file of every input by content hash: where each content is now.
    pub fn index(&self) -> Result<BTreeMap<String, Vec<String>>> {
        let mut index: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for input in &self.inputs {
            for file in self.files(input)? {
                let bytes =
                    std::fs::read(&file.abs).with_context(|| format!("reading {}", file.rel))?;
                let paths = index
                    .entry(rbx_core::image::hash_bytes(&bytes))
                    .or_default();
                if !paths.contains(&file.rel) {
                    paths.push(file.rel);
                }
            }
        }
        Ok(index)
    }
}

/// Where a run puts the files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    /// Uploaded to Roblox.
    Cloud,
    /// Copied into Studio's content folder, nothing uploaded.
    Local,
}

/// Who the uploads belong to, as the plan shows it. The id is printed by the
/// caller and never serialized: some repositories must not hold it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanCreator {
    /// The lock section the run reads and writes.
    pub label: String,
    /// `user` or `group`; `None` for a local run, which needs no creator.
    #[serde(default)]
    pub kind: Option<String>,
}

/// The policy a run follows, printed in the plan header. The names are on
/// each upload, since a naming policy may give each asset its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanPolicy {
    pub batching: BatchPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UploadReason {
    New,
    RecipeChanged,
}

/// What a run does with one content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Upload {
        reason: UploadReason,
    },
    /// Local target: copied into the content folder.
    CopyLocal,
    /// Already uploaded. A state other than `Approved` is read again before
    /// any new upload.
    Unchanged {
        id: u64,
        #[serde(default)]
        moderation: Option<ModerationState>,
    },
    /// Cannot go: the run refuses until this is fixed.
    Blocked {
        why: String,
    },
    /// Moderation rejected the asset this content was uploaded as. The run
    /// refuses until the file is replaced and its lock entry dropped.
    Rejected {
        id: u64,
    },
}

/// One content, with every path it was found at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanItem {
    /// The first input that wants it.
    pub input: String,
    pub paths: Vec<String>,
    /// BLAKE3 of the source bytes: the lock key.
    pub hash: String,
    pub kind: String,
    pub recipe: Recipe,
    #[serde(default)]
    pub privacy: Option<AssetPrivacy>,
    pub source: String,
    /// The bytes that would be sent (prepared) for an upload or a copy, the
    /// source size otherwise.
    pub bytes: u64,
    /// The display name and description an upload is sent with, from the
    /// naming policy and this content. `None` for anything not uploaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names: Option<Names>,
    #[serde(flatten)]
    pub action: Action,
}

impl PlanItem {
    pub fn is_upload(&self) -> bool {
        matches!(self.action, Action::Upload { .. })
    }

    /// The first path, which is the one read when the item is sent.
    pub fn path(&self) -> &str {
        self.paths.first().map(String::as_str).unwrap_or("")
    }
}

/// A lock entry no file wants any more. Kept (an id is never dropped),
/// counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Orphan {
    pub hash: String,
    pub id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub format: u32,
    pub target: Target,
    pub creator: PlanCreator,
    pub policy: PlanPolicy,
    pub items: Vec<PlanItem>,
    /// Indices into `items`, the uploads only, in sending order.
    pub batches: Vec<Vec<usize>>,
    /// Only for a plan over the whole project: a narrowed one cannot tell an
    /// orphan from a file it did not look at.
    pub orphans: Vec<Orphan>,
    pub warnings: Vec<String>,
}

impl Plan {
    pub fn uploads(&self) -> usize {
        self.batches.iter().map(Vec::len).sum()
    }

    pub fn copies(&self) -> usize {
        self.count(|a| matches!(a, Action::CopyLocal))
    }

    pub fn unchanged(&self) -> usize {
        self.count(|a| matches!(a, Action::Unchanged { .. }))
    }

    pub fn blocked(&self) -> Vec<&PlanItem> {
        self.items
            .iter()
            .filter(|i| matches!(i.action, Action::Blocked { .. } | Action::Rejected { .. }))
            .collect()
    }

    /// Unchanged items whose last known state is not `Approved`: read again
    /// before any upload.
    pub fn pending(&self) -> Vec<&PlanItem> {
        self.items
            .iter()
            .filter(|i| {
                matches!(&i.action, Action::Unchanged { moderation, .. }
                    if moderation.as_ref() != Some(&ModerationState::Approved))
            })
            .collect()
    }

    fn count(&self, f: impl Fn(&Action) -> bool) -> usize {
        self.items.iter().filter(|i| f(&i.action)).count()
    }

    pub fn upload_bytes(&self) -> u64 {
        self.batches
            .iter()
            .flatten()
            .map(|&i| self.items[i].bytes)
            .sum()
    }

    /// Read a plan saved with `--plan-out`.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading the plan {}", path.display()))?;
        let plan: Plan = serde_json::from_str(&text)
            .with_context(|| format!("reading the plan {}", path.display()))?;
        if plan.format != PLAN_FORMAT {
            bail!(
                "{} is a plan of format {}, and this build reads format {PLAN_FORMAT}: build \
                 the plan again",
                path.display(),
                plan.format
            );
        }
        Ok(plan)
    }
}

/// A creator the plan refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreatorError {
    /// Id 0 is never a user or a group: an unset field, not an owner.
    ZeroId { kind: &'static str },
}

impl std::fmt::Display for CreatorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ZeroId { kind } => write!(f, "the {kind} id 0 is not an id"),
        }
    }
}

impl std::error::Error for CreatorError {}

/// Refuse a creator that cannot own an upload. A caller that words its own
/// message finds this error with `downcast_ref` on the one `build` returns.
pub fn check_creator(creator: Creator) -> std::result::Result<(), CreatorError> {
    if creator.id() == 0 {
        return Err(CreatorError::ZeroId {
            kind: creator.kind(),
        });
    }
    Ok(())
}

/// How a plan is narrowed and where it sends.
#[derive(Debug, Clone)]
pub struct PlanOptions {
    pub target: Target,
    pub creator: PlanCreator,
    /// Who the uploads go to, when the caller knows. Checked before anything
    /// is planned (see [`check_creator`]); never part of the plan, which must
    /// not hold the id.
    pub uploader: Option<Creator>,
    pub policy: BatchPolicy,
    /// Input names, or globs over project paths. Empty: everything.
    pub only: Vec<String>,
}

/// One content's facts while planning.
struct Found {
    item: PlanItem,
    /// The extension of the first path, for preparing.
    extension: String,
    abs: PathBuf,
}

/// Build the plan.
pub fn build(
    project: &Project,
    lock: &Lock,
    kinds: &Kinds,
    naming: &dyn Naming,
    batching: &dyn Batching,
    options: &PlanOptions,
) -> Result<Plan> {
    if let (Target::Cloud, Some(creator)) = (options.target, options.uploader) {
        check_creator(creator)?;
    }
    let filter = Only::new(&options.only, project)?;
    let label = options.creator.label.as_str();
    let section = lock.section(label);

    let mut found: Vec<Found> = Vec::new();
    let mut by_hash: BTreeMap<String, usize> = BTreeMap::new();

    for input in &project.inputs {
        let kind = kinds.get(&input.kind)?;
        kind.check_recipe(&input.recipe)
            .with_context(|| format!("input `{}`", input.name))?;
        for file in project.files(input)? {
            if !filter.wants(&input.name, &file.rel) {
                continue;
            }
            let bytes =
                std::fs::read(&file.abs).with_context(|| format!("reading {}", file.rel))?;
            let hash = rbx_core::image::hash_bytes(&bytes);
            if let Some(&index) = by_hash.get(&hash) {
                let existing = &mut found[index].item;
                existing.paths.push(file.rel.clone());
                if existing.kind != input.kind || existing.recipe != input.recipe {
                    existing.action = Action::Blocked {
                        why: format!(
                            "the same content is wanted by input `{}` ({} {}) and input `{}` ({} \
                             {}); one content is one asset, so the two must agree",
                            existing.input,
                            existing.kind,
                            existing.recipe,
                            input.name,
                            input.kind,
                            input.recipe
                        ),
                    };
                }
                continue;
            }
            let extension = file.extension();
            let action = match kind.check(&extension, &bytes) {
                Err(e) => Action::Blocked {
                    why: format!("{e:#}"),
                },
                Ok(()) => decide(
                    section.and_then(|s| s.get(&hash)),
                    input,
                    options.target,
                    kind.spec(),
                ),
            };
            // The content is read only for a file this run sends or copies:
            // decoding every model again on each plan would cost the same
            // seconds for files the lock already holds.
            let action = match action {
                Action::Upload { .. } | Action::CopyLocal => {
                    match kind.check_content(&extension, &bytes) {
                        Ok(()) => action,
                        Err(e) => Action::Blocked {
                            why: format!("{e:#}"),
                        },
                    }
                }
                other => other,
            };
            by_hash.insert(hash.clone(), found.len());
            found.push(Found {
                item: PlanItem {
                    input: input.name.clone(),
                    paths: vec![file.rel.clone()],
                    hash,
                    kind: input.kind.clone(),
                    recipe: input.recipe.clone(),
                    privacy: input.privacy,
                    source: project.source_of(input, &file.rel),
                    bytes: bytes.len() as u64,
                    names: None,
                    action,
                },
                extension,
                abs: file.abs.clone(),
            });
        }
    }

    // Prepared sizes for what will be sent: the plan shows the wire bytes.
    for f in &mut found {
        let upload = matches!(f.item.action, Action::Upload { .. });
        if upload || f.item.action == Action::CopyLocal {
            let kind = kinds.get(&f.item.kind)?;
            let bytes = std::fs::read(&f.abs)?;
            match kind.prepare(&f.extension, &bytes, &f.item.recipe) {
                // Preparing can grow a file (a bled JPEG becomes a PNG): the
                // limit is on what is sent. It is Roblox's, so a local copy
                // has none.
                Ok(prepared) if upload && prepared.bytes.len() as u64 > kind.spec().max_bytes => {
                    f.item.action = Action::Blocked {
                        why: format!(
                            "prepared, it is {} bytes, over the {} bytes Roblox takes for {} \
                             files",
                            prepared.bytes.len(),
                            kind.spec().max_bytes,
                            kind.spec().name
                        ),
                    }
                }
                Ok(prepared) => f.item.bytes = prepared.bytes.len() as u64,
                Err(e) => {
                    f.item.action = Action::Blocked {
                        why: format!("preparing it failed: {e:#}"),
                    }
                }
            }
        }
    }

    let mut items: Vec<PlanItem> = found.into_iter().map(|f| f.item).collect();
    // Each upload's names, from its own content: what the plan prints is
    // what is sent.
    for item in items.iter_mut().filter(|i| i.is_upload()) {
        item.names = Some(naming.names(&item.kind, &item.hash)?);
    }
    let uploads: Vec<usize> = (0..items.len()).filter(|&i| items[i].is_upload()).collect();
    let batches = batching.split(&options.policy, &items, &uploads);

    let orphans = if filter.is_everything() {
        let wanted: BTreeSet<&str> = items.iter().map(|i| i.hash.as_str()).collect();
        section
            .map(|s| {
                s.iter()
                    .filter(|(hash, _)| !wanted.contains(hash.as_str()))
                    .map(|(hash, e)| Orphan {
                        hash: hash.clone(),
                        id: e.id,
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let mut warnings = Vec::new();
    let audio = uploads
        .iter()
        .filter(|&&i| items[i].kind == "audio")
        .count();
    if audio > 0 {
        warnings.push(format!(
            "{audio} audio upload(s): Roblox caps audio uploads per account over 30 days \
             (2,000 for an ID-verified account, 100 otherwise), and a refusal for the \
             quota stops the run"
        ));
    }
    if !filter.unmatched.is_empty() {
        warnings.push(format!(
            "the selection matched no input and no file for: {}",
            filter.unmatched.join(", ")
        ));
    }

    let mut plan = Plan {
        format: PLAN_FORMAT,
        target: options.target,
        creator: options.creator.clone(),
        policy: PlanPolicy {
            batching: options.policy.clone(),
        },
        items,
        batches,
        orphans,
        warnings,
    };
    if options.target == Target::Local {
        plan.batches.clear();
    }
    Ok(plan)
}

/// What a file's lock entry says to do with it.
fn decide(
    entry: Option<&crate::lock::Entry>,
    input: &InputSpec,
    target: Target,
    kind: &crate::kind::KindSpec,
) -> Action {
    let local_ok = kind.local;
    // Studio loads such a kind by asset id only: a local run keeps the cloud
    // id of one uploaded before, and cannot stand in for one that has none.
    let no_local = |what: &str| Action::Blocked {
        why: format!(
            "{} files cannot be used from Studio's content folder, only by asset id, and \
             {what}: upload it to the cloud first",
            kind.name
        ),
    };
    match entry {
        // One content is one asset, of one kind. Reusing the id of another
        // kind would hand a sound's id to a model module; uploading again
        // would drop the lock's id. Neither is silent: the entry is forgotten
        // on purpose first.
        Some(entry) if entry.kind != input.kind => Action::Blocked {
            why: format!(
                "the lock records this content as {} asset {}, and input `{}` wants it as {}: \
                 forget the entry to upload it again as {}",
                entry.kind, entry.id, input.name, input.kind, input.kind
            ),
        },
        Some(entry) if entry.recipe() != input.recipe => match target {
            Target::Cloud => Action::Upload {
                reason: UploadReason::RecipeChanged,
            },
            Target::Local if local_ok => Action::CopyLocal,
            Target::Local => no_local("its recipe changed since its upload"),
        },
        Some(entry) if entry.moderation == Some(ModerationState::Rejected) => {
            Action::Rejected { id: entry.id }
        }
        Some(entry) => Action::Unchanged {
            id: entry.id,
            moderation: entry.moderation.clone(),
        },
        None => match target {
            Target::Cloud => Action::Upload {
                reason: UploadReason::New,
            },
            Target::Local if local_ok => Action::CopyLocal,
            Target::Local => no_local("this one has no cloud id yet"),
        },
    }
}

/// `--only`: input names, or globs over project paths.
struct Only {
    inputs: BTreeSet<String>,
    globs: Vec<Pattern>,
    unmatched: Vec<String>,
    everything: bool,
}

impl Only {
    fn new(only: &[String], project: &Project) -> Result<Self> {
        let names: BTreeSet<&str> = project.inputs.iter().map(|i| i.name.as_str()).collect();
        let mut inputs = BTreeSet::new();
        let mut globs = Vec::new();
        let mut unmatched = Vec::new();
        for value in only {
            if names.contains(value.as_str()) {
                inputs.insert(value.clone());
            } else {
                let pattern = Pattern::new(value)?;
                let mut hit = false;
                for input in &project.inputs {
                    if project
                        .files(input)?
                        .iter()
                        .any(|f| pattern.is_match(&f.rel))
                    {
                        hit = true;
                        break;
                    }
                }
                if !hit {
                    unmatched.push(value.clone());
                }
                globs.push(pattern);
            }
        }
        Ok(Self {
            inputs,
            globs,
            unmatched,
            everything: only.is_empty(),
        })
    }

    fn is_everything(&self) -> bool {
        self.everything
    }

    fn wants(&self, input: &str, rel: &str) -> bool {
        self.everything || self.inputs.contains(input) || self.globs.iter().any(|g| g.is_match(rel))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::batching::{FixedBatches, WaitFor};
    use crate::lock::Entry;
    use crate::naming::ConstantNaming;

    pub(crate) fn png() -> Vec<u8> {
        let img = ::image::RgbaImage::from_pixel(2, 2, ::image::Rgba([0, 128, 255, 255]));
        let mut out = Vec::new();
        ::image::DynamicImage::ImageRgba8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut out),
                ::image::ImageFormat::Png,
            )
            .unwrap();
        out
    }

    pub(crate) fn project(root: &Path, pattern: &str) -> Project {
        Project {
            root: root.to_path_buf(),
            inputs: vec![InputSpec {
                name: "art".into(),
                kind: "image".into(),
                pattern: Pattern::new(pattern).unwrap(),
                recipe: Recipe { bleed: Some(false) },
                privacy: None,
                source: "pack".into(),
                existing: BTreeMap::new(),
            }],
            source_rules: vec![],
        }
    }

    pub(crate) fn naming() -> ConstantNaming {
        ConstantNaming::new(BTreeMap::from([
            ("image".to_string(), Names::new("Image", "Image")),
            ("audio".to_string(), Names::new("Sound", "Sound")),
            ("model".to_string(), Names::new("Model", "Model")),
            ("mesh".to_string(), Names::new("Mesh", "Mesh")),
        ]))
        .unwrap()
    }

    pub(crate) fn options(size: usize) -> PlanOptions {
        PlanOptions {
            target: Target::Cloud,
            creator: PlanCreator {
                label: "owner".into(),
                kind: Some("group".into()),
            },
            uploader: None,
            policy: BatchPolicy {
                size,
                per_input: BTreeMap::new(),
                wait: WaitFor::Approved,
                timeout_secs: 600,
            },
            only: vec![],
        }
    }

    fn plan(root: &Path, lock: &Lock, opts: &PlanOptions) -> Plan {
        build(
            &project(root, "art/**/*.png"),
            lock,
            &Kinds::builtin(),
            &naming(),
            &FixedBatches,
            opts,
        )
        .unwrap()
    }

    /// A kind whose preparing doubles the file, over its limit of 10 bytes.
    struct Grows;

    static GROWS: crate::kind::KindSpec = crate::kind::KindSpec {
        name: "grows",
        extensions: &[("txt", "text/plain")],
        asset_type: "Decal",
        max_bytes: 10,
        recipe_options: &[],
        local: true,
    };

    impl crate::kind::AssetKind for Grows {
        fn spec(&self) -> &crate::kind::KindSpec {
            &GROWS
        }
        fn check_recipe(&self, _: &Recipe) -> Result<()> {
            Ok(())
        }
        fn check(&self, _: &str, _: &[u8]) -> Result<()> {
            Ok(())
        }
        fn prepare(&self, _: &str, bytes: &[u8], _: &Recipe) -> Result<crate::kind::Prepared> {
            Ok(crate::kind::Prepared {
                bytes: [bytes, bytes].concat(),
                mime: "text/plain",
                extension: "txt",
            })
        }
    }

    #[test]
    fn a_file_over_the_limit_once_prepared_is_blocked() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        std::fs::write(dir.path().join("art/a.txt"), b"eight by").unwrap();
        let mut kinds = Kinds::empty();
        kinds.register(Box::new(Grows));
        let mut project = project(dir.path(), "art/*.txt");
        project.inputs[0].kind = "grows".into();
        project.inputs[0].recipe = Recipe::default();
        let p = build(
            &project,
            &Lock::new(),
            &kinds,
            &naming(),
            &FixedBatches,
            &options(10),
        )
        .unwrap();
        assert_eq!(p.uploads(), 0);
        assert_eq!(p.blocked().len(), 1);
    }

    /// The size limit is Roblox's: a file over it is blocked for upload and
    /// copied for the local target.
    #[test]
    fn the_size_limit_holds_for_uploads_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        std::fs::write(dir.path().join("art/a.txt"), b"twenty bytes of text").unwrap();
        let mut kinds = Kinds::empty();
        kinds.register(Box::new(Grows));
        let mut project = project(dir.path(), "art/*.txt");
        project.inputs[0].kind = "grows".into();
        project.inputs[0].recipe = Recipe::default();
        let plan = |target| {
            let mut opts = options(10);
            opts.target = target;
            build(
                &project,
                &Lock::new(),
                &kinds,
                &naming(),
                &FixedBatches,
                &opts,
            )
            .unwrap()
        };
        assert_eq!(plan(Target::Cloud).blocked().len(), 1);
        let local = plan(Target::Local);
        assert!(local.blocked().is_empty(), "{:?}", local.items);
        assert_eq!(local.items[0].action, Action::CopyLocal);
    }

    /// A naming policy that uses the content key.
    struct ByHash;

    impl Naming for ByHash {
        fn names(&self, _kind: &str, hash: &str) -> Result<Names> {
            Ok(Names::new(format!("Image {}", &hash[..8]), "Image"))
        }
    }

    #[test]
    fn each_upload_gets_the_names_of_its_own_content() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        std::fs::write(dir.path().join("art/a.png"), png()).unwrap();
        let mut b = png();
        b.extend_from_slice(b"another content");
        std::fs::write(dir.path().join("art/b.png"), &b).unwrap();
        let p = build(
            &project(dir.path(), "art/*.png"),
            &Lock::new(),
            &Kinds::builtin(),
            &ByHash,
            &FixedBatches,
            &options(10),
        )
        .unwrap();
        for item in &p.items {
            let names = item.names.as_ref().unwrap();
            assert_eq!(names.display_name, format!("Image {}", &item.hash[..8]));
        }
    }

    fn entry(id: u64, bleed: bool, state: Option<ModerationState>) -> Entry {
        Entry {
            id,
            kind: "image".into(),
            bleed: Some(bleed),
            moderation: state,
            since: None,
            uploaded: None,
            path: None,
            source: None,
            also: vec![],
        }
    }

    #[test]
    fn new_files_are_uploads_in_batches_and_duplicates_are_one_item() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        let a = png();
        std::fs::write(dir.path().join("art/a.png"), &a).unwrap();
        std::fs::write(dir.path().join("art/copy.png"), &a).unwrap();
        let mut b = png();
        b.extend_from_slice(b"trailing bytes make another content");
        std::fs::write(dir.path().join("art/b.png"), &b).unwrap();

        let p = plan(dir.path(), &Lock::new(), &options(1));
        assert_eq!(p.items.len(), 2);
        assert_eq!(p.uploads(), 2);
        assert_eq!(p.batches.len(), 2);
        let dup = p.items.iter().find(|i| i.paths.len() == 2).unwrap();
        assert_eq!(dup.paths, ["art/a.png", "art/copy.png"]);
    }

    #[test]
    fn the_lock_decides_unchanged_recipe_changed_and_rejected() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        let a = png();
        std::fs::write(dir.path().join("art/a.png"), &a).unwrap();
        let hash = rbx_core::image::hash_bytes(&a);

        let mut lock = Lock::new();
        lock.section_mut("owner").insert(
            hash.clone(),
            entry(7, false, Some(ModerationState::Approved)),
        );
        let p = plan(dir.path(), &lock, &options(10));
        assert!(matches!(p.items[0].action, Action::Unchanged { id: 7, .. }));
        assert_eq!(p.uploads(), 0);

        lock.section_mut("owner").insert(
            hash.clone(),
            entry(7, true, Some(ModerationState::Approved)),
        );
        let p = plan(dir.path(), &lock, &options(10));
        assert_eq!(
            p.items[0].action,
            Action::Upload {
                reason: UploadReason::RecipeChanged
            }
        );

        lock.section_mut("owner")
            .insert(hash, entry(7, false, Some(ModerationState::Rejected)));
        let p = plan(dir.path(), &lock, &options(10));
        assert_eq!(p.blocked().len(), 1);
    }

    #[test]
    fn another_label_does_not_see_the_owner_section() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        let a = png();
        std::fs::write(dir.path().join("art/a.png"), &a).unwrap();
        let mut lock = Lock::new();
        lock.section_mut("owner").insert(
            rbx_core::image::hash_bytes(&a),
            entry(7, false, Some(ModerationState::Approved)),
        );
        let mut opts = options(10);
        opts.creator.label = "prod".into();
        assert_eq!(plan(dir.path(), &lock, &opts).uploads(), 1);
    }

    #[test]
    fn a_broken_file_is_blocked_not_sent() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        std::fs::write(dir.path().join("art/bad.png"), b"not a png").unwrap();
        let p = plan(dir.path(), &Lock::new(), &options(10));
        assert_eq!(p.blocked().len(), 1);
        assert_eq!(p.uploads(), 0);
    }

    #[test]
    fn orphans_are_listed_only_for_a_whole_plan() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        std::fs::write(dir.path().join("art/a.png"), png()).unwrap();
        let mut lock = Lock::new();
        lock.section_mut("owner")
            .insert("gone".into(), entry(9, false, None));
        let p = plan(dir.path(), &lock, &options(10));
        assert_eq!(
            p.orphans,
            vec![Orphan {
                hash: "gone".into(),
                id: 9
            }]
        );

        let mut opts = options(10);
        opts.only = vec!["art/a.png".into()];
        assert!(plan(dir.path(), &lock, &opts).orphans.is_empty());
    }

    #[test]
    fn a_creator_with_id_zero_is_refused_before_planning() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        std::fs::write(dir.path().join("art/a.png"), png()).unwrap();
        for (creator, kind) in [(Creator::Group(0), "group"), (Creator::User(0), "user")] {
            let mut opts = options(10);
            opts.uploader = Some(creator);
            let err = build(
                &project(dir.path(), "art/**/*.png"),
                &Lock::new(),
                &Kinds::builtin(),
                &naming(),
                &FixedBatches,
                &opts,
            )
            .unwrap_err();
            assert_eq!(
                err.downcast_ref::<CreatorError>(),
                Some(&CreatorError::ZeroId { kind })
            );
            // A local run uploads nothing, so it needs no creator.
            opts.target = Target::Local;
            opts.creator.kind = None;
            assert!(build(
                &project(dir.path(), "art/**/*.png"),
                &Lock::new(),
                &Kinds::builtin(),
                &naming(),
                &FixedBatches,
                &opts,
            )
            .is_ok());
        }
        let mut opts = options(10);
        opts.uploader = Some(Creator::Group(1234567890));
        assert_eq!(plan(dir.path(), &Lock::new(), &opts).items.len(), 1);
    }

    #[test]
    fn the_plan_round_trips_through_json() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        std::fs::write(dir.path().join("art/a.png"), png()).unwrap();
        let p = plan(dir.path(), &Lock::new(), &options(10));
        let path = dir.path().join("plan.json");
        std::fs::write(&path, serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(Plan::load(&path).unwrap(), p);
    }

    pub(crate) fn model_project(root: &Path) -> Project {
        Project {
            root: root.to_path_buf(),
            inputs: vec![InputSpec {
                name: "models".into(),
                kind: "model".into(),
                pattern: Pattern::new("models/*").unwrap(),
                recipe: Recipe::default(),
                privacy: None,
                source: "pack".into(),
                existing: BTreeMap::new(),
            }],
            source_rules: vec![],
        }
    }

    fn model_plan(root: &Path, lock: &Lock, opts: &PlanOptions) -> Plan {
        build(
            &model_project(root),
            lock,
            &Kinds::builtin(),
            &naming(),
            &FixedBatches,
            opts,
        )
        .unwrap()
    }

    /// A model is planned like any upload, under the model names; an
    /// animation and a file of another kind in the folder are blocked.
    #[test]
    fn models_are_uploads_and_an_animation_is_blocked() {
        use crate::kind::model_files::{rbxm, rbxmx};
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        std::fs::write(dir.path().join("models/crate.rbxm"), rbxm("Model")).unwrap();
        std::fs::write(dir.path().join("models/barrel.rbxmx"), rbxmx("Folder")).unwrap();
        std::fs::write(
            dir.path().join("models/walk.rbxm"),
            rbxm("KeyframeSequence"),
        )
        .unwrap();
        std::fs::write(dir.path().join("models/icon.png"), png()).unwrap();

        let p = model_plan(dir.path(), &Lock::new(), &options(10));
        assert_eq!(p.uploads(), 2);
        for item in p.items.iter().filter(|i| i.is_upload()) {
            assert_eq!(item.kind, "model");
            assert_eq!(item.recipe, Recipe::default());
            assert_eq!(item.names.as_ref().unwrap().display_name, "Model");
        }
        let blocked: Vec<&str> = p.blocked().iter().map(|i| i.path()).collect();
        assert_eq!(blocked, ["models/icon.png", "models/walk.rbxm"]);
    }

    /// Under the local target, a model keeps its cloud id, and one never
    /// uploaded is blocked: Studio cannot load a model from its content
    /// folder.
    #[test]
    fn a_local_plan_keeps_a_model_cloud_id_and_blocks_a_new_one() {
        use crate::kind::model_files::rbxm;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        let known = rbxm("Model");
        std::fs::write(dir.path().join("models/known.rbxm"), &known).unwrap();
        std::fs::write(dir.path().join("models/new.rbxm"), rbxm("Folder")).unwrap();
        let mut lock = Lock::new();
        let mut uploaded = entry(42, false, Some(ModerationState::Approved));
        uploaded.kind = "model".into();
        uploaded.bleed = None;
        lock.section_mut("owner")
            .insert(rbx_core::image::hash_bytes(&known), uploaded);

        let mut opts = options(10);
        opts.target = Target::Local;
        let p = model_plan(dir.path(), &lock, &opts);
        let known = p
            .items
            .iter()
            .find(|i| i.path() == "models/known.rbxm")
            .unwrap();
        assert!(
            matches!(known.action, Action::Unchanged { id: 42, .. }),
            "{known:?}"
        );
        let new = p
            .items
            .iter()
            .find(|i| i.path() == "models/new.rbxm")
            .unwrap();
        match &new.action {
            Action::Blocked { why } => {
                assert!(
                    why.contains("model files cannot be used from Studio"),
                    "{why}"
                );
                assert!(!why.contains("--"), "a CLI option in the library: {why}");
                assert!(!why.contains("  "), "a lost line continuation: {why}");
            }
            other => panic!("{other:?}"),
        }
    }

    /// A mesh the lock holds keeps its id, a new one is an upload under the
    /// mesh names, and a file that is not a Roblox mesh is blocked. The
    /// first case is a lock moved over from model uploads: its ids were
    /// never sent as `Mesh`, and must not be sent again.
    #[test]
    fn a_locked_mesh_keeps_its_id_and_a_new_one_is_an_upload() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("meshes")).unwrap();
        let known = b"version 2.00\n\x0c\x00\x28\x0c\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
        std::fs::write(dir.path().join("meshes/known.mesh"), &known).unwrap();
        std::fs::write(dir.path().join("meshes/new.mesh"), b"version 2.00\n\x0c").unwrap();
        std::fs::write(dir.path().join("meshes/fake.mesh"), b"glTF").unwrap();
        let mut lock = Lock::new();
        lock.section_mut("owner")
            .insert(rbx_core::image::hash_bytes(&known), model_entry(77, "mesh"));
        let mut project = model_project(dir.path());
        project.inputs[0].kind = "mesh".into();
        project.inputs[0].pattern = Pattern::new("meshes/*").unwrap();

        let p = build(
            &project,
            &lock,
            &Kinds::builtin(),
            &naming(),
            &FixedBatches,
            &options(10),
        )
        .unwrap();
        let item = |path: &str| p.items.iter().find(|i| i.path() == path).unwrap();
        assert!(
            matches!(
                item("meshes/known.mesh").action,
                Action::Unchanged { id: 77, .. }
            ),
            "{:?}",
            item("meshes/known.mesh")
        );
        let new = item("meshes/new.mesh");
        assert!(new.is_upload(), "{new:?}");
        assert_eq!(new.kind, "mesh");
        assert_eq!(new.names.as_ref().unwrap().display_name, "Mesh");
        match &item("meshes/fake.mesh").action {
            Action::Blocked { why } => assert!(why.contains("not a Roblox mesh file"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    fn model_entry(id: u64, kind: &str) -> Entry {
        Entry {
            kind: kind.into(),
            bleed: None,
            ..entry(id, false, Some(ModerationState::Approved))
        }
    }

    /// A model the lock holds is not decoded again: a file that would not
    /// decode stays `Unchanged`. The same bytes with no entry are read, and
    /// blocked.
    #[test]
    fn a_model_is_read_only_when_it_is_to_be_sent() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        let bytes = b"<roblox! not really".to_vec();
        std::fs::write(dir.path().join("models/old.rbxm"), &bytes).unwrap();
        let mut lock = Lock::new();
        lock.section_mut("owner")
            .insert(rbx_core::image::hash_bytes(&bytes), model_entry(7, "model"));

        let p = model_plan(dir.path(), &lock, &options(10));
        assert!(
            matches!(p.items[0].action, Action::Unchanged { id: 7, .. }),
            "{:?}",
            p.items[0]
        );
        let p = model_plan(dir.path(), &Lock::new(), &options(10));
        assert_eq!(p.blocked().len(), 1, "{p:?}");
    }

    /// A model file over 20 MB is blocked by its size, not decoded.
    #[test]
    fn a_model_over_the_limit_is_blocked_by_its_size() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        let mut bytes = crate::kind::model_files::rbxm("Model");
        bytes.resize(20_000_001, 0);
        std::fs::write(dir.path().join("models/big.rbxm"), &bytes).unwrap();
        let p = model_plan(dir.path(), &Lock::new(), &options(10));
        match &p.items[0].action {
            Action::Blocked { why } => assert!(why.contains("over the 20000000 bytes"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    /// The lock's entry for a content was made for another kind: blocked,
    /// neither reused nor uploaded again over it.
    #[test]
    fn a_content_locked_under_another_kind_is_blocked() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        let bytes = crate::kind::model_files::rbxm("Model");
        std::fs::write(dir.path().join("models/crate.rbxm"), &bytes).unwrap();
        let mut lock = Lock::new();
        lock.section_mut("owner")
            .insert(rbx_core::image::hash_bytes(&bytes), model_entry(9, "audio"));
        for target in [Target::Cloud, Target::Local] {
            let mut opts = options(10);
            opts.target = target;
            let p = model_plan(dir.path(), &lock, &opts);
            match &p.items[0].action {
                Action::Blocked { why } => {
                    assert!(why.contains("as audio asset 9"), "{why}");
                    assert!(why.contains("forget the entry"), "{why}");
                }
                other => panic!("{other:?}"),
            }
        }
    }

    /// A model with a ModuleScript is planned like any other.
    #[test]
    fn a_model_holding_a_module_script_is_an_upload() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        let xml = crate::kind::model_files::rbxmx_with_module();
        std::fs::write(dir.path().join("models/kit.rbxmx"), &xml).unwrap();
        std::fs::write(
            dir.path().join("models/kit.rbxm"),
            crate::kind::model_files::to_binary(&xml),
        )
        .unwrap();
        let p = model_plan(dir.path(), &Lock::new(), &options(10));
        assert_eq!(p.uploads(), 2, "{p:?}");
    }
}
