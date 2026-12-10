# rbx-open

Open a Roblox place in Studio, or join it in the Roblox client, from the command line: by its name in `rbxplace.toml`, by id, from a file on disk, or as a new place from a template.

```sh
rbx-open prod main            # a place named in rbxplace.toml
rbx-open --place-id 123456789 # by id, in any folder
rbx-open game.rbxl            # a place file on disk
rbx-open --new --baseplate    # a new place, nothing created on Roblox
rbx-open prod main --play     # join it in the Roblox client instead
```

[Quick start](quickstart.md){ .md-button .md-button--primary } [Commands](commands.md){ .md-button } [rbxplace.toml](configuration.md){ .md-button } [Troubleshooting](troubleshooting.md){ .md-button }

**Places by name.** `rbx-open prod main` reads the id from the project's `rbxplace.toml`, the file rbx-deploy uses, so nobody copies ids around.

**No credential.** No option takes one. Opening by id or by file makes no network call; listing a universe's places or Studio's templates uses endpoints that answer without one.

**One target per run.** A place file, `--new`, `--place-id`, `--universe-id` or `<env> <place>`: two targets that contradict each other are refused rather than one winning silently.

## When to reach for it

- Opening the right place of the right env from a terminal or a script, without looking up its id in the Creator Hub.
- Opening a place of a universe you only have the id of: `--universe-id` lists its places.
- Starting a throwaway place from Studio's templates without clicking through Studio's start page.
- Joining a published place in the client for a quick test, with `--play`.

## Install

=== "mise.toml"

    ```toml
    [tool_alias]
    rbx-open = "github:rbx-forge/kaji"

    [tools]
    rbx-open = { version = "latest", version_prefix = "rbx-open-v" }
    ```

=== "mise commands"

    ```sh
    mise config set tool_alias.rbx-open "github:rbx-forge/kaji"
    mise use --pin "rbx-open[version_prefix=rbx-open-v]"
    ```

Every tool of the repository is released from `rbx-forge/kaji` under tags `<tool>-vX.Y.Z`: the alias names the repository and `version_prefix` picks this tool's tags. Archives for Windows, macOS (Apple silicon) and Linux, with a `SHA256SUMS`, are on the [releases page](https://github.com/rbx-forge/kaji/releases).

## Requirements

Roblox Studio installed (or the Roblox app, for `--play`), on Windows or macOS. On Linux the link goes to `xdg-open`, so it works wherever something has registered the `roblox-studio:` scheme, and under WSL it reaches Studio on the Windows side.

---

A community tool under [MPL-2.0](https://github.com/rbx-forge/kaji/blob/main/tools/rbx-open/LICENSE), not affiliated with Roblox Corporation. Source and changelog on [GitHub](https://github.com/rbx-forge/kaji/tree/main/tools/rbx-open).
