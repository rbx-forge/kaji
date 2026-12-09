//! Models: `.rbxm`, `.rbxmx`, `.fbx`, `.gltf` and `.glb`, up to 20 MB, sent
//! as they are, as a Roblox `Model`.
//!
//! The extensions and content types are the ones Open Cloud documents for
//! `Model` (and the ones asphalt sends): `model/x-rbxm` for both Roblox
//! formats, `model/fbx`, `model/gltf+json` and `model/gltf-binary`. Roblox
//! imports a 3D file as a `Model` holding `MeshPart`s, and stores every model
//! made this way as a package.
//!
//! Before a file is sent (and only then: [`AssetKind::check_content`] is not
//! run for a file the lock already holds), its content is read:
//!
//! - Over 20 MB it is refused before anything else is read.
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
//! The binary format is decoded by `rbx_binary`, which trusts the lengths and
//! counts a file declares: a damaged file can make it panic, or ask for
//! gigabytes and abort the process. So its file header and chunk headers are
//! read here first, and a file whose declared lengths or counts do not fit the
//! file (or pass caps far above any model Roblox takes) is refused before
//! `rbx_binary` sees it; a panic past that is caught and the file blocked.
//! What this does not reach are the counts written inside a compressed
//! chunk's data, which only decompressing would show: those still go to
//! `rbx_binary` as they are.
//!
//! Models have no local use: Studio loads a model by asset id, not from its
//! content folder, so [`KindSpec::local`] is off and a local run keeps the
//! cloud id of a model uploaded before.

use std::panic::{catch_unwind, AssertUnwindSafe};

use anyhow::{anyhow, bail, Context, Result};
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

/// The first 14 bytes of a binary Roblox model: `<roblox!` and a signature.
const BINARY_MAGIC: &[u8] = b"<roblox!\x89\xff\r\n\x1a\n";
/// The file header: magic, version (u16), class count (u32), instance count
/// (u32), 8 reserved bytes.
const BINARY_HEADER: usize = 32;
/// A chunk header: name (4 bytes), compressed length, length, reserved (u32
/// each).
const CHUNK_HEADER: usize = 16;
/// The most decompressed bytes all chunks of one file may declare. A 20 MB
/// upload compressed even tenfold stays far below it.
const MAX_DECOMPRESSED: u64 = 512 * 1024 * 1024;
/// The most instances and classes a file may declare: `rbx_binary` sizes its
/// tables from these before reading anything else.
const MAX_INSTANCES: u64 = 4_000_000;
const MAX_CLASSES: u64 = 10_000;

#[derive(Debug, Clone, Copy)]
pub struct Model;

impl AssetKind for Model {
    fn spec(&self) -> &KindSpec {
        &SPEC
    }

    fn check_recipe(&self, recipe: &Recipe) -> Result<()> {
        refuse_foreign_options(&SPEC, recipe)
    }

    fn check(&self, extension: &str, _: &[u8]) -> Result<()> {
        check_extension(&SPEC, extension)
    }

