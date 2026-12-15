# Troubleshooting

An error is printed on stderr as `Error: <message>`, followed by a `Caused by:` list when it has causes, and the command exits 1. Under `--json` the same text is the `error` field of the one document on stdout. The messages below are quoted as the tool prints them; `<...>` stands for what varies.

## The config

### `` reading rbxassets.toml (run `rbx-assets init` to write one) ``

**Cause:** there is no `rbxassets.toml` in the current folder, or at the path `--config` names.

**Fix:** run from the project root, pass `--config`, or write one with `rbx-assets init`.

### `reading rbxassets.toml` caused by `unknown field` or `missing field`

**Cause:** an unknown key is refused, so a typo is an error rather than a setting silently ignored; and a required key is missing. The cause names the key and the line.

**Fix:** correct the key. Every table and key is on the [Configuration](configuration.md) page. `init --force` writes a fresh file with every default, replacing the one there.

### `rbxassets.toml already exists; pass --force to replace it`

**Cause:** `init` never overwrites a config on its own.

**Fix:** pass `--force` to replace it, or edit the file you have.

### `` [inputs.<name>] names source `<id>`, which no [sources.<id>] describes ``

**Cause:** every input names its source, and the source must be described. A `[[source_rules]]` entry naming an undescribed source gets the same refusal.

**Fix:** add the `[sources.<id>]` table, with at least `name` and `licence`.

### `[inputs.<name>] holds model files, and no [naming.model] table names them`

**Cause:** a config written before rbx-assets 0.2.0 has no `[naming.model]`, and its first model input needs one. The same holds for any kind without a `[naming]` table, such as `[naming.mesh]` in a config written before 0.3.0.

**Fix:** add the table:

```toml
[naming.model]
display_name = "Asset"
description = "Asset"
```

### `` [inputs.<name>] has `existing` ids and no `codegen` table: they feed codegen only ``

**Cause:** `existing` ids only ever reach the input's module, and this input writes none.

**Fix:** give the input a `codegen` table, or remove `existing`.

### `` [inputs.<name>] `` caused by `` unknown asset kind `<kind>`; known kinds: audio, image, mesh, model ``

**Cause:** `kind` is not one of the kinds this tool uploads.

**Fix:** use `image`, `audio`, `model` or `mesh`. Animations and videos are not uploaded.

### `` input `<name>` `` caused by `` image inputs must set the `bleed` option, to true or false ``

**Cause:** `bleed` decides the bytes sent for an image, so it is never implied.

**Fix:** add `bleed = false` (the file as it is) or `bleed = true` (transparent pixels filled from their neighbours, re-encoded as PNG).

### `` input `<name>` `` caused by `` `bleed` does not apply to audio files `` (or `model files`, `mesh files`)

**Cause:** `bleed` is an image option, refused on the other kinds.

**Fix:** remove `bleed` from the input.

### `[naming]` caused by `` `<text>` names the platform; Roblox refuses its own brand in API key names, so it is kept out of asset names too: use a neutral word such as `Image` ``

**Cause:** a display name or description contains `roblox` or `rbx`, in any case. Roblox refuses its own brand in API key names, so the tool keeps it out of asset names too. `the display name is empty` and `the description is over 1000 characters` come from the same check.

**Fix:** use a neutral word, the same for every asset of the kind.

### `[batching] size must be at least 1` and `[inputs.<name>] batch_size must be at least 1`

**Cause:** a batch of 0 would send nothing.

**Fix:** set a size of 1 or more.

### `` `<project>` is not a usable local project name: letters, digits, `-` and `_` only ``

**Cause:** `[local] project` names a folder in Studio's content folder, and holds another character.

**Fix:** keep to letters, digits, `-` and `_`.

## The creator

### `no creator to upload for: set [owner] in rbxplace.toml, [creator] in rbxassets.toml, or RBX_ASSETS_CREATOR=group:<id>`

**Cause:** none of the three sources gives a creator. `sync --dry-run` still prints the plan, with the creator `unresolved`; a real `sync` stops here.

