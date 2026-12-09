//! Images: PNG and JPEG, under 8000x8000 and 20 MB, with optional alpha
//! bleed.
//!
//! BMP and TGA, which Roblox also takes, are not listed: the dimension check
//! decodes the header with `rbx_core::image`, which is built without those two
//! formats.

use anyhow::{bail, Context, Result};

use super::{
    check_extension_and_size, refuse_foreign_options, AssetKind, KindSpec, Prepared, Recipe,
};

/// The largest side Roblox takes, in pixels.
pub const MAX_SIDE: u32 = 8000;

static SPEC: KindSpec = KindSpec {
    name: "image",
    extensions: &[
        ("png", "image/png"),
        ("jpg", "image/jpeg"),
        ("jpeg", "image/jpeg"),
    ],
    asset_type: "Image",
    max_bytes: 20_000_000,
    recipe_options: &["bleed"],
    local: true,
};

#[derive(Debug, Clone, Copy)]
pub struct Image;

impl AssetKind for Image {
    fn spec(&self) -> &KindSpec {
        &SPEC
    }

    /// `bleed` must be said. asphalt bled by default, and a default nobody
    /// wrote is the silent behaviour this tool does not have.
    fn check_recipe(&self, recipe: &Recipe) -> Result<()> {
        refuse_foreign_options(&SPEC, recipe)?;
        if recipe.bleed.is_none() {
            bail!("image inputs must set the `bleed` option, to true or false");
        }
        Ok(())
    }

    fn check(&self, extension: &str, bytes: &[u8]) -> Result<()> {
        check_extension_and_size(&SPEC, extension, bytes.len())?;
        let (width, height) =
            rbx_core::image::dimensions(bytes).context("reading the image's size")?;
        if width > MAX_SIDE || height > MAX_SIDE {
            bail!("{width}x{height} is over the {MAX_SIDE}x{MAX_SIDE} Roblox takes");
        }
        Ok(())
    }

    /// Bled images are re-encoded as PNG; the others go as they are.
    fn prepare(&self, extension: &str, bytes: &[u8], recipe: &Recipe) -> Result<Prepared> {
        if recipe.bleed == Some(true) {
            return Ok(Prepared {
                bytes: rbx_core::image::process_bytes(bytes, true)?,
                mime: "image/png",
                extension: "png",
            });
        }
        let mime = SPEC
            .mime(extension)
            .with_context(|| format!("`.{extension}` is not an image this tool uploads"))?;
        Ok(Prepared {
            bytes: bytes.to_vec(),
            mime,
            extension: if mime == "image/png" { "png" } else { "jpg" },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
        let img = ::image::RgbaImage::from_pixel(width, height, ::image::Rgba([255, 0, 0, 255]));
        let mut out = Vec::new();
        ::image::DynamicImage::ImageRgba8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut out),
                ::image::ImageFormat::Png,
            )
            .unwrap();
        out
    }

    #[test]
    fn bleed_must_be_said() {
        assert!(Image.check_recipe(&Recipe::default()).is_err());
        assert!(Image.check_recipe(&Recipe { bleed: Some(false) }).is_ok());
    }

    #[test]
    fn a_small_png_passes_and_a_sound_extension_does_not() {
        let bytes = png(4, 4);
        assert!(Image.check("png", &bytes).is_ok());
        assert!(Image.check("PNG", &bytes).is_ok());
        assert!(Image.check("wav", &bytes).is_err());
    }

    #[test]
    fn a_file_that_is_not_an_image_is_refused() {
        assert!(Image.check("png", b"not an image").is_err());
    }

    #[test]
    fn without_bleed_the_bytes_go_as_they_are() {
        let bytes = png(2, 2);
        let prepared = Image
            .prepare("png", &bytes, &Recipe { bleed: Some(false) })
            .unwrap();
        assert_eq!(prepared.bytes, bytes);
        assert_eq!(prepared.mime, "image/png");
    }

    #[test]
    fn with_bleed_the_bytes_are_a_png() {
        let bytes = png(2, 2);
        let prepared = Image
            .prepare("png", &bytes, &Recipe { bleed: Some(true) })
            .unwrap();
        assert!(prepared.bytes.starts_with(b"\x89PNG"));
    }
}
