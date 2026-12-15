# Configuration

`rbxassets.toml` lives in the project root: every path in it is relative to its folder. `rbx-assets init` writes it with every default spelled out; nothing the tool sends depends on a value you cannot see in the file. An unknown key is refused, so a typo is an error rather than a setting silently ignored.

## `[naming.<kind>]`

```toml
[naming.image]
display_name = "Asset"
description = "Asset"
```

`init` writes one table for each kind (`image`, `audio`, `model`, `mesh`). A configuration written before a kind existed gets an error naming the table to add when an input of that kind appears.

The display name and description of every asset of that kind. One neutral text for all: a moderation notice cites the asset, and a file name would say which pack the art came from. `roblox` and `rbx` are refused in these fields, because Roblox refuses its own brand in API key names (measured) and asset names were not tried, and so is a description over 1000 characters, a limit of this tool (Roblox's asset API documents none); both are checked before anything is sent. A kind with no table cannot be uploaded.

## `[batching]`

```toml
[batching]
size = 10
wait = "approved"
timeout_secs = 600
```

- `size`: uploads per batch. An input's `batch_size` replaces it for that input's files, and `sync --batch N` replaces every size for one run. A batch never mixes inputs.
- `wait`: `approved` reads every new id until Roblox says `Approved`; `operation` only waits for each upload to finish and accepts `Reviewing`.
- `timeout_secs`: how long one batch may wait. Past it the run stops; the ids stay `Reviewing` in the lock and the next `sync` reads them first.

The run stops at the first rejection. Up to `size` uploads are in flight when one is rejected, so `size` is the real safety setting.

## `[lock]`

```toml
[lock]
path = "rbxassets.lock.toml"
```

Where the ids are recorded. Commit it: every asset has the same name, so this file is the only map from an id back to a file. Its format is described in [The lock](lock.md).

## `[creator]`

```toml
[creator]
type = "group"
id = 1234567890
```

Who uploads, read only when nothing else says. The order is:

1. `RBX_ASSETS_CREATOR=group:<id>` (or `user:<id>`), for a repository that keeps every id out of committed files;
2. `rbxplace.toml`: `[<env>.owner]` for `--env <env>`, else `[owner]`;
3. `[creator]` here.

The plan header prints the creator and where it came from. An id of 0 (`group:0`, `user:0`) is refused from any of the three sources, before anything is planned or sent, with an error naming the source: it is what an unset value reads as, never a real owner.

The lock section is `owner`, unless `--env` names an env that declares its own owner: then it is the env's name. Envs sharing one owner share one section; an env with another owner gets its own, since an asset of one creator is not usable by the other without a grant.

## `[local]`

```toml
[local]
project = "my-game"
content_dir = "auto"
scan = ["src"]
```

The Studio-only target, `sync --target local`. Files are copied into Studio's content folder, under `.rbx-assets-<project>/`, named by hash, and the modules get `rbxasset://` ids. Nothing is uploaded.

- `project`: the folder name; letters, digits, `-` and `_`.
- `content_dir`: a path, or `auto` to ask the Studio install. `--content-dir` replaces it for one run.
- `scan`: folders `check` searches for a local id pasted by hand (`.luau`, `.lua`, `.json`, `.rbxmx`, `.rbxlx`).

A local id lives on one machine and dies with the next Studio update, which installs a new content folder. `check` refuses any.

## `[sources.<id>]`

```toml
[sources.my-pack]
name = "My pack"
licence = "CC0-1.0"
url = "https://example.org/my-pack"
```

Where files come from. Each upload records its source id in the lock, so `whois` can answer a moderation or takedown notice with the pack, its licence and its address. `url` is optional. `check` reports a lock entry whose source has no table here.

## `[[source_rules]]`

```toml
[[source_rules]]
path = "assets/images/borrowed/**"
source = "my-pack"
```

Files matching a rule come from its source, whatever their input says. The first matching rule wins.

## `[inputs.<name>]`

```toml
[inputs.images]
kind = "image"
path = "assets/images/**/*.png"
bleed = false
privacy = "Default"
source = "my-pack"
batch_size = 1
codegen = { output = "src/shared/ImageIds.luau", style = "nested", strip_extensions = true }
```

One input per folder of files.

- `kind`: `image` (`.png`, `.jpg`, `.jpeg`; at most 8000 by 8000 pixels, and 20 MB to upload, after `bleed` re-encodes it), `audio` (`.mp3`, `.ogg`, `.wav`, `.flac`; at most 20 MB to upload), `model` (`.rbxm`, `.rbxmx`, `.fbx`, `.gltf`, `.glb`; at most 20 MB to upload; see [Models](#models)) or `mesh` (`.mesh`; at most 20 MB to upload; see [Meshes](#meshes)). The size limit is Roblox's, so `--target local` copies larger files.
- `path`: a glob. `*` stops at `/`, `**` crosses it. A matching file the kind cannot take (another extension, too large) is blocked in the plan, not skipped.
- `bleed`: images only, and required for them; on an audio, model or mesh input it is refused. `true` fills the colour of transparent pixels from their neighbours, so a scaled image has no dark fringe; the file is re-encoded as PNG. A changed `bleed` uploads the file again.
- `privacy`: `Default`, `OpenUse` or `Restricted`, required. An image uploaded under a user and used in a group's game (or the reverse) does not load without a grant or `OpenUse`; the tool does not decide this for you. Roblox's Asset Privacy setting covers images, not audio or models, which keep their own defaults; whether it covers meshes, and whether `privacy` changes an audio, model or mesh upload, has not been measured.
- `source`: the id of a `[sources]` table, required.
- `batch_size`: replaces `[batching] size` for this input.
- `codegen`: writes a Luau module of the input's ids. `output` is the module's path; `style` is `nested` (one table per folder) or `flat` (one table, keys are paths); `strip_extensions` drops the extension from keys. Keys are relative to the folder before the first wildcard of `path`.

Two inputs may match the same content; they must then agree on kind and recipe, or the file is blocked in the plan.

### `existing`: ids uploaded by other means

```toml
[inputs.sounds]
# ...
existing = { "ui/click" = 1234567890, "music/theme" = 1234567891 }
```

Ids the module should hold although no file here gives them: assets uploaded by hand, or by another tool. Each key is written as the module shows it (relative to the input's folder, without its extension when `strip_extensions` is on). They feed codegen only: they never enter the lock, are never uploaded, renamed or read by `moderation`, and `check` takes them as approved. `whois` still looks them up. A key that a file also gives is an error naming both. An input with `existing` needs a `codegen` table. `import asphalt` fills it from asphalt's `[inputs.<name>.web]`.

## Models

```toml
[inputs.models]
kind = "model"
path = "assets/models/**/*.rbxm"
privacy = "Default"
source = "my-pack"
codegen = { output = "src/shared/ModelIds.luau", style = "nested", strip_extensions = true }
```

Each file is one new `Model` asset, sent as it is: no preparation step. `.rbxm` and `.rbxmx` go as `model/x-rbxm`, `.fbx` as `model/fbx`, `.gltf` as `model/gltf+json` and `.glb` as `model/gltf-binary`, the content types Open Cloud documents. Roblox imports a 3D file as a `Model` holding `MeshPart`s, and keeps every model made this way as a package. A Roblox model file goes whole, scripts and `ModuleScript`s included.

Using one in a game:

- The asset is private to its creator: it is not on the Creator Store. `InsertService:LoadAsset` loads it from a server script only when the asset is created or owned by the game's creator (the same user or group), or shared with it; upload under the owner the game is published under.
- The module holds `"rbxassetid://<id>"`, as for the other kinds, and `LoadAsset` takes the number: `InsertService:LoadAsset(tonumber(string.match(ModelIds.crate, "%d+")))`. asphalt's modules hold the same string, with no numeric form.
- A model file is read from disk and uploaded as it is. A script inside it that holds a secret (an API key, a webhook) is in the asset and in the repository: keep secrets out of the file, and do not commit a source file that holds one.

Before anything is sent, a file the plan can tell is wrong is blocked:

- a file over 20 MB, before anything else is read;
- an `.rbxm` or `.rbxmx` that does not read as a Roblox model, or holds no instance. A binary file whose header or chunk headers declare lengths or counts that do not fit the file is refused before it is decoded;
- one whose first top-level instance is a `KeyframeSequence` or a `CurveAnimation`: that is an animation, which Roblox takes as an `Animation` asset, and this tool does not upload animations;
- a `.gltf` or `.glb` that refers to a buffer or an image in another file: only the one file is sent, and its hash would not see the other change. Embed them, or export a `.glb`. A `.glb` whose declared length is not its size is refused too.

The content is read only for a file the run sends: a model the lock already holds is not decoded again on each plan.

An uploaded model is never updated in place: a changed file is a new content, so a new asset, like an image.

`--target local` copies no model: Studio loads a model by asset id, not from its content folder. A model uploaded before keeps its cloud id in the module, and one never uploaded is blocked, so the local run stops until a cloud `sync` has uploaded it.

## Meshes

```toml
[inputs.meshes]
kind = "mesh"
path = "assets/meshes/**/*.mesh"
privacy = "Default"
source = "my-pack"
codegen = { output = "src/shared/MeshIds.luau", style = "nested", strip_extensions = true }
```

Each file is one new `Mesh` asset, sent as it is as `model/x-file-mesh-data`: Roblox's own mesh file, with no `Model` around it. The asset id is the `MeshId`, so a `MeshPart` takes the module's string directly, with no `InsertService` step.

Open Cloud's guide says a `Mesh` upload takes only content downloaded from Roblox's Asset Delivery API. A `version 2.00` file written by another tool was accepted and Approved (measured, 15/12/2026); other versions were not tried. Roblox does not document this format, so a mesh written by your own tool relies on Roblox continuing to accept it: keep a way to upload the same shapes as models.

Before anything is sent, the plan blocks a file whose first line is not `version N.00` for N from 1 to 7, the versions the community documents. Nothing past that line is read: Roblox's importer is the only check that counts.

An uploaded mesh is never updated in place: a changed file is a new content, so a new asset.

`--target local` copies meshes into Studio's content folder, like images and sounds: Studio loads a `.mesh` from there through its `rbxasset://` id.

## Audio quota

Roblox caps audio uploads per account over 30 days: 2,000 for an [ID-verified](https://create.roblox.com/docs/production/publishing/account-verification) account, 100 otherwise, according to its [audio guide](https://create.roblox.com/docs/audio/assets) (its [Open Cloud assets page](https://create.roblox.com/docs/cloud/guides/usage-assets) still lists the older 100 and 10). No API reports what is left. The plan warns when it holds audio uploads; a refusal for the quota stops the run like any other.
