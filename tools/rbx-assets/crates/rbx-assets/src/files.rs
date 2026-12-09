//! Finding the files an input names.
//!
//! A pattern is a glob relative to the project root, with `/` as separator on
//! every platform. `*` stops at `/` and `**` crosses it, unlike asphalt, whose
//! `*` crosses `/`: `assets/*.png` means the folder's own files and nothing
//! below. The [`asphalt`](crate::asphalt) adapter reads asphalt's patterns
//! with asphalt's meaning.
//!
//! Paths come back relative to the root, with `/`, sorted, so a plan reads the
//! same on every machine.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use globset::{GlobBuilder, GlobMatcher};
use walkdir::WalkDir;

/// A file an input wants: where it is, and how the project names it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceFile {
    /// Relative to the project root, with `/`.
    pub rel: String,
    pub abs: PathBuf,
}

impl SourceFile {
    /// Lowercase extension, empty when there is none.
    pub fn extension(&self) -> String {
        Path::new(&self.rel)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
    }
}

/// A compiled pattern.
#[derive(Debug, Clone)]
pub struct Pattern {
    text: String,
    matcher: GlobMatcher,
}

impl Pattern {
    /// `literal_separator` true: `*` does not cross `/`.
    pub fn new(text: &str) -> Result<Self> {
        Self::with_separator(text, true)
    }

    /// asphalt's reading, where `*` crosses `/`.
    pub fn crossing_separators(text: &str) -> Result<Self> {
        Self::with_separator(text, false)
    }

    fn with_separator(text: &str, literal_separator: bool) -> Result<Self> {
        let text = text.replace('\\', "/");
        let glob = GlobBuilder::new(&text)
            .literal_separator(literal_separator)
            .backslash_escape(true)
            .build()
            .with_context(|| format!("`{text}` is not a valid pattern"))?;
        Ok(Self {
            matcher: glob.compile_matcher(),
            text,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn is_match(&self, rel: &str) -> bool {
        self.matcher.is_match(rel)
    }

    /// The directory before the first component holding a glob character:
    /// `assets/sky/**/*.png` gives `assets/sky`. Walking starts there, and
    /// codegen names files relative to it.
    pub fn base(&self) -> String {
        let mut parts = Vec::new();
        let components: Vec<&str> = self.text.split('/').collect();
        for (i, part) in components.iter().enumerate() {
            let last = i + 1 == components.len();
            if last || part.contains(['*', '?', '[', '{', '\\']) {
                break;
            }
            parts.push(*part);
        }
        parts.join("/")
    }

    /// Every file under `root` this pattern matches.
    pub fn collect(&self, root: &Path) -> Result<Vec<SourceFile>> {
        let base = self.base();
        let start = if base.is_empty() {
            root.to_path_buf()
        } else {
            root.join(&base)
        };
        let mut out = Vec::new();
        if !start.exists() {
            return Ok(out);
        }
        for entry in WalkDir::new(&start).follow_links(true) {
            let entry = entry.with_context(|| format!("walking {}", start.display()))?;
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(rel) = entry.path().strip_prefix(root) else {
                continue;
            };
            let rel = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            if self.is_match(&rel) {
                out.push(SourceFile {
                    rel,
                    abs: entry.path().to_path_buf(),
                });
            }
        }
        out.sort();
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_star_stops_at_a_slash_and_a_double_star_does_not() {
        let one = Pattern::new("assets/*.png").unwrap();
        assert!(one.is_match("assets/a.png"));
        assert!(!one.is_match("assets/sub/a.png"));
        let deep = Pattern::new("assets/**/*.png").unwrap();
        assert!(deep.is_match("assets/sub/a.png"));
        assert!(deep.is_match("assets/a.png"));
    }

    #[test]
    fn asphalt_patterns_cross_slashes() {
        let one = Pattern::crossing_separators("assets/*.png").unwrap();
        assert!(one.is_match("assets/sub/a.png"));
    }

    #[test]
    fn the_base_is_the_literal_prefix() {
        assert_eq!(
            Pattern::new("assets/sky/**/*.png").unwrap().base(),
            "assets/sky"
        );
        assert_eq!(Pattern::new("*.png").unwrap().base(), "");
        assert_eq!(Pattern::new("a/b/c.png").unwrap().base(), "a/b");
    }

    #[test]
    fn files_come_back_relative_and_sorted() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art/sub")).unwrap();
        std::fs::write(dir.path().join("art/b.png"), b"b").unwrap();
        std::fs::write(dir.path().join("art/sub/a.png"), b"a").unwrap();
        std::fs::write(dir.path().join("art/notes.txt"), b"x").unwrap();

        let found = Pattern::new("art/**/*.png")
            .unwrap()
            .collect(dir.path())
            .unwrap();
        let rels: Vec<&str> = found.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(rels, ["art/b.png", "art/sub/a.png"]);
        assert_eq!(found[0].extension(), "png");
    }
}
