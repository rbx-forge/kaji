"""MkDocs hook: the documentation of every tool, served from where it lives.

Each tool keeps its pages in `tools/<tool>/docs/`, next to its code. They stay
there: rbx-deploy and rbx-apikey test their pages against the code, by a path
relative to the crate, and a page and the command it documents change in the
same commit. Nothing is moved or copied either. This hook adds each file of
`tools/<tool>/docs/` to the site as `<tool>/<path>`, so
`tools/rbx-deploy/docs/check.md` is served at `/rbx-deploy/check/`, the same
path under the tool's prefix that the tool's own site used.

A tool with no `docs/index.md` gets its README.md as `<tool>/index.md`: for
most tools the README is the whole documentation, and it is rendered from the
file GitHub shows, not from a copy. rbx-deploy's JSON schemas are served at
`/rbx-deploy/schemas/<file>.json`, the address its editor-support page tells
people to put in their editor settings.

Every added page keeps an "edit this page" link to its real path, which is why
`edit_uri` in mkdocs.yml is the repository root rather than `docs/`.
"""

from pathlib import Path

from mkdocs.exceptions import PluginError
from mkdocs.structure.files import File

# Directories of a tool served under its prefix besides docs/: (tool, directory
# in the tool, path in the site under the tool's prefix).
EXTRA_DIRS = [("rbx-deploy", "schemas", "schemas")]


def _repo_root(config):
    return Path(config["docs_dir"]).resolve().parent


def _tools(root):
    return sorted(p for p in (root / "tools").iterdir() if (p / "README.md").is_file())


def _walk(directory):
    for path in sorted(directory.rglob("*")):
        relative = path.relative_to(directory)
        if path.is_file() and not any(part.startswith((".", "__")) for part in relative.parts):
            yield path, relative.as_posix()


def _add(files, config, root, src_uri, path):
    if files.get_file_from_path(src_uri) is not None:
        raise PluginError(f"{src_uri} would be served twice")
    f = File.generated(config, src_uri, abs_src_path=str(path))
    f.edit_uri = path.relative_to(root).as_posix()
    files.append(f)


def on_files(files, config, **kwargs):
    root = _repo_root(config)
    docs_dir = Path(config["docs_dir"]).resolve()

    # The landing page and the stylesheet live in the root docs/: their edit
    # link has to name that directory, now that `edit_uri` is the root.
    for f in files:
        f.edit_uri = (docs_dir / f.src_uri).relative_to(root).as_posix()

    for tool in _tools(root):
        name = tool.name
        docs = tool / "docs"
        if docs.is_dir():
            for path, relative in _walk(docs):
                _add(files, config, root, f"{name}/{relative}", path)
        if not (docs / "index.md").is_file():
            _add(files, config, root, f"{name}/index.md", tool / "README.md")

    for name, directory, served in EXTRA_DIRS:
        for path, relative in _walk(root / "tools" / name / directory):
            _add(files, config, root, f"{name}/{served}/{relative}", path)

    return files


def on_serve(server, config, builder, **kwargs):
    # `mkdocs serve` watches docs_dir only: rebuild on a change to the files
    # this hook brings in too.
    root = _repo_root(config)
    for tool in _tools(root):
        server.watch(str(tool / "README.md"), recursive=False)
        if (tool / "docs").is_dir():
            server.watch(str(tool / "docs"))
    for name, directory, _ in EXTRA_DIRS:
        server.watch(str(root / "tools" / name / directory))
    return server
