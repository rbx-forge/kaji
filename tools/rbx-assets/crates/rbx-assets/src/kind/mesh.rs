//! Meshes: Roblox's own mesh file (`.mesh`), up to 20 MB, sent as it is, as a
//! Roblox `Mesh` asset with no `Model` around it.
//!
//! Open Cloud's Assets API takes a `Mesh` in Roblox's own format only
//! (`model/x-file-mesh-data`); its guide says "only content downloaded from
//! Asset delivery API", yet a file written by a tool is taken too (measured,
//! 15/12/2026: a version 2.00 file of 1393 bytes, Approved). A mesh asset
//! cannot be updated: a changed file is a new upload, as for every kind here.
//!
//! The content check reads only the first line: `version 1.00` to `version
//! 7.00`, the versions the community documents. Roblox's importer is the
//! only reader that counts past it.

use anyhow::{bail, Result};

use super::{check_extension, refuse_foreign_options, AssetKind, KindSpec, Prepared, Recipe};

static SPEC: KindSpec = KindSpec {
    name: "mesh",
    extensions: &[("mesh", "model/x-file-mesh-data")],
    asset_type: "Mesh",
    max_bytes: 20_000_000,
    recipe_options: &[],
    local: true,
};

#[derive(Debug, Clone, Copy)]
pub struct Mesh;

impl AssetKind for Mesh {
    fn spec(&self) -> &KindSpec {
        &SPEC
    }

    fn check_recipe(&self, recipe: &Recipe) -> Result<()> {
        refuse_foreign_options(&SPEC, recipe)
    }

    fn check(&self, extension: &str, _: &[u8]) -> Result<()> {
        check_extension(&SPEC, extension)
    }

    fn check_content(&self, _extension: &str, bytes: &[u8]) -> Result<()> {
        let line = bytes.split(|b| *b == b'\n').next().unwrap_or_default();
        let line = String::from_utf8_lossy(line);
        let line = line.trim_end_matches('\r');
        let known = (1..=7).any(|major| line == format!("version {major}.00"));
        if !known {
            bail!("not a Roblox mesh file: its first line is not `version N.00` (1 to 7)");
        }
        Ok(())
    }

    fn prepare(&self, extension: &str, bytes: &[u8], _recipe: &Recipe) -> Result<Prepared> {
        check_extension(&SPEC, extension)?;
        Ok(Prepared {
            bytes: bytes.to_vec(),
            mime: "model/x-file-mesh-data",
            extension: "mesh",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mesh_goes_as_a_mesh_asset_with_its_mime() {
        let prepared = Mesh
            .prepare("MESH", b"version 2.00\n", &Recipe::default())
            .unwrap();
        assert_eq!(prepared.mime, "model/x-file-mesh-data");
        assert_eq!(Mesh.spec().asset_type, "Mesh");
        assert!(Mesh.check("glb", b"x").is_err());
        assert!(Mesh.check_recipe(&Recipe { bleed: Some(false) }).is_err());
    }

    #[test]
    fn only_a_known_version_line_passes() {
        assert!(Mesh
            .check_content("mesh", b"version 2.00\n\x0c\x00")
            .is_ok());
        assert!(Mesh.check_content("mesh", b"version 4.00\r\n").is_ok());
        assert!(Mesh.check_content("mesh", b"glTF").is_err());
        assert!(Mesh.check_content("mesh", b"version 9.00\n").is_err());
    }
}