    fn check_content(&self, extension: &str, bytes: &[u8]) -> Result<()> {
        // Sent as they are, so the source size is the size sent; refused
        // before a 20 MB file is decoded for nothing.
        if bytes.len() as u64 > SPEC.max_bytes {
            bail!(
                "it is {} bytes, over the {} bytes Roblox takes for model files",
                bytes.len(),
                SPEC.max_bytes
            );
        }
        match extension.to_ascii_lowercase().as_str() {
            "rbxm" => {
                guard_binary(bytes)?;
                check_roblox(guarded("binary", || rbx_binary::from_reader(bytes))?)
            }
            "rbxmx" => check_roblox(guarded("XML", || rbx_xml::from_reader_default(bytes))?),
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
            .ok_or_else(|| anyhow!("`.{extension}` is not a model this tool uploads"))?;
        Ok(Prepared {
            bytes: bytes.to_vec(),
            mime,
            extension: ext,
        })
    }
}

/// Decode with a reader that may panic on a damaged file: a panic is a
/// refusal of the file, not the end of the plan.
fn guarded<E: std::error::Error + Send + Sync + 'static>(
    format: &str,
    decode: impl FnOnce() -> std::result::Result<rbx_dom_weak::WeakDom, E>,
) -> Result<rbx_dom_weak::WeakDom> {
    match catch_unwind(AssertUnwindSafe(decode)) {
        Ok(decoded) => decoded.with_context(|| format!("reading the {format} Roblox model")),
        Err(_) => bail!("reading the {format} Roblox model failed: the file is damaged"),
    }
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Read the file header and every chunk header of a binary model, and refuse
/// one whose declared lengths or counts `rbx_binary` would trust into a
/// panic or a huge allocation.
fn guard_binary(bytes: &[u8]) -> Result<()> {
    if !bytes.starts_with(BINARY_MAGIC) {
        bail!("not a binary Roblox model: it does not start with `<roblox!` and its signature");
    }
    if bytes.len() < BINARY_HEADER {
        bail!("the binary Roblox model ends inside its header: it is truncated");
    }
    let classes = u64::from(u32_at(bytes, 16).unwrap_or_default());
    let instances = u64::from(u32_at(bytes, 20).unwrap_or_default());
    if classes > MAX_CLASSES || instances > MAX_INSTANCES {
        bail!(
            "its header declares {classes} classes and {instances} instances, over the \
             {MAX_CLASSES} and {MAX_INSTANCES} this tool reads: the file is damaged"
        );
    }

    let mut at = BINARY_HEADER;
    let mut decompressed = 0u64;
    let mut inst_chunks = 0u64;
    let mut inst_bytes = 0u64;
    loop {
        let (Some(compressed), Some(len), Some(reserved)) = (
            u32_at(bytes, at + 4),
            u32_at(bytes, at + 8),
            u32_at(bytes, at + 12),
        ) else {
            bail!("the binary Roblox model ends inside a chunk header: it is truncated");
        };
        let name = String::from_utf8_lossy(&bytes[at..at + 4])
            .trim_end_matches('\0')
            .to_string();
        if reserved != 0 {
            bail!("chunk `{name}` has a reserved field that is not zero: the file is damaged");
        }
        if compressed != 0 && compressed < 4 {
            bail!("chunk `{name}` declares {compressed} compressed bytes: the file is damaged");
        }
        let stored = u64::from(if compressed == 0 { len } else { compressed });
        let end = (at + CHUNK_HEADER) as u64 + stored;
        if end > bytes.len() as u64 {
            bail!(
                "chunk `{name}` declares {stored} bytes, past the end of the file: it is \
                 truncated or damaged"
            );
        }
        decompressed += u64::from(len);
        if decompressed > MAX_DECOMPRESSED {
            bail!(
                "its chunks declare more than {MAX_DECOMPRESSED} bytes once decompressed: the \
                 file is damaged"
            );
        }
        if name == "INST" {
            inst_chunks += 1;
            inst_bytes += u64::from(len);
        }
        at = end as usize;
        if name == "END" {
            break;
        }
    }
    // One INST chunk per class, and four bytes per instance in them.
    if classes > inst_chunks || instances * 4 > inst_bytes {
        bail!(
            "its header declares {classes} classes and {instances} instances, more than its \
             chunks describe: the file is damaged"
        );
    }
    Ok(())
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

/// The JSON chunk of a binary glTF: a 12-byte header (`glTF`, version, total
/// length), then the first chunk (length, `JSON`, data).
fn glb_json(bytes: &[u8]) -> Result<Value> {
    if bytes.get(..4) != Some(b"glTF") {
        bail!("not a binary glTF file: it does not start with `glTF`");
    }
    let total = u32_at(bytes, 8).context("the binary glTF file ends inside its header")?;
    if total as usize != bytes.len() {
        bail!(
            "the binary glTF file declares {total} bytes and holds {}: it is truncated or \
             damaged",
            bytes.len()
        );
    }
    let length = u32_at(bytes, 12).context("the binary glTF file ends before its first chunk")?;
    if bytes.get(16..20) != Some(b"JSON") {
        bail!("the binary glTF file's first chunk is not its JSON");
    }
    let json = 20usize
        .checked_add(length as usize)
        .and_then(|end| bytes.get(20..end))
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

    /// A Model holding a Part and a ModuleScript with a source, in XML.
    pub(crate) fn rbxmx_with_module() -> Vec<u8> {
        br#"<roblox version="4">
  <Item class="Model" referent="RBX0">
    <Properties><string name="Name">Thing</string></Properties>
    <Item class="Part" referent="RBX1">
      <Properties><string name="Name">Part</string></Properties>
    </Item>
    <Item class="ModuleScript" referent="RBX2">
      <Properties>
        <string name="Name">Settings</string>
        <ProtectedString name="Source"><![CDATA[return { speed = 16 }]]></ProtectedString>
      </Properties>
    </Item>
  </Item>
</roblox>"#
            .to_vec()
    }

    /// An XML model file in the binary format.
    pub(crate) fn to_binary(xml: &[u8]) -> Vec<u8> {
        let dom = rbx_xml::from_reader_default(xml).unwrap();
        let mut out = Vec::new();
        rbx_binary::to_writer(&mut out, &dom, dom.root().children()).unwrap();
        out
    }

    /// [`rbxmx`] in the binary format.
    pub(crate) fn rbxm(class: &str) -> Vec<u8> {
        to_binary(&rbxmx(class))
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

    fn refusal(extension: &str, bytes: &[u8]) -> String {
        format!("{:#}", Model.check_content(extension, bytes).unwrap_err())
    }

    /// The offset of the first chunk header named `name`.
    fn chunk(bytes: &[u8], name: &[u8; 4]) -> usize {
        let mut at = BINARY_HEADER;
        loop {
            if &bytes[at..at + 4] == name {
                return at;
            }
            let compressed = u32_at(bytes, at + 4).unwrap();
            let len = u32_at(bytes, at + 8).unwrap();
            at += CHUNK_HEADER + if compressed == 0 { len } else { compressed } as usize;
        }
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
            Model.check_content(ext, &bytes).unwrap();
            let prepared = Model.prepare(ext, &bytes, &Recipe::default()).unwrap();
            assert_eq!(prepared.mime, "model/x-rbxm");
            assert_eq!(prepared.extension, ext);
            assert_eq!(prepared.bytes, bytes);
        }
        assert!(rbxm("Model").starts_with(BINARY_MAGIC));
    }

    /// Scripts are part of a model: a ModuleScript with its source goes.
    #[test]
    fn a_model_holding_a_module_script_passes() {
        let xml = rbxmx_with_module();
        Model.check_content("rbxmx", &xml).unwrap();
        Model.check_content("rbxm", &to_binary(&xml)).unwrap();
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

    /// `check` is the extension only: decoding waits for `check_content`.
    #[test]
    fn check_reads_only_the_extension() {
        assert!(Model.check("rbxm", b"not a model").is_ok());
        assert!(Model.check_content("rbxm", b"not a model").is_err());
    }

    #[test]
    fn an_animation_is_refused() {
        for class in ANIMATION_CLASSES {
            assert!(refusal("rbxm", &rbxm(class)).contains("Animation asset"));
            assert!(refusal("rbxmx", &rbxmx(class)).contains("Animation asset"));
        }
    }

    #[test]
    fn an_unreadable_or_empty_roblox_file_is_refused() {
        assert!(refusal("rbxm", b"not a model").contains("<roblox!"));
        let empty = b"<roblox version=\"4\"></roblox>";
        assert!(refusal("rbxmx", empty).contains("no instance"));
    }

    #[test]
    fn a_file_over_the_limit_is_refused_before_it_is_read() {
        let mut big = rbxm("Model");
        big.resize(20_000_001, 0);
        assert!(refusal("rbxm", &big).contains("over the 20000000 bytes"));
        assert!(refusal("gltf", &vec![b' '; 20_000_001]).contains("over the"));
    }

    #[test]
    fn a_truncated_binary_model_is_refused() {
        let whole = rbxm("Model");
        for cut in [20, BINARY_HEADER + 6, whole.len() / 2, whole.len() - 1] {
            let error = refusal("rbxm", &whole[..cut]);
            assert!(error.contains("truncated"), "cut at {cut}: {error}");
        }
    }

    #[test]
    fn garbage_after_the_magic_is_refused() {
        let mut bytes = BINARY_MAGIC.to_vec();
        bytes.extend([0xAB; 200]);
        let error = refusal("rbxm", &bytes);
        assert!(
            error.contains("damaged") || error.contains("truncated"),
            "{error}"
        );
    }

    /// The lengths and counts `rbx_binary` would allocate from, or panic
    /// on, are refused before it reads the file.
    #[test]
    fn declared_lengths_and_counts_that_do_not_fit_are_refused() {
        let whole = rbxm("Model");
        let inst = chunk(&whole, b"INST");

        let mut huge = whole.clone();
        huge[inst + 8..inst + 12].copy_from_slice(&u32::MAX.to_le_bytes());
        huge[inst + 4..inst + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(refusal("rbxm", &huge).contains("past the end of the file"));

        let mut inflated = whole.clone();
        inflated[inst + 8..inst + 12].copy_from_slice(&u32::MAX.to_le_bytes());
        let error = refusal("rbxm", &inflated);
        assert!(
            error.contains("decompressed") || error.contains("past the end"),
            "{error}"
        );

        let mut reserved = whole.clone();
        reserved[inst + 12] = 1;
        assert!(refusal("rbxm", &reserved).contains("reserved"));

        let mut instances = whole.clone();
        instances[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(refusal("rbxm", &instances).contains("instances"));

        let mut a_few_more = whole;
        a_few_more[20..24].copy_from_slice(&1000u32.to_le_bytes());
        assert!(refusal("rbxm", &a_few_more).contains("more than its chunks describe"));
    }

    /// Every chunk whose declared decompressed length is one byte off: the
    /// headers still fit the file, so `rbx_binary` reads it, and whatever it
    /// does (an error, or the panic of its length assertion) is a refusal,
    /// not the end of the plan.
    #[test]
    fn a_reader_panic_is_a_refusal() {
        let whole = rbxm("Model");
        let mut at = BINARY_HEADER;
        let mut tried = 0;
        while at < whole.len() {
            let compressed = u32_at(&whole, at + 4).unwrap();
            let len = u32_at(&whole, at + 8).unwrap();
            if compressed != 0 {
                let mut off = whole.clone();
                off[at + 8..at + 12].copy_from_slice(&(len + 1).to_le_bytes());
                assert!(Model.check_content("rbxm", &off).is_err(), "chunk at {at}");
                tried += 1;
            }
            at += CHUNK_HEADER + if compressed == 0 { len } else { compressed } as usize;
        }
        assert!(tried > 0, "no compressed chunk to damage");
    }

    #[test]
    fn a_gltf_must_hold_its_buffers_and_images() {
        let embedded = r#"{"buffers":[{"uri":"data:application/octet-stream;base64,AAAA"}]}"#;
        assert!(Model.check_content("gltf", embedded.as_bytes()).is_ok());
        let external = r#"{"buffers":[{"uri":"mesh.bin"}]}"#;
        assert!(refusal("gltf", external.as_bytes()).contains("mesh.bin"));
        assert!(Model.check_content("gltf", b"{not json").is_err());

        assert!(Model
            .check_content("glb", &glb(r#"{"buffers":[{}]}"#))
            .is_ok());
        assert!(refusal("glb", &glb(r#"{"images":[{"uri":"skin.png"}]}"#)).contains("skin.png"));
        assert!(Model.check_content("glb", b"glTF").is_err());
        assert!(Model.check_content("glb", b"not a glb at all").is_err());
        let mut cut = glb(r#"{"buffers":[{}]}"#);
        cut.pop();
        assert!(refusal("glb", &cut).contains("declares"));
    }

    #[test]
    fn fbx_goes_as_it_is() {
        assert!(Model
            .check_content("fbx", b"Kaydara FBX Binary  \0")
            .is_ok());
    }
}
