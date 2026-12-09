//! Modules mapping each file of an input to its asset id.
//!
//! The built-in writes Luau in asphalt's two styles, so a game swaps its
//! modules one for one: `nested` (one table per folder) or `flat` (one key
//! per path), extensions kept or stripped, values `"rbxassetid://<id>"`. A
//! `Codegen` is a trait so another output (TypeScript, JSON) is a new type.
//!
//! A module that holds a local Studio id says so twice: a marker line at the
//! top and a comment after each local value. Both show in a diff, and the
//! marker is what `check` refuses before a publish.

use std::collections::BTreeMap;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// The first line of a module holding local ids.
pub const LOCAL_MARKER: &str = "-- rbx-assets: local ids";

/// What a file maps to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetRef {
    Cloud(u64),
    /// `rbxasset://...`, valid in Studio on one machine only.
    Local(String),
}

impl AssetRef {
    pub fn value(&self) -> String {
        match self {
            AssetRef::Cloud(id) => format!("rbxassetid://{id}"),
            AssetRef::Local(url) => url.clone(),
        }
    }

    pub fn is_local(&self) -> bool {
        matches!(self, AssetRef::Local(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    #[default]
    Nested,
    Flat,
}

/// Renders one module from `(path relative to the input's folder, id)`, and
/// from ids that exist already, keyed as the module shows them. A key given
/// by both is an error naming both.
pub trait Codegen {
    fn render(
        &self,
        module: &str,
        entries: &[(String, AssetRef)],
        existing: &BTreeMap<String, u64>,
    ) -> Result<String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuauCodegen {
    pub style: Style,
    pub strip_extensions: bool,
    /// Comment lines written at the top, as the caller words them (what
    /// generated the module, how to regenerate it). Each line gets `-- `.
    pub header: String,
}

impl Codegen for LuauCodegen {
    fn render(
        &self,
        module: &str,
        entries: &[(String, AssetRef)],
        existing: &BTreeMap<String, u64>,
    ) -> Result<String> {
        let keyed = keyed(module, entries, existing, |path| self.key(path))?;
        let local = keyed.values().any(AssetRef::is_local);
        let name = identifier(module);
        let mut out = String::new();
        if local {
            out.push_str(LOCAL_MARKER);
            out.push('\n');
        }
        for line in self.header.lines() {
            out.push_str(&format!("-- {line}\n").replace("-- \n", "--\n"));
        }
        out.push_str(&format!("local {name} = {{\n"));
        match self.style {
            Style::Flat => {
                for (k, asset) in &keyed {
                    out.push_str(&format!(
                        "\t[{}] = {},{}\n",
                        quote(k),
                        quote(&asset.value()),
                        local_note(asset)
                    ));
                }
            }
            Style::Nested => {
                let mut root = Node::default();
                for (path, asset) in &keyed {
                    root.insert(path, asset.clone())
                        .map_err(|e| anyhow::anyhow!("module `{module}`: {e}"))?;
                }
                root.write(&mut out, 1);
            }
        }
        out.push_str(&format!("}}\n\nreturn {name}\n"));
        Ok(out)
    }
}

impl LuauCodegen {
    fn key(&self, path: &str) -> String {
        key(path, self.strip_extensions)
    }
}

/// The key a module shows for a file at `path`, its extension stripped or
/// not.
pub fn key(path: &str, strip_extensions: bool) -> String {
    if !strip_extensions {
        return path.to_string();
    }
    match path.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/{}", strip(file)),
        None => strip(path).to_string(),
    }
}

/// Every key of a module with its value: the files' keys from `key`, the
/// existing ids' as given. Two of one key is an error naming both origins.
fn keyed(
    module: &str,
    entries: &[(String, AssetRef)],
    existing: &BTreeMap<String, u64>,
    key: impl Fn(&str) -> String,
) -> Result<BTreeMap<String, AssetRef>> {
    let mut out = BTreeMap::new();
    let mut origin: BTreeMap<String, String> = BTreeMap::new();
    for (path, asset) in entries {
        let k = key(path);
        if let Some(first) = origin.insert(k.clone(), format!("the file `{path}`")) {
            bail!("module `{module}`: `{k}` is given by {first} and by the file `{path}`");
        }
        out.insert(k, asset.clone());
    }
    for (k, id) in existing {
        if let Some(first) = origin.get(k) {
            bail!("module `{module}`: `{k}` is given by {first} and by the existing id {id}");
        }
        out.insert(k.clone(), AssetRef::Cloud(*id));
    }
    Ok(out)
}

fn strip(file: &str) -> &str {
    match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file,
    }
}

fn local_note(asset: &AssetRef) -> &'static str {
    if asset.is_local() {
        " -- local"
    } else {
        ""
    }
}

#[derive(Debug, Default)]
struct Node {
    leaves: BTreeMap<String, AssetRef>,
    dirs: BTreeMap<String, Node>,
}

impl Node {
    fn insert(&mut self, path: &str, asset: AssetRef) -> Result<()> {
        match path.split_once('/') {
            None => {
                if self.dirs.contains_key(path) {
                    bail!("`{path}` is both a file and a folder");
                }
                if self.leaves.insert(path.to_string(), asset).is_some() {
                    bail!("two files map to `{path}`");
                }
                Ok(())
            }
            Some((dir, rest)) => {
                if self.leaves.contains_key(dir) {
                    bail!("`{dir}` is both a file and a folder");
                }
                self.dirs
                    .entry(dir.to_string())
                    .or_default()
                    .insert(rest, asset)
            }
        }
    }

