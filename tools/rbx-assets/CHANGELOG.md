# Changelog

## [Unreleased]

## [0.3.0] - 2026-12-15

- A `mesh` kind: `.mesh` files (Roblox's own mesh format) upload as `Mesh` assets, as `model/x-file-mesh-data`, with no `Model` around them, so the asset id is the `MeshId`. Same plan, batches, moderation wait, lock, modules, `check`, `whois`, `rename` and `forget` as the other kinds; `bleed` is refused. `init` writes a `[naming.mesh]` table, and a configuration written before this version gets an error naming the table to add when its first mesh input appears.
- The plan blocks a `.mesh` file whose first line is not `version N.00` for N from 1 to 7. Open Cloud's guide says a `Mesh` upload takes only content downloaded from Asset Delivery; a `version 2.00` file written by another tool was accepted and Approved, and other versions were not tried.
- `sync --target local` copies meshes into Studio's content folder, like images and sounds.
- A lock entry of kind `mesh` written by hand (ids moved over from model uploads, say) is read like any other: its content is not uploaded again.

## [0.2.1] - 2026-12-10

- The audio quota warning quotes Roblox's current limit, 2,000 uploads over 30 days for an ID-verified account and 100 otherwise, instead of the older 100 a month and 10.
- The `--only-from` error for a list with no path no longer prints a run of spaces in the middle of its sentence.

## [0.2.0] - 2026-12-10

- A `model` kind: `.rbxm`, `.rbxmx`, `.fbx`, `.gltf` and `.glb` files upload as `Model` assets (`model/x-rbxm` for both Roblox formats, `model/fbx`, `model/gltf+json`, `model/gltf-binary`), once per content, through the same plan, batches, moderation wait, lock, modules, `check`, `whois`, `rename` and `forget` as images and sounds. No preparation step, and `bleed` is refused on a model input as on audio. `init` writes a `[naming.model]` table. A configuration written before this version has none: its first model input is refused with an error naming the table, and you add it.
- Before anything is sent, the plan blocks a model file over 20 MB (before reading it), an `.rbxm` or `.rbxmx` that does not read or holds no instance (a binary one whose declared lengths or counts do not fit the file is refused before it is decoded), one whose first top-level instance is a `KeyframeSequence` or `CurveAnimation` (an animation, which this tool does not upload), and a glTF that refers to a buffer or image in another file.
- A content the lock records under another kind (the same bytes as an `.ogg` and an `.fbx`, say) is blocked rather than given the other kind's id or uploaded over it; `forget` its entry to upload it again.
- `sync --target local` copies no model: Studio loads a model by asset id only. A model uploaded before keeps its cloud id in the module; one never uploaded is blocked, with a message saying so.
- `import asphalt` records model entries. An `.rbxm` or `.rbxmx` entry is recorded only when its file is found and holds no animation, since asphalt uploads those as `Animation`.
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

[Unreleased]: https://github.com/rbx-forge/kaji/compare/rbx-assets-v0.2.1...HEAD
[0.2.1]: https://github.com/rbx-forge/kaji/compare/rbx-assets-v0.2.0...rbx-assets-v0.2.1
[0.2.0]: https://github.com/rbx-forge/kaji/compare/rbx-assets-v0.1.0...rbx-assets-v0.2.0
[0.1.0]: https://github.com/rbx-forge/kaji/releases/tag/rbx-assets-v0.1.0
