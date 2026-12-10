//! Audio: MP3, OGG, WAV and FLAC, up to 20 MB, sent as they are.
//!
//! Two limits Roblox enforces are not checked here, and are left to Roblox's
//! own refusal, which costs no moderation strike: the 7 minutes of length
//! (reading it needs a decoder per format) and the upload quota over 30 days
//! (2,000 for an ID-verified account, 100 otherwise, per Roblox's audio guide;
//! its Open Cloud assets page still lists the older 100 and 10), which no API
//! reports. The plan
//! counts the audio uploads it holds so the quota can be weighed before
//! sending.

use anyhow::Result;

use super::{check_extension, refuse_foreign_options, AssetKind, KindSpec, Prepared, Recipe};

static SPEC: KindSpec = KindSpec {
    name: "audio",
    extensions: &[
        ("mp3", "audio/mpeg"),
        ("ogg", "audio/ogg"),
        ("wav", "audio/wav"),
        ("flac", "audio/flac"),
    ],
    asset_type: "Audio",
    max_bytes: 20_000_000,
    recipe_options: &[],
    local: true,
};

#[derive(Debug, Clone, Copy)]
pub struct Audio;

impl AssetKind for Audio {
    fn spec(&self) -> &KindSpec {
        &SPEC
    }

    fn check_recipe(&self, recipe: &Recipe) -> Result<()> {
        refuse_foreign_options(&SPEC, recipe)
    }

    fn check(&self, extension: &str, _: &[u8]) -> Result<()> {
        check_extension(&SPEC, extension)
    }

    fn prepare(&self, extension: &str, bytes: &[u8], _recipe: &Recipe) -> Result<Prepared> {
        let extension = extension.to_ascii_lowercase();
        let (ext, mime) = SPEC
            .extensions
            .iter()
            .find(|(ext, _)| *ext == extension)
            .copied()
            .ok_or_else(|| anyhow::anyhow!("`.{extension}` is not audio this tool uploads"))?;
        Ok(Prepared {
            bytes: bytes.to_vec(),
            mime,
            extension: ext,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bleed_is_refused_on_audio() {
        assert!(Audio.check_recipe(&Recipe { bleed: Some(false) }).is_err());
        assert!(Audio.check_recipe(&Recipe::default()).is_ok());
    }

    #[test]
    fn each_extension_gets_its_mime() {
        let prepared = Audio.prepare("OGG", b"OggS", &Recipe::default()).unwrap();
        assert_eq!(prepared.mime, "audio/ogg");
        assert_eq!(prepared.bytes, b"OggS");
        assert!(Audio.check("png", b"x").is_err());
    }
}