    fn write(&self, out: &mut String, depth: usize) {
        let indent = "\t".repeat(depth);
        let mut keys: Vec<&String> = self.leaves.keys().chain(self.dirs.keys()).collect();
        keys.sort();
        for k in keys {
            if let Some(asset) = self.leaves.get(k) {
                out.push_str(&format!(
                    "{indent}{} = {},{}\n",
                    table_key(k),
                    quote(&asset.value()),
                    local_note(asset)
                ));
            } else if let Some(dir) = self.dirs.get(k) {
                out.push_str(&format!("{indent}{} = {{\n", table_key(k)));
                dir.write(out, depth + 1);
                out.push_str(&format!("{indent}}},\n"));
            }
        }
    }
}

const KEYWORDS: &[&str] = &[
    "and", "break", "continue", "do", "else", "elseif", "end", "export", "false", "for",
    "function", "if", "in", "local", "nil", "not", "or", "repeat", "return", "then", "true",
    "type", "typeof", "until", "while",
];

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !KEYWORDS.contains(&text)
}

fn table_key(text: &str) -> String {
    if is_identifier(text) {
        text.to_string()
    } else {
        format!("[{}]", quote(text))
    }
}

fn identifier(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if is_identifier(&cleaned) {
        cleaned
    } else {
        format!("_{cleaned}")
    }
}

fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Where local ids are looked up: the content folder and the project name.
#[derive(Debug, Clone)]
pub struct LocalIds {
    pub content: std::path::PathBuf,
    pub project: String,
}

/// The entries of one input's module, and the files that have no id yet.
#[derive(Debug, Clone, Default)]
pub struct Resolved {
    pub entries: Vec<(String, AssetRef)>,
    /// The input's ids that exist already, keyed as the module shows them.
    pub existing: BTreeMap<String, u64>,
    /// Paths with no id in the lock (and no local copy, under `local`).
    pub missing: Vec<String>,
}

/// Map every file of `input` to its id: the lock's under `label`, else, when
/// `local` is given, the copy in the content folder. Paths are relative to
/// the folder the input's pattern starts at.
pub fn resolve(
    project: &crate::plan::Project,
    input: &crate::plan::InputSpec,
    lock: &crate::lock::Lock,
    label: &str,
    local: Option<&LocalIds>,
) -> Result<Resolved> {
    let base = input.pattern.base();
    let mut out = Resolved {
        existing: input.existing.clone(),
        ..Resolved::default()
    };
    for file in project.files(input)? {
        let bytes = std::fs::read(&file.abs)?;
        let hash = rbx_core::image::hash_bytes(&bytes);
        let key = relative_to(&file.rel, &base);
        // The cloud id only when it was uploaded with this input's recipe.
        let cloud = lock
            .get(label, &hash)
            .filter(|e| e.recipe() == input.recipe)
            .map(|e| AssetRef::Cloud(e.id));
        let asset = cloud.or_else(|| {
            local.and_then(|l| {
                crate::local::find(&l.content, &l.project, &hash)
                    .map(|name| AssetRef::Local(crate::local::local_id(&l.project, &name)))
            })
        });
        match asset {
            Some(asset) => out.entries.push((key, asset)),
            None => out.missing.push(file.rel),
        }
    }
    Ok(out)
}

/// `rel` relative to the folder an input's pattern starts at.
fn relative_to(rel: &str, base: &str) -> String {
    match rel.strip_prefix(base) {
        Some(rest) if !base.is_empty() => rest.trim_start_matches('/').to_string(),
        _ => rel.to_string(),
    }
}

/// The key each file of `input` gets in its module, with the file's path:
/// what an existing id must not repeat.
pub fn file_keys(
    project: &crate::plan::Project,
    input: &crate::plan::InputSpec,
    strip_extensions: bool,
) -> Result<BTreeMap<String, String>> {
    let base = input.pattern.base();
    Ok(project
        .files(input)?
        .into_iter()
        .map(|file| {
            (
                key(&relative_to(&file.rel, &base), strip_extensions),
                file.rel,
            )
        })
        .collect())
}

