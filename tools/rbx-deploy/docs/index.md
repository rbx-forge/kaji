# rbx-deploy

Declarative deployment for Roblox. Describe an experience in TOML files you commit, and `rbx` makes Roblox match them, env by env.

```sh
rbx place upload --env staging --file build.rbxl   # ship a build
rbx shop sync --env all                            # passes, badges, products everywhere
rbx check --env all                                # exit 2 on drift, for CI
```

[Quick start](quickstart.md){ .md-button .md-button--primary } [Commands](#commands){ .md-button }

**One file per concern.** Places, metadata, live config, passes and right-to-be-forgotten templates each have their own TOML file and lockfile, all keyed by the envs in one `rbxplace.toml`.

**Safe on every push.** Plans before it writes, asks before touching an env marked `confirm`, and `rbx check` gives CI one exit code.

**Typed ids for game code.** Generated Luau modules hand the game the right ids for the universe it runs in.

## Install

=== "mise.toml"

    ```toml
    [tool_alias]
    rbx = "github:rbx-forge/kaji"

    [tools]
    rbx = { version = "latest", version_prefix = "rbx-v" }
    ```

=== "mise commands"

    ```sh
    mise config set tool_alias.rbx "github:rbx-forge/kaji"
    mise use --pin "rbx[version_prefix=rbx-v]"
    ```

Every tool of the repository is released from `rbx-forge/kaji`, rbx-deploy under tags `rbx-vX.Y.Z`, after its command: the alias names the repository and `version_prefix` picks this tool's tags. The command is `rbx`. Archives for every platform are on the [releases page](https://github.com/rbx-forge/kaji/releases). See [Installation](../../../docs/installation.md) for global pins, upgrades and CI.

## Commands

| Command | What it does |
| --- | --- |
| [`init`](init.md) | Create the group, universe and places |
| [`import`](import.md) | Adopt a universe that already exists |
| [`env`](env.md) | Read and edit `rbxplace.toml`, generate an env module |
| [`check`](check.md) | Every tool's check, one exit code; `status` for a person |
| [`place`](place.md) | Upload, download, promote, roll back place files |
| [`meta`](meta.md) | Name, icon, thumbnails, devices, visibility, avatar rules |
| [`config`](config.md) | The live in-experience config |
| [`rtbf`](rtbf.md) | Right-to-be-forgotten deletion templates |
| [`shop`](shop.md) | Passes, badges, developer products, with Luau codegen |
| [`probe`](probe.md) | A raw request to any Open Cloud path |
| [`completions`](completions.md) | Shell completions for `--env` and `--place` |

Not in scope: anything without a file to reconcile from, like acting on a running game or managing API keys. See [What rbx does not do](reference/non-goals.md).

---

A community tool under [MPL-2.0](https://github.com/rbx-forge/kaji/blob/main/tools/rbx-deploy/LICENSE), not affiliated with Roblox Corporation. Source, changelog and contributing guide on [GitHub](https://github.com/rbx-forge/kaji/tree/main/tools/rbx-deploy).
