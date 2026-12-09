//! Models: `.rbxm`, `.rbxmx`, `.fbx`, `.gltf` and `.glb`, up to 20 MB, sent
//! as they are, as a Roblox `Model`.
//!
//! The extensions and content types are the ones Open Cloud documents for
//! `Model` (and the ones asphalt sends): `model/x-rbxm` for both Roblox
//! formats, `model/fbx`, `model/gltf+json` and `model/gltf-binary`. Roblox
//! imports a 3D file as a `Model` holding `MeshPart`s, and stores every model
//! made this way as a package.
//!
//! Before a file is sent, what can be read cheaply is read:
//!
//! - A Roblox model file must decode and hold at least one instance. One
//!   whose first top-level instance is a `KeyframeSequence` or a
//!   `CurveAnimation` is an animation: asphalt uploads those as `Animation`
//!   assets, and this tool, which has no animation kind, refuses them rather
//!   than send an animation as a `Model`.
//! - A glTF file must hold its buffers and images (`data:` URIs, or the
//!   binary chunk of a `.glb`): only the one file is sent, and the content
//!   hash covers only its bytes, so a file beside it would be neither
//!   uploaded nor noticed when it changes.
//! - FBX goes as it is: Roblox's importer is the only reader that counts.
//!
//! Models have no local use: Studio loads a model by asset id, not from its
//! content folder, so [`KindSpec::local`] is off and a local run keeps the
//! cloud id of a model uploaded before.

use anyhow::{bail, Context, Result};
use serde_json::Value;

use super::{check_extension, refuse_foreign_options, AssetKind, KindSpec, Prepared, Recipe};

static SPEC: KindSpec = KindSpec {
    name: "model",
    extensions: &[
        ("rbxm", "model/x-rbxm"),
        ("rbxmx", "model/x-rbxm"),
        ("fbx", "model/fbx"),
        ("gltf", "model/gltf+json"),
        ("glb", "model/gltf-binary"),
    ],
    asset_type: "Model",
    max_bytes: 20_000_000,
    recipe_options: &[],
    local: false,
};

/// Top-level classes that make a Roblox model file an animation.
const ANIMATION_CLASSES: &[&str] = &["KeyframeSequence", "CurveAnimation"];

#[derive(Debug, Clone, Copy)]
pub struct Model;

impl AssetKind for Model {
    fn spec(&self) -> &KindSpec {
        &SPEC
    }

    fn check_recipe(&self, recipe: &Recipe) -> Result<()> {
        refuse_foreign_options(&SPEC, recipe)
    }

    fn check(&self, extension: &str, bytes: &[u8]) -> Result<()> {
        check_extension(&SPEC, extension)?;
        match extension.to_ascii_lowercase().as_str() {
            "rbxm" => check_roblox(
                rbx_binary::from_reader(bytes).context("reading the binary Roblox model")?,
            ),
            "rbxmx" => check_roblox(
                rbx_xml::from_reader_default(bytes).context("reading the XML Roblox model")?,
            ),
            "gltf" => {
                check_gltf(&serde_json::from_slice(bytes).context("reading the glTF file's JSON")?)
            }
            "glb" => check_gltf(&glb_json(bytes)?),
            _ => Ok(()),
        }
    }

    fn prepare(&self, extension: &str, bytes: &[u8], _recipe: &Recipe) -> Result<Prepared> {
        let extension = extension.to_ascii_lowercase();
        let (ext, mime) = SPEC
            .extensions
            .iter()
            .find(|(ext, _)| *ext == extension)
            .copied()
            .ok_or_else(|| anyhow::anyhow!("`.{extension}` is not a model this tool uploads"))?;
        Ok(Prepared {
            bytes: bytes.to_vec(),
            mime,
            extension: ext,
        })
    }
}

fn check_roblox(dom: rbx_dom_weak::WeakDom) -> Result<()> {
    let Some(&first) = dom.root().children().first() else {
        bail!("the model file holds no instance");
    };
    let class = dom
        .get_by_ref(first)
        .map(|instance| instance.class.as_str().to_string())
        .unwrap_or_default();
    if ANIMATION_CLASSES.contains(&class.as_str()) {
        bail!(
            "its first top-level instance is a {class}: an animation, which Roblox takes as an \
             Animation asset, not a Model, and this tool does not upload animations"
        );
    }
    Ok(())
}

/// The JSON chunk of a binary glTF: a 12-byte header (`glTF`, version,
/// length), then the first chunk (length, `JSON`, data).
fn glb_json(bytes: &[u8]) -> Result<Value> {
    let u32_at = |at: usize| -> Option<u32> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if bytes.get(..4) != Some(b"glTF") {
        bail!("not a binary glTF file: it does not start with `glTF`");
    }
    let length = u32_at(12).context("the binary glTF file ends before its first chunk")? as usize;
    if bytes.get(16..20) != Some(b"JSON") {
        bail!("the binary glTF file's first chunk is not its JSON");
    }
    let json = bytes
        .get(20..20 + length)
        .context("the binary glTF file ends inside its JSON chunk")?;
    serde_json::from_slice(json).context("reading the binary glTF file's JSON")
}

