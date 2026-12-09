# Changelog

## [Unreleased]

- `sync --only-from <file>` reads the `--only` selection from a file, one path per line (blank lines and `#` comments ignored, `-` for stdin), and adds to `--only`. A long selection overflows the Windows command line. A list with no path is refused rather than read as "everything".
- A creator with id 0 (`group:0` or `user:0`) is refused when the plan is built, `--dry-run` included, with an error naming where it came from (`RBX_ASSETS_CREATOR`, `rbxplace.toml` or `[creator]`).

## [0.1.0] - 2026-12-09

First version.

- `sync` uploads the images (png, jpg) and sounds (mp3, ogg, wav, flac) that `rbxassets.toml` names, once per content: each file is keyed by the BLAKE3 of its bytes in `rbxassets.lock.toml`. Uploads go in batches whose moderation is awaited before the next; the run stops at the first rejection, timeout or failed upload, and each id is written to the lock as soon as Roblox gives it. Asks first; `--yes` skips the question, and a run with nobody to ask refuses without it.
- Every asset gets the configured name and description per kind (`Asset` by default), never the file name. `rename` applies them to assets uploaded before; renaming does not send an asset back to moderation.
- `sync --dry-run` prints the plan `sync` sends; `--plan-out` saves it and `--plan` sends exactly a saved plan, refused if a file changed since.
- `check` is an offline publish gate (exit 2): files not uploaded, entries not `Approved`, stale modules, local Studio ids, undescribed sources. `--live` reads pending entries again first.
- `codegen` writes Luau id modules (`nested` or `flat`), and `--check` compares them.
- `moderation` reads every entry not yet `Approved` again.
- `whois` joins the lock, the declared source and licence, the files, Open Cloud and the public thumbnail and details for an id; `--all` sweeps the lock.
- `import asphalt` records the ids of an asphalt lock, so nothing is uploaded twice, and moves its `web` ids into the input's `existing` table.
- An input's `existing` ids (uploaded by other means) feed its module only: never the lock, an upload, a rename or a moderation read.
- `forget` drops lock entries, for a content moderation rejected.
- `sync --target local` copies the files into Studio's content folder and writes local ids, uploading nothing.
- The creator comes from `RBX_ASSETS_CREATOR`, then `rbxplace.toml` (with `--env`), then `[creator]`.
- `--json` prints one document with `schema_version` on stdout.

[Unreleased]: https://github.com/rbx-forge/kaji/compare/rbx-assets-v0.1.0...HEAD
[0.1.0]: https://github.com/rbx-forge/kaji/releases/tag/rbx-assets-v0.1.0
