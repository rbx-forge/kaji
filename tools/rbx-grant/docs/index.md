# rbx-grant

Grant a Roblox universe permission to use assets by id: audio or video uploaded by another account or by one of your groups, for a game that is not theirs.

```sh
rbx-grant 1234567890 --universe-id 9876543210 --dry-run   # the plan, nothing sent
rbx-grant 1234567890 --universe-id 9876543210             # asks, then grants
rbx-grant --env prod --yes                                # rbxgrant.toml's list, no question
```

[Quick start](quickstart.md){ .md-button .md-button--primary } [Command and flags](commands.md){ .md-button } [Configuration](configuration.md){ .md-button } [Troubleshooting](troubleshooting.md){ .md-button }

!!! warning "A grant cannot be revoked"

    Roblox's documentation says so, and there is no call to take one back. The tool lists what it will grant and asks before sending; `--dry-run` shows the plan without sending anything.

**Every asset's outcome, from the body.** Roblox answers `200` to a request where some assets failed. Each asset is read from the answer, never from the status.

**Safe to run again.** A grant already in place is accepted again without change, so a run stopped halfway is finished by the same command.

**Batched.** At most 50 assets per request, the most Roblox takes, one request after another.

## When to reach for it

A game uses an asset it does not own: a sound from the studio's other group, a video uploaded by a team member's account. Imported audio starts out restricted, and so do images, decals and meshes whose owner has Asset Privacy on: such an asset only plays in a universe it was granted to. `rbx-grant` sends that grant from the command line, for one asset or a project's whole list in `rbxgrant.toml`.

The grant needs a **user's** Open Cloud API key with the `asset-permissions:write` scope, and that user needs rights on the assets and edit access to the universe. A game's own deploy key is usually the wrong one: see [The key](commands.md#the-key).

## Install

=== "mise.toml"

    ```toml
    [tool_alias]
    rbx-grant = "github:rbx-forge/kaji"

    [tools]
    rbx-grant = { version = "latest", version_prefix = "rbx-grant-v" }
    ```

=== "mise commands"

    ```sh
    mise config set tool_alias.rbx-grant "github:rbx-forge/kaji"
    mise use --pin "rbx-grant[version_prefix=rbx-grant-v]"
    ```

Every tool of the repository is released from `rbx-forge/kaji` under tags `<tool>-vX.Y.Z`: the alias names the repository and `version_prefix` picks this tool's tags. Archives for Linux x86_64, Windows x86_64 and macOS Apple Silicon, with a `SHA256SUMS`, are on the [releases page](https://github.com/rbx-forge/kaji/releases). To build from source instead, with Rust 1.88 or newer:

```sh
cargo install --git https://github.com/rbx-forge/kaji rbx-grant --locked
```

## In 30 seconds

```sh
export RBX_API_KEY=...   # a user's key with asset-permissions:write
rbx-grant 1234567890 1234567891 --universe-id 9876543210
```

```text
2 asset id(s) from the command line.
Plan: grant universe 9876543210 permission to use 2 asset(s), with their dependencies, in 1 request.
  1234567890
  1234567891
⚠ Grant universe 9876543210 permission to use 2 asset(s)? A grant cannot be revoked. [y/N]
  ✓ 1234567890 granted
  ✓ 1234567891 granted

Done: 2 granted
```

## Read next

- [Quick start](quickstart.md): a project's list of sounds granted to its universe, end to end.
- [Command and flags](commands.md): every flag, the key, the output, `--json`, exit codes.
- [Configuration](configuration.md): `rbxgrant.toml`, and `rbxplace.toml` for `--env`.
- [Troubleshooting](troubleshooting.md): each error message, its cause and its fix.

---

A community tool under [MPL-2.0](https://github.com/rbx-forge/kaji/blob/main/tools/rbx-grant/LICENSE), not affiliated with Roblox Corporation. Source and changelog on [GitHub](https://github.com/rbx-forge/kaji/tree/main/tools/rbx-grant).
