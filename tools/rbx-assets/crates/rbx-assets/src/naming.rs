//! The display name and description every uploaded asset gets.
//!
//! The built-in is one constant per kind, set to the same neutral text by
//! `init`: a moderation notice cites only the asset id, and a file name would
//! tell it which pack or mod the art came from. The trait exists so another
//! policy (a hash suffix, per-asset names) is a new type, not an edit to the
//! engine.

use std::collections::BTreeMap;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// The longest description this tool sends. Roblox's asset API documents no
/// limit.
pub const MAX_DESCRIPTION: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Names {
    pub display_name: String,
    pub description: String,
}

impl Names {
    pub fn new(display_name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            display_name: display_name.into(),
            description: description.into(),
        }
    }

    /// Refuse what Roblox would refuse, before anything is sent. Roblox
    /// answers 400 to its own brand in some names, so the brand is refused in
    /// both fields, as `rbx` is.
    pub fn check(&self) -> Result<()> {
        if self.display_name.trim().is_empty() {
            bail!("the display name is empty");
        }
        if self.description.chars().count() > MAX_DESCRIPTION {
            bail!("the description is over {MAX_DESCRIPTION} characters");
        }
        for text in [&self.display_name, &self.description] {
            let lower = text.to_lowercase();
            if lower.contains("roblox") || lower.contains("rbx") {
                bail!(
                    "`{text}` names the platform; Roblox refuses its own brand in API key \
                     names, so it is kept out of asset names too: use a neutral word such as \
                     `Image`"
                );
            }
        }
        Ok(())
    }
}

/// What an asset is called, from what it is.
pub trait Naming: Send + Sync {
    /// The names for an asset of `kind`. `hash` is the content key, for a
    /// policy that wants it; the built-in ignores it.
    fn names(&self, kind: &str, hash: &str) -> Result<Names>;
}

/// One constant per kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstantNaming {
    pub by_kind: BTreeMap<String, Names>,
}

impl ConstantNaming {
    pub fn new(by_kind: BTreeMap<String, Names>) -> Result<Self> {
        for names in by_kind.values() {
            names.check()?;
        }
        Ok(Self { by_kind })
    }
}

impl Naming for ConstantNaming {
    fn names(&self, kind: &str, _hash: &str) -> Result<Names> {
        match self.by_kind.get(kind) {
            Some(names) => Ok(names.clone()),
            None => bail!("no names are set for {kind} assets"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brand_is_refused() {
        assert!(Names::new("Roblox art", "x").check().is_err());
        assert!(Names::new("Image", "made with rbx").check().is_err());
        assert!(Names::new("Image", "Image").check().is_ok());
    }

    #[test]
    fn a_kind_without_names_is_an_error_not_a_default() {
        let naming = ConstantNaming::new(BTreeMap::from([(
            "image".to_string(),
            Names::new("Image", "Image"),
        )]))
        .unwrap();
        assert_eq!(naming.names("image", "h").unwrap().display_name, "Image");
        assert!(naming.names("audio", "h").is_err());
    }
}
