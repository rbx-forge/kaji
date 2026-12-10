# Quick start

From an empty project to two images uploaded, approved by moderation, their ids in the lock and in a Luau module.

The project in this guide:

```text
my-game/
  assets/images/ui/coin.png
  assets/images/ui/gem.png
```

## 1. Install

=== "mise.toml"

    ```toml
    [tool_alias]
    rbx-assets = "github:rbx-forge/kaji"

    [tools]
    rbx-assets = { version = "latest", version_prefix = "rbx-assets-v" }
    ```

=== "mise commands"

    ```sh
    mise config set tool_alias.rbx-assets "github:rbx-forge/kaji"
    mise use --pin "rbx-assets[version_prefix=rbx-assets-v]"
    ```

## 2. Write the config

In the project root:

```sh
rbx-assets init
```

```text
wrote rbxassets.toml
```

The file holds every default, written out: the names every asset gets, the batch size, the moderation wait, the lock's path. The [Configuration](configuration.md) page describes each one.

## 3. Say what to upload

Describe where the files come from, and add one input for the folder. Both are commented out at the end of the file `init` wrote; uncomment and adjust them:

```toml title="rbxassets.toml"
[sources.my-pack]
name = "My pack"
licence = "CC0-1.0"
url = "https://example.org/my-pack"

[inputs.images]
kind = "image"
path = "assets/images/**/*.png"
bleed = false
privacy = "Default"
source = "my-pack"
codegen = { output = "src/shared/ImageIds.luau", style = "nested", strip_extensions = true }
```

`bleed`, `privacy` and `source` are required: nothing that changes what is sent is implied. The source is recorded with each upload, so [`whois`](commands.md#whois-id) can answer a moderation notice with the pack and its licence.

## 4. Say who uploads

The creator the assets belong to. In a project with an `rbxplace.toml`, its `[owner]`:

```toml title="rbxplace.toml"
[owner]
type = "group"
id = 1234567890
```

Without one, the same table as `[creator]` in `rbxassets.toml`, or `RBX_ASSETS_CREATOR=group:1234567890` in the environment for a repository that keeps ids out of committed files. Upload under the owner the game is published under: an image of one creator does not load in the other's game without a grant or `OpenUse`.

## 5. Give it a key

An Open Cloud API key with `asset:read` and `asset:write`, from the Creator Hub (or [rbx-apikey](../../rbx-apikey/docs/index.md)):

```sh
export RBX_API_KEY="<the key>"
```

or `--api-key` on each command. The key is never printed.

## 6. Read the plan

```sh
rbx-assets sync --dry-run
```

```text
Plan: upload to Roblox for group 1234567890 (from rbxplace.toml), lock section `owner`
Policy: batches of 10; each batch waits for `approved` (at most 600 s)
Names: image assets as "Asset" / "Asset"
  upload  assets/images/ui/coin.png  image no bleed, 1.2 KiB, new, batch 1
  upload  assets/images/ui/gem.png  image no bleed, 1.0 KiB, new, batch 1
Totals: at most 2 upload(s) in 1 batch(es), 2.2 KiB; 0 unchanged (0 approved); 0 blocked; 0 orphan entr(ies) kept

Dry run: nothing was sent. Without --dry-run, `sync` sends at most these uploads, in these batches, and asks first.
```

The header says who the assets will belong to and where that came from: check it, since nothing in the lock can catch a run against the wrong creator. Each file is a line: its path, its kind and recipe (`image no bleed`), its size as sent, why it is uploaded (`new`), and its batch. The totals count the uploads, the batches and the files blocked.

A `blocked` line names a file that cannot be sent and why: an extension the kind does not take, an image over 8000 by 8000 pixels, a file over 20 MB once prepared. Any blocked file stops a real `sync` before it sends anything, so fix them first.

## 7. Upload

```sh
rbx-assets sync
```

It prints the same plan, then asks:

```text
⚠ Upload at most 2 file(s) for group 1234567890, in 1 batch(es)? [y/N]
```

An uploaded asset cannot be deleted, so the default is no. Answer `y`:

```text
Batch 1/1: 2 upload(s)
  uploaded assets/images/ui/coin.png -> 9876543210 (Reviewing)
  uploaded assets/images/ui/gem.png -> 9876543211 (Reviewing)
  waiting for 2 id(s) to be approved...
  9876543210: Reviewing
  9876543211: Reviewing
  ...
  9876543210: Approved
  9876543211: Approved
wrote src/shared/ImageIds.luau
Done: every batch sent and settled.
```

Each id is written to `rbxassets.lock.toml` as soon as Roblox gives it, and each state as it is read, so a stopped run loses nothing.

### Waiting for moderation

With `wait = "approved"` (the default), each batch waits until Roblox says `Approved` for every new id before the next batch is sent. Its states are read again and again, less often as time passes, for at most `timeout_secs` (600 by default) per batch.

- **A batch takes longer than that.** The run stops and exits 1:

    ```text
    2 asset(s) still in review after the wait: 9876543210, 9876543211. They stay `Reviewing` in the lock; the next sync reads them first.
    ```

    Nothing is lost. Check on them with `rbx-assets moderation`, which reads every entry not yet `Approved` again and exits 2 while any is left. Or run `rbx-assets sync` again: it starts by reading them (`Reading 2 pending entr(ies) first...`), waits for them as for a batch, then goes on.

- **Moderation rejects one.** The run stops at once, sends no further batch, and names the file:

    ```text
    moderation rejected asset 9876543210 (assets/images/ui/coin.png; hash <hash>). The API gives no reason. ...
    ```

    Replace the file, then `rbx-assets forget <hash>`, and `sync` again. Until then every `sync` refuses to run. Up to a batch's size of uploads are in flight when one is rejected, so `[batching] size` is what caps the cost of a bad batch.

- **You would rather not wait.** `wait = "operation"` only waits for each upload to finish, and accepts `Reviewing`. `check` still refuses an entry that is not `Approved`, so run `moderation` before you publish.

## 8. What it wrote

The lock, one line per content, keyed by the BLAKE3 of the file's bytes (see [The lock](lock.md)):

```toml title="rbxassets.lock.toml"
version = 1

[creators.owner]
"aaaabbbbccccddddeeeeffff0000111122223333444455556666777788889999" = { id = 9876543210, kind = "image", bleed = false, moderation = "Approved", since = "2026-01-02", uploaded = "2026-01-02", path = "assets/images/ui/coin.png", source = "my-pack" }
```

The module, keyed by path from the folder before the first wildcard of `path`:

```lua title="src/shared/ImageIds.luau"
-- Generated by rbx-assets from rbxassets.toml and its lock. Do not edit:
-- run `rbx-assets codegen` instead.
local ImageIds = {
	ui = {
		coin = "rbxassetid://9876543210",
		gem = "rbxassetid://9876543211",
	},
}

return ImageIds
```

Commit both: every asset carries the same neutral name, so the lock is the only map from an id back to a file.

## 9. Gate the publish

```sh
rbx-assets check
```

```text
✓ every file is uploaded and approved, every module is current.
```

`check` reads only local files and needs no key. It exits 2, with what to do, while a file has no id, an entry is not `Approved`, or a module is stale. Add it to CI.

From here, a new or changed file is one more `sync`: a file whose bytes are already in the lock is never uploaded again, even renamed.
