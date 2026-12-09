"""MkDocs hook: relative links, resolved from where the page really lives.

The pages are read on GitHub as much as on the site, so they link with paths
relative to their own file: a README links `./LICENSE` or `./docs/commands.md`,
a page of `docs/` links its neighbours. On the site the page sits somewhere
else (a README is served as `<tool>/index.md`, see tools.py), so each relative
link is resolved against the page's real file in the repository, then:

- a file the site serves becomes a link to it, relative to where the page is
  served. MkDocs then checks it, and its anchor, like any link between pages;
- any other file or directory of the repository becomes a link to it on
  GitHub, on the main branch;
- a target that does not exist, or that leaves the repository, fails the
  build, as a broken link between pages does (`strict: true` in mkdocs.yml).

Links inside fenced code blocks are left alone: they are examples, not links.
"""

import posixpath
import re
from pathlib import Path

from mkdocs.exceptions import PluginError

# An inline link or image: `](target)`, the target with no space or closing
# parenthesis.
LINK = re.compile(r"(\]\()([^)\s]+)(\))")
# The opening or closing line of a fenced code block.
FENCE = re.compile(r"^\s*(`{3,}|~{3,})")


def _rewrite_links(text, rewrite):
    out = []
    fence = None
    for line in text.splitlines(keepends=True):
        match = FENCE.match(line)
        if fence is None:
            if match:
                fence = match.group(1)
            else:
                line = LINK.sub(rewrite, line)
        elif match and match.group(1)[0] == fence[0] and len(match.group(1)) >= len(fence):
            fence = None
        out.append(line)
    return "".join(out)


def on_page_markdown(markdown, page, config, files, **kwargs):
    root = Path(config["docs_dir"]).resolve().parent
    repo_url = config["repo_url"].rstrip("/")
    page_file = Path(page.file.abs_src_path).resolve()
    served = {Path(f.abs_src_path).resolve(): f.src_uri for f in files if f.abs_src_path}

    def rewrite(match):
        target = match.group(2)
        if ":" in target or target.startswith(("#", "/")):
            return match.group(0)  # a URL, an address, or an anchor of this page
        path, _, fragment = target.partition("#")
        resolved = (page_file.parent / path).resolve()
        suffix = "#" + fragment if fragment else ""
        if resolved in served:
            here = posixpath.dirname(page.file.src_uri)
            link = posixpath.relpath(served[resolved], here or ".")
            return match.group(1) + link + suffix + match.group(3)
        if root != resolved and root not in resolved.parents:
            raise PluginError(f"{page.file.src_uri}: link to {target} leaves the repository")
        if not resolved.exists():
            raise PluginError(f"{page.file.src_uri}: link to {target}, which does not exist")
        kind = "tree" if resolved.is_dir() else "blob"
        url = f"{repo_url}/{kind}/main/{resolved.relative_to(root).as_posix()}"
        return match.group(1) + url + suffix + match.group(3)

    return _rewrite_links(markdown, rewrite)
