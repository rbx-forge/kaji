# rbx-assets

Upload a Roblox game's images, sounds and models through Open Cloud, once per content, in batches whose moderation is awaited before the next one, and record every id in a lock file you commit.

```sh
rbx-assets init                 # write rbxassets.toml, every default spelled out
rbx-assets sync --dry-run       # the plan: what would be uploaded, in which batches
rbx-assets sync                 # ask, upload, wait for moderation, write the id modules
rbx-assets check                # offline publish gate for CI: exit 2 if anything is not ready
```

[Quick start](quickstart.md){ .md-button .md-button--primary } [Configuration](configuration.md){ .md-button } [Commands](commands.md){ .md-button } [The lock](lock.md){ .md-button } [Troubleshooting](troubleshooting.md){ .md-button }

**Once per content.** A file is keyed by the BLAKE3 of its bytes: a renamed file keeps its id, two identical files share one asset.

**Moderated batches.** Each batch's moderation is awaited before the next is sent, and the run stops at the first rejection. The batch size caps what one bad batch can cost the account.

**A neutral name.** Every asset is uploaded under the same configured name, never the file name.

**A plan first.** `sync --dry-run` prints exactly what `sync` sends, at most: a rejection stops the run partway.

## Install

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

Every tool of the repository is released from `rbx-forge/kaji` under tags `<tool>-vX.Y.Z`: the alias names the repository and `version_prefix` picks this tool's tags. Archives for every platform, with a `SHA256SUMS`, are on the [releases page](https://github.com/rbx-forge/kaji/releases).

## Quick start

1. `rbx-assets init` in the project root writes `rbxassets.toml`. Describe where your files come from under `[sources]`, and add one `[inputs.<name>]` per folder of files (see [Configuration](configuration.md)).
2. Give it an Open Cloud API key with `asset:read` and `asset:write`, in `RBX_API_KEY` or `--api-key`.
3. Say who uploads: `[owner]` in `rbxplace.toml` (with `--env` for an env's own owner), `[creator]` in `rbxassets.toml`, or `RBX_ASSETS_CREATOR=group:<id>`.
4. `rbx-assets sync --dry-run`, read the plan, then `rbx-assets sync`.
5. Commit `rbxassets.lock.toml` and the generated modules. Add `rbx-assets check` to CI.

The [Quick start](quickstart.md) walks through the same steps on a real project, moderation waits included. When a command stops, [Troubleshooting](troubleshooting.md) gives the cause and the fix for each message.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Done, or nothing to act on |
| 1 | An error, a refusal, or a `sync` stopped partway (rejection, timeout, failed upload) |
| 2 | `check`, `codegen --check`, `moderation` or `whois` found something to act on |

---

A community tool under [MPL-2.0](https://github.com/rbx-forge/kaji/blob/main/tools/rbx-assets/LICENSE), not affiliated with Roblox Corporation. Source and changelog on [GitHub](https://github.com/rbx-forge/kaji/tree/main/tools/rbx-assets).
