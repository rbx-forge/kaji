//! Asset kinds: one module per kind, all behind [`AssetKind`].
//!
//! A kind owns what is specific to it and nothing else: which extensions it
//! takes, which Roblox `assetType` it uploads as, its size limits, the recipe
//! options it accepts, and the preparation those options ask for (alpha bleed
//! for images). The planner and the engine only ever see the trait, so adding
//! a kind is one module and one line in [`Kinds::builtin`]; nothing else
//! changes.
//!
//! The kind of a file is never guessed from its extension: it comes from the
//! input it belongs to. The extension is only checked against the kind's list,
//! so a `.wav` in an image folder is an error rather than a silent sound.

mod audio;
mod image;
mod mesh;
mod model;

use std::collections::BTreeMap;
use std::fmt;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

pub use audio::Audio;
pub use image::Image;
pub use mesh::Mesh;
pub use model::Model;

/// Model files for tests elsewhere in the crate.
#[cfg(test)]
pub(crate) use model::tests as model_files;

/// The static facts about a kind, plain data so a plan can print them.
#[derive(Debug, Clone, Serialize)]
pub struct KindSpec {
    /// The name inputs use in `kind = "..."`.
    pub name: &'static str,
    /// Accepted extensions, lowercase, without the dot, each with its MIME.
    pub extensions: &'static [(&'static str, &'static str)],
    /// Roblox's `assetType`.
    pub asset_type: &'static str,
    /// The largest file Roblox takes for this kind, in bytes. The plan
    /// applies it to the prepared bytes of an upload; a local copy is not
    /// sent to Roblox, so has no such limit.
    pub max_bytes: u64,
    /// Recipe options this kind accepts. An option set on an input of a kind
    /// that does not list it is refused.
    pub recipe_options: &'static [&'static str],
    /// Whether a file of this kind can be used in Studio from the local
    /// content folder (`rbxasset://`).
    pub local: bool,
}

impl KindSpec {
    /// The MIME for `extension`, `None` when the kind does not take it.
    pub fn mime(&self, extension: &str) -> Option<&'static str> {
        let extension = extension.to_ascii_lowercase();
        self.extensions
            .iter()
            .find(|(ext, _)| *ext == extension)
            .map(|(_, mime)| *mime)
    }
}

/// How a file is turned into what is uploaded. Recorded in each lock entry,
/// so a change of recipe is seen and planned as an upload even though the
/// content key (the hash of the source bytes) did not move.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Recipe {
    /// Images: alpha bleed before upload. `None` for kinds without the option.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bleed: Option<bool>,
}

impl Recipe {
    /// The options this recipe sets, by name, for checking against a kind.
    pub fn options(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.bleed.is_some() {
            out.push("bleed");
        }
        out
    }
}

impl fmt::Display for Recipe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.bleed {
            Some(true) => f.write_str("bleed"),
            Some(false) => f.write_str("no bleed"),
            None => f.write_str("as is"),
        }
    }
}

/// What goes on the wire for one file.
#[derive(Clone, PartialEq, Eq)]
pub struct Prepared {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    /// Extension of the prepared bytes (a bled JPEG is uploaded as PNG).
    pub extension: &'static str,
}

impl fmt::Debug for Prepared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Prepared")
            .field("bytes", &self.bytes.len())
            .field("mime", &self.mime)
            .finish()
    }
}

/// One kind of asset.
pub trait AssetKind: Send + Sync {
    fn spec(&self) -> &KindSpec;

    /// Refuse a recipe this kind cannot honour, or one missing an option the
    /// kind requires (images require `bleed` to be said).
    fn check_recipe(&self, recipe: &Recipe) -> Result<()>;

    /// Refuse a file this kind cannot take, whatever the target: its
    /// extension, format or dimensions. The size limit is not checked here:
    /// the plan applies [`KindSpec::max_bytes`] to what an upload sends.
    fn check(&self, extension: &str, bytes: &[u8]) -> Result<()>;

    /// Refuse a file this kind cannot take, by reading its content: run only
    /// for a file the plan will send or copy, after [`check`](Self::check),
    /// so a costly read (a whole model decoded) is not paid on every plan for
    /// files the lock already holds. Nothing by default.
    fn check_content(&self, _extension: &str, _bytes: &[u8]) -> Result<()> {
        Ok(())
    }