/// Refuse a glTF whose buffers or images live in other files.
fn check_gltf(json: &Value) -> Result<()> {
    for list in ["buffers", "images"] {
        let entries = json.get(list).and_then(Value::as_array);
        for entry in entries.into_iter().flatten() {
            if let Some(uri) = entry.get("uri").and_then(Value::as_str) {
                if !uri.starts_with("data:") {
                    bail!(
                        "it refers to `{uri}` outside the file, which would not be sent: embed \
                         its buffers and images, or export a .glb"
                    );
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A model file of one `class` holding one Part, in XML.
    pub(crate) fn rbxmx(class: &str) -> Vec<u8> {
        format!(
            r#"<roblox version="4">
  <Item class="{class}" referent="RBX0">
    <Properties><string name="Name">Thing</string></Properties>
    <Item class="Part" referent="RBX1">
      <Properties><string name="Name">Part</string></Properties>
    </Item>
  </Item>
</roblox>"#
        )
        .into_bytes()
    }

    /// The same, in the binary format.
    pub(crate) fn rbxm(class: &str) -> Vec<u8> {
        let dom = rbx_xml::from_reader_default(rbxmx(class).as_slice()).unwrap();
        let mut out = Vec::new();
        rbx_binary::to_writer(&mut out, &dom, dom.root().children()).unwrap();
        out
    }

    fn glb(json: &str) -> Vec<u8> {
        let mut json = json.as_bytes().to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut out = b"glTF".to_vec();
        out.extend(2u32.to_le_bytes());
        out.extend((20 + json.len() as u32).to_le_bytes());
        out.extend((json.len() as u32).to_le_bytes());
        out.extend(b"JSON");
        out.extend(json);
        out
    }

    #[test]
    fn bleed_is_refused_on_models() {
        assert!(Model.check_recipe(&Recipe { bleed: Some(true) }).is_err());
        assert!(Model.check_recipe(&Recipe::default()).is_ok());
    }

    #[test]
    fn both_roblox_formats_go_as_x_rbxm() {
        for (ext, bytes) in [("rbxm", rbxm("Model")), ("rbxmx", rbxmx("Model"))] {
            Model.check(ext, &bytes).unwrap();
            let prepared = Model.prepare(ext, &bytes, &Recipe::default()).unwrap();
            assert_eq!(prepared.mime, "model/x-rbxm");
            assert_eq!(prepared.extension, ext);
            assert_eq!(prepared.bytes, bytes);
        }
        assert!(rbxm("Model").starts_with(b"<roblox!"));
    }

    #[test]
    fn each_3d_format_gets_its_content_type() {
        for (ext, mime) in [
            ("fbx", "model/fbx"),
            ("gltf", "model/gltf+json"),
            ("GLB", "model/gltf-binary"),
        ] {
            let prepared = Model.prepare(ext, b"x", &Recipe::default()).unwrap();
            assert_eq!(prepared.mime, mime);
        }
        assert!(Model.check("png", b"x").is_err());
    }

    #[test]
    fn an_animation_is_refused() {
        for class in ANIMATION_CLASSES {
            let error = format!("{:#}", Model.check("rbxm", &rbxm(class)).unwrap_err());
            assert!(error.contains("Animation asset"), "{error}");
            assert!(Model.check("rbxmx", &rbxmx(class)).is_err());
        }
    }

    #[test]
    fn an_unreadable_or_empty_roblox_file_is_refused() {
        assert!(Model.check("rbxm", b"not a model").is_err());
        let empty = b"<roblox version=\"4\"></roblox>";
        let error = format!("{:#}", Model.check("rbxmx", empty).unwrap_err());
        assert!(error.contains("no instance"), "{error}");
    }

    #[test]
    fn a_gltf_must_hold_its_buffers_and_images() {
        let embedded = r#"{"buffers":[{"uri":"data:application/octet-stream;base64,AAAA"}]}"#;
        assert!(Model.check("gltf", embedded.as_bytes()).is_ok());
        let external = r#"{"buffers":[{"uri":"mesh.bin"}]}"#;
        let error = format!(
            "{:#}",
            Model.check("gltf", external.as_bytes()).unwrap_err()
        );
        assert!(error.contains("mesh.bin"), "{error}");
        assert!(Model.check("gltf", b"{not json").is_err());

        assert!(Model.check("glb", &glb(r#"{"buffers":[{}]}"#)).is_ok());
        assert!(Model
            .check("glb", &glb(r#"{"images":[{"uri":"skin.png"}]}"#))
            .is_err());
        assert!(Model.check("glb", b"glTF").is_err());
        assert!(Model.check("glb", b"not a glb at all").is_err());
    }

    #[test]
    fn fbx_goes_as_it_is() {
        assert!(Model.check("fbx", b"Kaydara FBX Binary  \0").is_ok());
    }
}
