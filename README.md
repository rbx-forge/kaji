# kaji

Command-line tools for Roblox developers, built from one repository. Each tool installs and runs on its own; pick the one for the job.

Documentation for every tool: <https://rbx-forge.github.io/kaji/>.

| Tool | What it does |
|---|---|
| [rbx-deploy](tools/rbx-deploy/README.md) | `rbx`: describe an experience in TOML files you commit, and make Roblox match them, env by env. |
| [rbx-ops](tools/rbx-ops/README.md) | Operate a live experience: servers, players, data, messages, secrets and ad campaigns. |
| [rbx-apikey](tools/rbx-apikey/README.md) | Declare Open Cloud API keys in a file, keep Roblox in step with it, and find out why a key does not work. |
| [rbx-open](tools/rbx-open/README.md) | Open a place in Studio, or join it in the client, by name, id, file or template. |
| [rbx-account](tools/rbx-account/README.md) | Switch the account Studio, or the Player, is signed in as, without opening either. |
| [rbx-grant](tools/rbx-grant/README.md) | Grant a universe permission to use assets by id, such as audio uploaded by another account. |
| [rbx-assets](tools/rbx-assets/README.md) | Upload a game's images, sounds and models once per content, in moderated batches, and record their ids in a lock file. |
| [rbx-download](tools/rbx-download/README.md) | Download assets by id: images, audio, meshes, models, animations, places and more. |
| [rbx-flags](tools/rbx-flags/README.md) | Set Roblox Studio's local fast flags and beta features from a file the project commits. |
| [rbx-observe](tools/rbx-observe/README.md) | Read the public storefront of an experience: passes, products, prices, badges and their asset ids. |
| [rbx-questionnaire](tools/rbx-questionnaire/README.md) | Declare, review and submit an experience's content questionnaire, which decides its age rating. |
| [rbx-core](tools/rbx-core/README.md) | The library the tools share. Not a tool: nothing to install. |

## Install

Each tool is released on its own, with its own changelog and binaries for Windows, macOS and Linux, from its own repository `rbx-forge/<tool>`. With [Rokit](https://github.com/rojo-rbx/rokit):

```sh
rokit add rbx-forge/rbx-ops
```

With [mise](https://mise.jdx.dev):

```sh
mise use --pin github:rbx-forge/rbx-ops
```

Replace `rbx-ops` with the tool you want. rbx-deploy's command is `rbx`, which Rokit needs to be told: `rokit add rbx-forge/rbx-deploy rbx`. rbx-account and rbx-flags are Windows only. More in [Installation](https://rbx-forge.github.io/kaji/installation/).

## Layout

- `tools/<tool>/`: one tool, with its README, CHANGELOG, docs and crates.
- `tools/rbx-core/`: the library every tool builds on.
- `docs/`: the landing page of the documentation site.

One Cargo workspace covers every tool. Build and test one tool at a time with `-p <crate>`.

## Releasing

A release is cut by hand, per tool: date the `## [Unreleased]` section of its `CHANGELOG.md`, bump the version of the crate that ships the binary, and push an annotated `<binary>-vX.Y.Z` tag. Before releasing, run `scripts/release-plan.sh` or read the `Release plan` issue, which `release-plan.yml` refreshes on every push to `main` and every Monday. Both say, for each tool, which commits landed since its last tag in its own code, in a crate it depends on (`tools/rbx-core/` first of all) and in `Cargo.lock` for a package it links, and whether its Unreleased section has entries.

A tool whose rbx-core changed needs a release even when its own code did not, because the binary people install is built from rbx-core's code. Give it a changelog line that says so, such as "Built on rbx-core with the fix for X." The plan reports it as `release due` until it is tagged.

## Licence

[MPL-2.0](LICENSE), for every tool.