    /// The bytes to upload, from the source bytes and the recipe.
    fn prepare(&self, extension: &str, bytes: &[u8], recipe: &Recipe) -> Result<Prepared>;
}

/// The registered kinds, looked up by name.
pub struct Kinds {
    by_name: BTreeMap<&'static str, Box<dyn AssetKind>>,
}

impl fmt::Debug for Kinds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.by_name.keys()).finish()
    }
}

impl Kinds {
    /// The kinds this crate ships: `image`, `audio`, `model` and `mesh`.
    pub fn builtin() -> Self {
        let mut kinds = Self::empty();
        kinds.register(Box::new(Image));
        kinds.register(Box::new(Audio));
        kinds.register(Box::new(Model));
        kinds.register(Box::new(Mesh));
        kinds
    }

    pub fn empty() -> Self {
        Self {
            by_name: BTreeMap::new(),
        }
    }

    /// Add a kind. A later kind with the same name replaces the earlier one,
    /// so a caller can swap a built-in for its own.
    pub fn register(&mut self, kind: Box<dyn AssetKind>) {
        self.by_name.insert(kind.spec().name, kind);
    }

    pub fn get(&self, name: &str) -> Result<&dyn AssetKind> {
        match self.by_name.get(name) {
            Some(kind) => Ok(kind.as_ref()),
            None => bail!(
                "unknown asset kind `{name}`; known kinds: {}",
                self.names().join(", ")
            ),
        }
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.by_name.keys().copied().collect()
    }

    pub fn specs(&self) -> Vec<&KindSpec> {
        self.by_name.values().map(|k| k.spec()).collect()
    }
}

/// For any kind, built in or not: refuse a recipe option the kind does not
/// list.
pub fn refuse_foreign_options(spec: &KindSpec, recipe: &Recipe) -> Result<()> {
    for option in recipe.options() {
        if !spec.recipe_options.contains(&option) {
            bail!("`{option}` does not apply to {} files", spec.name);
        }
    }
    Ok(())
}

/// For any kind, built in or not: the extension.
pub fn check_extension(spec: &KindSpec, extension: &str) -> Result<()> {
    if spec.mime(extension).is_none() {
        let known: Vec<&str> = spec.extensions.iter().map(|(e, _)| *e).collect();
        bail!(
            "`.{extension}` is not a {} file this tool uploads ({})",
            spec.name,
            known.join(", ")
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_kinds_are_image_audio_model_and_mesh() {
        assert_eq!(
            Kinds::builtin().names(),
            ["audio", "image", "mesh", "model"]
        );
    }

    #[test]
    fn an_unknown_kind_lists_the_known_ones() {
        let error = Kinds::builtin().get("video").err().unwrap().to_string();
        assert!(error.contains("audio, image, mesh, model"), "{error}");
    }

    /// A kind added by a caller is used like a built-in: the registry is the
    /// only thing that knows the list.
    #[test]
    fn a_kind_can_be_added_without_touching_the_rest() {
        struct Text;
        static SPEC: KindSpec = KindSpec {
            name: "text",
            extensions: &[("txt", "text/plain")],
            asset_type: "Text",
            max_bytes: 10,
            recipe_options: &[],
            local: false,
        };
        impl AssetKind for Text {
            fn spec(&self) -> &KindSpec {
                &SPEC
            }
            fn check_recipe(&self, recipe: &Recipe) -> Result<()> {
                refuse_foreign_options(&SPEC, recipe)
            }
            fn check(&self, extension: &str, _: &[u8]) -> Result<()> {
                check_extension(&SPEC, extension)
            }
            fn prepare(&self, _: &str, bytes: &[u8], _: &Recipe) -> Result<Prepared> {
                Ok(Prepared {
                    bytes: bytes.to_vec(),
                    mime: "text/plain",
                    extension: "txt",
                })
            }
        }
        let mut kinds = Kinds::builtin();
        kinds.register(Box::new(Text));
        let text = kinds.get("text").unwrap();
        assert!(text.check("txt", b"hello").is_ok());
        assert!(text.check("md", b"hello").is_err());
        assert!(text.check_recipe(&Recipe { bleed: Some(true) }).is_err());
    }
}
