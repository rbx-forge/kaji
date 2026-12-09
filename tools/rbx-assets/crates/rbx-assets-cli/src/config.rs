//! `rbxassets.toml`: what the project uploads, and every policy the run
//! follows, written out.
//!
//! Unknown keys are refused, so a typo is an error rather than a setting
//! silently ignored. Nothing has an implicit default that changes what is
//! sent: `init` writes every value, and an image input must say `bleed` and
//! every input its `privacy` and `source`.
//!
//! Paths are relative to the directory holding this file, which is the
//! project root.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rbx_assets::batching::{BatchPolicy, WaitFor};
use rbx_assets::codegen::{LuauCodegen, Style};
use rbx_assets::files::Pattern;
use rbx_assets::kind::{Kinds, Recipe};
use rbx_assets::naming::{ConstantNaming, Names};
use rbx_assets::plan::{InputSpec, Project, SourceRule};
use rbx_assets::whois::SourceInfo;
use rbx_assets::AssetPrivacy;
use rbx_core::owner::Owner;
use serde::Deserialize;

pub const CONFIG_FILE: &str = "rbxassets.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Names per kind.
    pub naming: BTreeMap<String, NamesConfig>,
    pub batching: BatchingConfig,
    pub lock: LockConfig,
    /// Only read when no `rbxplace.toml` owner applies.
    #[serde(default)]
    pub creator: Option<Owner>,
    #[serde(default)]
    pub local: Option<LocalConfig>,
    #[serde(default)]
    pub sources: BTreeMap<String, SourceInfo>,
    #[serde(default)]
    pub source_rules: Vec<SourceRuleConfig>,
    #[serde(default)]
    pub inputs: BTreeMap<String, InputConfig>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamesConfig {
    pub display_name: String,
    pub description: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchingConfig {
    pub size: usize,
    pub wait: WaitFor,
    pub timeout_secs: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockConfig {
    pub path: PathBuf,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalConfig {
    pub project: String,
    /// A path, or `auto` to ask the Studio install.
    pub content_dir: String,
    /// Folders scanned for a local id pasted by hand.
    #[serde(default)]
    pub scan: Vec<PathBuf>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRuleConfig {
    pub path: String,
    pub source: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputConfig {
    pub kind: String,
    pub path: String,
    #[serde(default)]
    pub bleed: Option<bool>,
    pub privacy: AssetPrivacy,
    pub source: String,
    #[serde(default)]
    pub batch_size: Option<usize>,
    #[serde(default)]
    pub codegen: Option<CodegenConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodegenConfig {
    pub output: PathBuf,
    pub style: Style,
    pub strip_extensions: bool,
}

/// The config, read and resolved against its directory.
#[derive(Debug)]
pub struct Loaded {
    pub path: PathBuf,
    pub root: PathBuf,
    pub config: Config,
}

impl Loaded {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| {
            format!(
                "reading {} (run `rbx-assets init` to write one)",
                path.display()
            )
        })?;
        let config: Config =
            toml::from_str(&text).with_context(|| format!("reading {}", path.display()))?;
        let root = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        let loaded = Self {
            path: path.to_path_buf(),
            root,
            config,
        };
        loaded.validate()?;
        Ok(loaded)
    }

    fn validate(&self) -> Result<()> {
        let c = &self.config;
        if c.batching.size == 0 {
            bail!("[batching] size must be at least 1");
        }
        let kinds = Kinds::builtin();
        for (name, input) in &c.inputs {
            kinds
                .get(&input.kind)
                .with_context(|| format!("[inputs.{name}]"))?;
            if !c.sources.contains_key(&input.source) {
                bail!(
                    "[inputs.{name}] names source `{}`, which no [sources.{}] describes",
                    input.source,
                    input.source
                );
            }
            if input.batch_size == Some(0) {
                bail!("[inputs.{name}] batch_size must be at least 1");
            }
        }
        for rule in &c.source_rules {
            if !c.sources.contains_key(&rule.source) {
                bail!(
                    "a [[source_rules]] entry names source `{}`, which no [sources] entry describes",
                    rule.source
                );
            }
        }
        if let Some(local) = &c.local {
            rbx_assets::local::check_project(&local.project)?;
        }
        Ok(())
    }

    pub fn project(&self) -> Result<Project> {
        let mut inputs = Vec::new();
        for (name, input) in &self.config.inputs {
            inputs.push(InputSpec {
                name: name.clone(),
                kind: input.kind.clone(),
                pattern: Pattern::new(&input.path).with_context(|| format!("[inputs.{name}]"))?,
                recipe: Recipe { bleed: input.bleed },
                privacy: Some(input.privacy),
                source: input.source.clone(),
            });
        }
        let source_rules = self
            .config
            .source_rules
            .iter()
            .map(|r| {
                Ok(SourceRule {
                    pattern: Pattern::new(&r.path)?,
                    source: r.source.clone(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Project {
            root: self.root.clone(),
            inputs,
            source_rules,
        })
    }

    pub fn naming(&self) -> Result<ConstantNaming> {
        ConstantNaming::new(
            self.config
                .naming
                .iter()
                .map(|(kind, n)| (kind.clone(), Names::new(&n.display_name, &n.description)))
                .collect(),
        )
        .context("[naming]")
    }

    /// The batching policy; `batch` (`--batch N`) replaces every size.
    pub fn policy(&self, batch: Option<usize>) -> BatchPolicy {
        let c = &self.config.batching;
        let per_input = match batch {
            Some(_) => BTreeMap::new(),
            None => self
                .config
                .inputs
                .iter()
                .filter_map(|(name, i)| i.batch_size.map(|s| (name.clone(), s)))
                .collect(),
        };
        BatchPolicy {
            size: batch.unwrap_or(c.size).max(1),
            per_input,
            wait: c.wait,
            timeout_secs: c.timeout_secs,
        }
    }

    pub fn lock_path(&self) -> PathBuf {
        self.root.join(&self.config.lock.path)
    }

    /// The inputs that generate a module, with their codegen settings.
    pub fn codegen_inputs(&self) -> Vec<(String, CodegenConfig, LuauCodegen)> {
        self.config
            .inputs
            .iter()
            .filter_map(|(name, i)| {
                i.codegen.as_ref().map(|c| {
                    (
                        name.clone(),
                        c.clone(),
                        LuauCodegen {
                            style: c.style,
                            strip_extensions: c.strip_extensions,
                        },
                    )
                })
            })
            .collect()
    }

    pub fn local(&self) -> Result<&LocalConfig> {
        self.config.local.as_ref().context(
            "the local target needs a [local] table in rbxassets.toml (project, content_dir)",
        )
    }
}

/// What `init` writes: every default spelled out.
pub fn template(project: &str) -> String {
    format!(
        r#"# rbx-assets: what this project uploads to Roblox, and how.
# Every value the tool uses is written here; nothing is implied.
# Reference: https://rbx-forge.github.io/kaji/rbx-assets/configuration/

# The display name and description of every uploaded asset, per kind. One
# neutral text for all: a moderation notice cites the asset id, and a file name
# would say which pack the art came from. Roblox refuses its own brand here.
[naming.image]
display_name = "Asset"
description = "Asset"

[naming.audio]
display_name = "Asset"
description = "Asset"

# Uploads go in batches of `size` (an input's `batch_size` replaces it for that
# input's files). Each batch's moderation is awaited before the next one:
# `approved` reads every new id until Approved, `operation` accepts Reviewing.
# The run stops at the first rejection, so `size` caps what one bad batch costs.
[batching]
size = 10
wait = "approved"
timeout_secs = 600

# Where the ids are recorded. Commit this file.
[lock]
path = "rbxassets.lock.toml"

# Who uploads, when no rbxplace.toml [owner] applies (--env resolves that one,
# and RBX_ASSETS_CREATOR=group:<id> overrides both).
# [creator]
# type = "group"
# id = 1234567890

# The Studio-only target (`sync --target local`): files copied into Studio's
# content folder under .rbx-assets-<project>, nothing uploaded. `auto` asks the
# Studio install for the folder. `scan` lists the folders `check` searches for
# a local id pasted by hand.
[local]
project = "{project}"
content_dir = "auto"
scan = ["src"]

# Where files come from, recorded at upload so `whois` can answer a notice.
# [sources.my-pack]
# name = "My pack"
# licence = "CC0-1.0"
# url = "https://example.org/my-pack"

# Files matching a rule come from its source, whatever their input says.
# [[source_rules]]
# path = "assets/images/borrowed/**"
# source = "my-pack"

# One input per folder of files. `*` stops at `/`, `**` crosses it.
# [inputs.images]
# kind = "image"
# path = "assets/images/**/*.png"
# bleed = false
# privacy = "Default"
# source = "my-pack"
# batch_size = 1
# codegen = {{ output = "src/shared/ImageIds.luau", style = "nested", strip_extensions = true }}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_loads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILE);
        std::fs::write(&path, template("game")).unwrap();
        let loaded = Loaded::load(&path).unwrap();
        assert_eq!(loaded.config.batching.size, 10);
        assert!(loaded.config.inputs.is_empty());
    }

    #[test]
    fn an_unknown_key_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILE);
        std::fs::write(&path, format!("{}\nsurprise = 1\n", template("game"))).unwrap();
        assert!(Loaded::load(&path).is_err());
    }

    #[test]
    fn an_input_without_a_described_source_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILE);
        std::fs::write(
            &path,
            format!(
                "{}\n[inputs.a]\nkind = \"image\"\npath = \"a/*.png\"\nbleed = false\n\
                 privacy = \"Default\"\nsource = \"nowhere\"\n",
                template("game")
            ),
        )
        .unwrap();
        let error = format!("{:#}", Loaded::load(&path).unwrap_err());
        assert!(error.contains("nowhere"), "{error}");
    }
}