/// Whether a generated text holds a local id.
pub fn holds_local_ids(text: &str) -> bool {
    text.starts_with(LOCAL_MARKER) || text.contains(crate::local::LOCAL_PREFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<(String, AssetRef)> {
        vec![
            ("moon/full moon.png".into(), AssetRef::Cloud(2)),
            ("sun.png".into(), AssetRef::Cloud(1)),
            ("moon/new.png".into(), AssetRef::Cloud(3)),
        ]
    }

    #[test]
    fn nested_sorts_and_quotes_what_is_not_an_identifier() {
        let text = LuauCodegen {
            style: Style::Nested,
            strip_extensions: true,
            header: String::new(),
        }
        .render("SkyAssets", &entries(), &BTreeMap::new())
        .unwrap();
        assert!(text.contains("local SkyAssets = {\n\tmoon = {\n\t\t[\"full moon\"] = \"rbxassetid://2\",\n\t\tnew = \"rbxassetid://3\",\n\t},\n\tsun = \"rbxassetid://1\",\n}"), "{text}");
        assert!(text.ends_with("return SkyAssets\n"));
        assert!(!holds_local_ids(&text));
    }

    #[test]
    fn flat_keys_are_paths() {
        let text = LuauCodegen {
            style: Style::Flat,
            strip_extensions: false,
            header: String::new(),
        }
        .render("Sky", &entries(), &BTreeMap::new())
        .unwrap();
        assert!(
            text.contains("\t[\"moon/new.png\"] = \"rbxassetid://3\",\n"),
            "{text}"
        );
    }

    #[test]
    fn a_file_and_a_folder_of_one_name_is_an_error() {
        let clash = vec![
            ("a.png".into(), AssetRef::Cloud(1)),
            ("a/b.png".into(), AssetRef::Cloud(2)),
        ];
        let codegen = LuauCodegen {
            style: Style::Nested,
            strip_extensions: true,
            header: String::new(),
        };
        assert!(codegen.render("M", &clash, &BTreeMap::new()).is_err());
    }

    /// Existing ids join the files' keys as given, in either style.
    #[test]
    fn existing_ids_are_keys_of_their_own() {
        let existing = BTreeMap::from([("sfx/click".to_string(), 7), ("moon/old".to_string(), 8)]);
        let nested = LuauCodegen {
            style: Style::Nested,
            strip_extensions: true,
            header: String::new(),
        }
        .render("Sky", &entries(), &existing)
        .unwrap();
        assert!(
            nested.contains(
                "\tmoon = {\n\t\t[\"full moon\"] = \"rbxassetid://2\",\n\t\tnew = \
                 \"rbxassetid://3\",\n\t\told = \"rbxassetid://8\",\n\t},"
            ),
            "{nested}"
        );
        assert!(
            nested.contains("\tsfx = {\n\t\tclick = \"rbxassetid://7\",\n\t},"),
            "{nested}"
        );
        let flat = LuauCodegen {
            style: Style::Flat,
            strip_extensions: false,
            header: String::new(),
        }
        .render("Sky", &entries(), &existing)
        .unwrap();
        assert!(
            flat.contains("\t[\"sfx/click\"] = \"rbxassetid://7\",\n"),
            "{flat}"
        );
        assert!(
            flat.contains("\t[\"moon/new.png\"] = \"rbxassetid://3\",\n"),
            "{flat}"
        );
    }

    /// A key given by a file and by an existing id names both.
    #[test]
    fn a_key_both_existing_and_a_file_is_an_error_naming_both() {
        let existing = BTreeMap::from([("moon/new".to_string(), 9)]);
        let err = LuauCodegen {
            style: Style::Nested,
            strip_extensions: true,
            header: String::new(),
        }
        .render("Sky", &entries(), &existing)
        .unwrap_err()
        .to_string();
        assert!(err.contains("`moon/new.png`"), "{err}");
        assert!(err.contains("existing id 9"), "{err}");
    }

    #[test]
    fn local_ids_are_marked_twice() {
        let text = LuauCodegen {
            style: Style::Nested,
            strip_extensions: true,
            header: String::new(),
        }
        .render(
            "M",
            &[(
                "a.png".into(),
                AssetRef::Local("rbxasset://.rbx-assets-game/h.png".into()),
            )],
            &BTreeMap::new(),
        )
        .unwrap();
        assert!(text.starts_with(LOCAL_MARKER));
        assert!(text.contains("-- local\n"));
        assert!(holds_local_ids(&text));
    }
}
