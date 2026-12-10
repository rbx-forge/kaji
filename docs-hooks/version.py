"""MkDocs hook: each tool's version on the home page of its section.

The version is read from the tool's manifest, the source of truth, so a
release edits no page. A tool's manifest is the one of its crates that carries
a version: `tools/<tool>/Cargo.toml` for a single-crate tool, otherwise the one
crate under `tools/<tool>/crates/` that has a version of its own (the binary's;
the internal crates have none). rbx-deploy's is `crates/rbx/Cargo.toml`.

The line is added to the rendered page only, under its first heading: the same
file read on GitHub carries no placeholder and no version that would go stale.
A tool whose manifest cannot be found, or that has two, fails the build.
"""

import html
import re
from pathlib import Path

from mkdocs.exceptions import PluginError

# `version = "..."` in the [package] table, before any other table starts.
VERSION = re.compile(r'^version\s*=\s*"([^"]+)"', re.MULTILINE)
HEADING = re.compile(r"^# .+$", re.MULTILINE)


def _package_version(manifest):
    text = manifest.read_text(encoding="utf-8")
    package = re.search(r"^\[package\]\s*$(.*?)(?=^\[|\Z)", text, re.MULTILINE | re.DOTALL)
    if package is None:
        return None
    found = VERSION.search(package.group(1))
    return found.group(1) if found else None


def _tool_version(tool_dir):
    single = tool_dir / "Cargo.toml"
    if single.is_file() and not (tool_dir / "crates").is_dir():
        candidates = [single]
    else:
        candidates = sorted((tool_dir / "crates").glob("*/Cargo.toml"))
    versions = [(m, v) for m in candidates if (v := _package_version(m)) is not None]
    if len(versions) != 1:
        found = ", ".join(str(m) for m, _ in versions) or "none"
        raise PluginError(f"{tool_dir.name}: expected one versioned manifest, found {found}")
    return versions[0][1]


def on_page_markdown(markdown, page, config, files, **kwargs):
    parts = page.file.src_uri.split("/")
    if len(parts) != 2 or parts[1] != "index.md":
        return markdown
    tool_dir = Path(config["docs_dir"]).resolve().parent / "tools" / parts[0]
    if not (tool_dir / "README.md").is_file():
        return markdown
    version = html.escape(_tool_version(tool_dir))
    heading = HEADING.search(markdown)
    if heading is None:
        raise PluginError(f"{page.file.src_uri}: no heading to put the version under")
    line = f'\n\n<p class="kj-version"><span>Version</span> {version}</p>\n'
    return markdown[: heading.end()] + line + markdown[heading.end() :]
