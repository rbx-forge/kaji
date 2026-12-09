//! Finding local Studio ids outside the generated modules.
//!
//! A local id pasted by hand into a script or a model file would reach a
//! published place without going through codegen. This scans text files under
//! the given roots for the local prefix. Binary `.rbxm` and `.rbxl` are not
//! read.

use std::path::{Path, PathBuf};

use anyhow::Result;
use walkdir::WalkDir;

use crate::local::LOCAL_PREFIX;

/// The extensions read: scripts, JSON models and XML models or places.
pub const SCANNED: &[&str] = &["luau", "lua", "json", "rbxmx", "rbxlx"];

/// One line holding a local id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub path: PathBuf,
    pub line: usize,
}

/// Every hit under `roots`, skipping folders whose name starts with `.` and
/// `node_modules`.
pub fn scan(roots: &[PathBuf]) -> Result<Vec<Hit>> {
    let mut hits = Vec::new();
    for root in roots {
        if !root.exists() {
            continue;
        }
        let walker = WalkDir::new(root).into_iter().filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            e.depth() == 0 || !(name.starts_with('.') || name == "node_modules")
        });
        for entry in walker {
            let entry = entry?;
            if !entry.file_type().is_file() || !scanned(entry.path()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            for (n, line) in text.lines().enumerate() {
                if line.contains(LOCAL_PREFIX) {
                    hits.push(Hit {
                        path: entry.path().to_path_buf(),
                        line: n + 1,
                    });
                }
            }
        }
    }
    Ok(hits)
}

fn scanned(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SCANNED.contains(&e.to_ascii_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_local_id_is_found_with_its_line() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src/.hidden")).unwrap();
        std::fs::write(
            dir.path().join("src/a.luau"),
            "local x = 1\nlocal id = \"rbxasset://.rbx-assets-game/h.png\"\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("src/.hidden/b.luau"), LOCAL_PREFIX).unwrap();
        std::fs::write(dir.path().join("src/c.rbxm"), LOCAL_PREFIX).unwrap();
        let hits = scan(&[dir.path().join("src")]).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, 2);
    }
}
