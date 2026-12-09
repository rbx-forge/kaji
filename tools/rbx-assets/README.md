# rbx-assets

Upload a Roblox game's images, sounds and models through Open Cloud, once per content, in batches whose moderation is awaited before the next one, and record every id in a lock file you commit. Every asset gets the same neutral name. `sync --dry-run` prints exactly the plan `sync` sends.

```sh
rbx-assets init                 # write rbxassets.toml, every default spelled out
rbx-assets sync --dry-run       # the plan: what would be uploaded, in which batches
rbx-assets sync                 # ask, upload, wait for moderation, write the id modules
rbx-assets check                # offline publish gate for CI: exit 2 if anything is not ready
```

Full documentation: <https://rbx-forge.github.io/kaji/rbx-assets/>, or [docs/](docs/index.md) in this folder.

## Install

With [mise](https://mise.jdx.dev), in the project's `mise.toml`. Every tool of the repository is released from `rbx-forge/kaji` under tags `<tool>-vX.Y.Z`, so the alias names the repository and `version_prefix` picks this tool's tags:

```toml
[tool_alias]
rbx-assets = "github:rbx-forge/kaji"

[tools]
rbx-assets = { version = "latest", version_prefix = "rbx-assets-v" }
```

Or from the command line, which writes the same two entries with the version pinned:

```bash
mise config set tool_alias.rbx-assets "github:rbx-forge/kaji"
mise use --pin "rbx-assets[version_prefix=rbx-assets-v]"
```

Or take a binary from the [releases page](https://github.com/rbx-forge/kaji/releases), which ships a zip per platform and a `SHA256SUMS`, or build from source:

```bash
cargo install --git https://github.com/rbx-forge/kaji rbx-assets-cli --locked
```

## What it does differently

- **One upload per content.** A file is keyed by the BLAKE3 of its bytes. Two files with the same bytes share one asset; a renamed or moved file keeps its id.
- **Moderated batches.** Uploads go in batches (10 by default). Each batch's moderation is awaited before the next is sent, and the run stops at the first rejection, so the batch size caps what one bad batch can cost the account.
- **A neutral name.** Every asset is uploaded as `Asset` / `Asset` (configurable per kind, never the file name), so a moderation notice that cites an asset says nothing about where the art came from. `rename` applies the configured name to assets uploaded before.
- **Plain-data lock.** `rbxassets.lock.toml` is one line per content, readable and diffable without this tool. Since every asset has the same name, the lock is the only map from an id back to a file: commit it.
- **A plan you can read first.** `sync --dry-run` prints the plan, `--plan-out` saves it, and `sync --plan <file>` sends exactly that plan, refused if a file changed since. `--only` narrows it, and `--only-from <file>` reads a long selection from a file or stdin.
- **Who is behind an id.** `whois <id>` joins the lock, the declared source and licence of the file, Open Cloud's moderation state and the public thumbnail and details, to answer a moderation or takedown notice.
- **Models too.** `.rbxm`, `.rbxmx`, `.fbx`, `.gltf` and `.glb` files upload as `Model` assets, once per content like the rest. A file that holds an animation, or a glTF that leans on files beside it, is blocked before anything is sent.
- **A Studio-only target.** `sync --target local` copies the files into Studio's content folder and writes `rbxasset://` ids, for iterating without uploading; `check` refuses to let them reach a publish. Models keep their cloud id, since Studio loads a model by id only.
- **Moving from asphalt.** `import asphalt` reads `asphalt.toml` and its lock and records the ids, so nothing is uploaded twice. Its `web` ids become the input's `existing` ids, which feed the module only.

## The library

The upload engine is the `rbx-assets` crate beside the command line, with no knowledge of the config file or the terminal: another tool builds a `Project` in code and gets the same plan, batches and lock. Each asset kind (image, audio, model) is one module behind the `AssetKind` trait; naming, batching, the lock store and code generation are traits with the defaults the command line uses.

## Licence and reuse

MPL-2.0, like the rest of rbx-forge. MPL works file by file: an MIT file copied in keeps its notice, GPL code cannot come in. Every reuse is checked against this table first.

| Source | Licence | Used as | What |
|---|---|---|---|
| asphalt | MIT | Code, in rbx-core | Alpha bleed, in `rbx_core::image` with its notice. The lock layout is read by our own import adapter (a format, not code) |
| Tarmac | MIT | Code, in rbx-core | Origin of the same alpha bleed, notice already present |
| asphalt `studio` target | MIT | Ideas | Per-project folder inside Studio's content folder, files named by hash; models kept to their cloud id |
| asphalt model kind | MIT | Ideas | Which extensions are a `Model` and their content types; an `.rbxm` whose first instance is an animation is not a model |
| rbx_binary, rbx_xml (rbx-dom) | MIT | Dependency | Reading a Roblox model file before it is sent |
| assetman | MIT | Ideas | Local content-folder target; moderation warnings after upload |
| rebar | MIT | Ideas | Uploader structure |
| Tungsten | GPL-3 | Ideas only, no code | Per-asset name and description metadata, sprite packing |
| roblox-studio-utils | MPL-2.0 | Dependency | Finding Studio's content folder |

No code is copied into this folder, so it has no third-party notice of its own.

## License

[MPL-2.0](LICENSE)