**Fix:** set one of the three (see [`[creator]`](configuration.md#creator)).

### `` the creator is `group:0`, from <source>: 0 is not a group id, so nothing is planned. Give it a real id there (an unset value reads as 0) ``

**Cause:** the creator's id is 0, which is how an unset value reads, never a real owner. `<source>` is where it came from: `$RBX_ASSETS_CREATOR`, the path of `rbxplace.toml`, or `[creator] in rbxassets.toml`. Refused when the plan is built, `--dry-run` included.

**Fix:** put the real id at that source.

### `` RBX_ASSETS_CREATOR must read `group:<id>` or `user:<id>` ``

**Cause:** the variable is set, and not in that shape. `` RBX_ASSETS_CREATOR: `<id>` is not an id `` and `` RBX_ASSETS_CREATOR: `<kind>` is neither `group` nor `user` `` are the same refusal, more precisely.

**Fix:** set it to `group:<id>` or `user:<id>`, or unset it.

### `--env needs rbxplace.toml, which does not exist here`

**Cause:** `--env` names an environment of `rbxplace.toml`, and there is no such file at `--places` (default: the current folder).

**Fix:** run from the project root, pass `--places`, or drop `--env`.

### `` rbxplace.toml declares no env `<env>` ``

**Cause:** the file has no environment of that name.

**Fix:** pass one the file declares.

## The key

### `Roblox Open Cloud API key required. Pass --api-key or set RBX_API_KEY.`

**Cause:** the command reads Roblox (`sync` with something to upload or to read again, `rename`, `check --live`) and has no key. An empty or blank `RBX_API_KEY` is no key.

**Fix:** set `RBX_API_KEY`, or pass `--api-key`. `moderation` and `whois` run without one, from the lock and the public endpoints only.

### ``Roblox refused <what>: the key needs `asset:write`.`` (or `asset:read`)

**Cause:** Roblox answered 403. The key does not carry the scope the call needs: `asset:write` to upload or rename, `asset:read` to read an asset's state.

**Fix:** give the key both `asset:read` and `asset:write`, or load the key you meant.

## Before anything is sent

### `<n> file(s) cannot be sent, so nothing is:`

**Cause:** the plan blocks at least one file, listed under the message with its reason. One blocked file stops the whole run before the first upload. The reasons:

| Reason | Fix |
|---|---|
| `` `.<ext>` is not a <kind> file this tool uploads (<extensions>) `` | Narrow the input's `path` to the extensions of its kind |
| `<w>x<h> is over the 8000x8000 Roblox takes` | Scale the image down |
| `prepared, it is <n> bytes, over the 20000000 bytes Roblox takes for <kind> files` | Make the file smaller. A bled JPEG is re-encoded as PNG and can grow |
| `` the same content is wanted by input `<a>` (...) and input `<b>` (...); one content is one asset, so the two must agree `` | Give both inputs the same kind and `bleed`, or remove the duplicate file |
| `` the lock records this content as <kind> asset <id>, and input `<name>` wants it as <kind>: forget the entry to upload it again as <kind> `` | `rbx-assets forget <hash or path>`, then `sync` |
| `asset <id> was rejected by moderation` | Replace the file, then `rbx-assets forget <hash>` |
| A model reason (not a Roblox model, holds no instance, an animation, a glTF referring to another file) | See [Models](configuration.md#models) |

### `warning: the selection matched no input and no file for: <values>`

**Cause:** an `--only` or `--only-from` value is neither an input name nor a glob matching a file. Paths are relative to the current folder.

**Fix:** check the value. The run goes on with what did match.

### `` --only-from lists no path (blank lines and `#` comments do not count) ... ``

**Cause:** the `--only-from` file (or stdin) holds no path. An empty selection would mean every file, the opposite of what the list was for.

**Fix:** check what wrote the list. An unreadable list stops the run with `reading --only-from <file>`.

### `refusing to upload without a confirmation: an uploaded asset cannot be deleted, and this run has nobody to ask (no terminal, or --json). Pass --yes, or --dry-run to see the plan.`

**Cause:** `sync` asks before uploading, and this run cannot ask: no terminal, `--json`, or `--only-from -` reading stdin.

**Fix:** read the plan with `--dry-run`, then pass `--yes`.

### `Aborted.`

**Cause:** you answered no to the upload question. Nothing was sent.

**Fix:** none needed.

### `<path> changed since the plan was made; build the plan again`

**Cause:** a file's bytes differ from the hash in the plan: it was edited between the plan and the send, or a `--plan` file is older than the working tree.

**Fix:** build the plan again (`sync --dry-run`, or `--plan-out` once more), and send that one.

### `<n> upload(s) of this plan are already in the lock, so the plan is older than the lock and sending it would upload them twice. ...`

**Cause:** a `--plan` file was replayed after its run, or after another run uploaded the same content.

**Fix:** build the plan again.

### `` <plan> was made for lock section `<a>`, and this run writes `<b>` ``

**Cause:** the plan was built for another creator's lock section (another `--env`, or another owner).

**Fix:** run with the same `--env` as the plan, or build the plan again.

### `<plan> is a plan of format <n>, and this build reads format <m>: build the plan again`

**Cause:** the plan was saved by another version of rbx-assets.

**Fix:** build the plan again with this version.

## During a sync

### `moderation rejected asset <id> (<paths>; hash <hash>). The API gives no reason. ...`

**Cause:** Roblox's moderation rejected one upload. The run stopped and sent no further batch; every id so far is in the lock. Until the entry is gone, every `sync` refuses to run.

**Fix:** replace the file, then `rbx-assets forget <hash>`, and `sync` again.

### `` <n> asset(s) still in review after the wait: <ids>. They stay `Reviewing` in the lock; the next sync reads them first. ``

**Cause:** a batch was not approved within `[batching] timeout_secs`. Not a failure of the uploads: Roblox has not decided yet.

**Fix:** wait. `rbx-assets moderation` reads them again (exit 2 while any is left), and the next `sync` reads them before it sends anything. A longer `timeout_secs`, or `wait = "operation"`, waits differently (see [`[batching]`](configuration.md#batching)).

### `<paths> may have been uploaded; no further batch was sent. <error>`

**Cause:** the upload failed after a network error or a 5xx, and Roblox may have created the asset anyway. It is not sent again, so as not to risk a duplicate that cannot be deleted.

**Fix:** look for the asset in the Creator Hub before you `sync` again. If it is not there, `sync` again. If it is, know that the lock does not hold its id, so the next `sync` uploads the file as a second asset.

### `<paths> was refused; no further batch was sent. <error>`

**Cause:** Roblox refused the upload outright. `<error>` is Roblox's answer: a missing scope, the audio quota, a file Roblox would not take. `Roblox reported the upload as failed: <error>` is the same, reported when the upload's operation finished.

**Fix:** read Roblox's answer. For audio, the plan warns about the quota: 2,000 uploads over 30 days for an ID-verified account, 100 otherwise (see [Audio quota](configuration.md#audio-quota)).

### `<path> changed during the run; nothing more was sent. The ids so far are in the lock`

**Cause:** the file was edited after its batch began.

**Fix:** `sync` again: the new content is a new upload.

### `reading the moderation state of asset <id>; it is not taken as approved`

**Cause:** reading an id's state failed with a refusal, not a 429 or a 5xx (those are read again on the next round).

**Fix:** read the cause under it, often a missing `asset:read` scope. The id is in the lock: `rbx-assets moderation` reads it again.

### `another run has been writing the lock for <n> s (<lock>.guard exists); if no other run is going, delete that file and any `.takeover` beside it`

**Cause:** each write to the lock holds `<lock>.guard` while it merges. Another run holds it, or a run that died left it behind.

**Fix:** let the other run finish. If none is running, delete the guard file and any `.takeover` file beside it.

### `asset <id> was created for <path> but the lock could not be written`

**Cause:** the upload succeeded and writing its id to the lock failed. The cause under it says why.

**Fix:** fix the cause (a read-only file, a full disk). The asset exists on Roblox and the lock does not hold its id, so the next `sync` uploads the file as a second asset: note the id from the message.

## The modules

### `` <n> file(s) have no id yet, so the modules were not written: <paths>. Run `rbx-assets sync` first. ``

**Cause:** `codegen` (or a `sync` that did not reach every file) refuses to write a module that would miss ids.

**Fix:** `rbx-assets sync`, then `rbx-assets codegen`.

### `` <n> module(s) stale, <m> file(s) without an id: run `rbx-assets codegen` after `rbx-assets sync` ``

**Cause:** `codegen --check` found a module that differs from what the lock gives. Exit code 2.

**Fix:** run the two commands it names, and commit the modules.

### `no module to compare`

**Cause:** `codegen --check` ran on a config where no input has a `codegen` table.

**Fix:** add a `codegen` table to an input, or drop the check.

## The local target

### `the local target needs a [local] table in rbxassets.toml (project, content_dir)`

**Fix:** add the table `init` writes (see [`[local]`](configuration.md#local)).

### `finding Studio's content folder: name it with --content-dir or [local] content_dir`

**Cause:** `content_dir = "auto"` asks the Studio install, and none was found (`no Roblox Studio install found`), or the folder named does not exist (`the content folder <dir> does not exist`).

**Fix:** pass `--content-dir`, or set `[local] content_dir` to the folder.

### `<n> file(s) are blocked; nothing was copied`

**Cause:** a file cannot be copied. A model never uploaded is the usual one: Studio loads a model by asset id only, so a model needs a cloud `sync` before a local one.

**Fix:** read the plan's `blocked` lines, and run a cloud `sync` for models.

### `--only and --only-from do not apply to --target local: ...` and `--plan and --plan-out are for the cloud target`

**Cause:** a local run copies every file again, and has no saved plan.

**Fix:** drop those flags from the local run.

## The lock

### `<lock> was written by a newer version of the tool that wrote it (lockfile version <n>); this build understands version <m>.`

**Cause:** a newer rbx-assets wrote the lock in a format this version does not know. It refuses rather than drop what it cannot read.

**Fix:** update rbx-assets.

### `` lock section `<label>` has no entry for <target>; nothing was changed ``

**Cause:** `forget` found no entry for one of its targets in this run's lock section. Nothing is forgotten unless every target has an entry.

**Fix:** check the hash or path, and the `--env` (it picks the section). A path is hashed as it is now: after the file was replaced, forget by the hash the rejection printed.

### `` `<target>` is neither a hash nor a readable file ``

**Cause:** a `forget` target is not 64 hex characters and not a file under the project root.

**Fix:** pass the hash, or the path of the file.
