# Installation

Every tool installs on its own, with [mise](https://mise.jdx.dev): a tool manager that downloads a release for your platform, puts it on your `PATH`, and records which version a project uses in a file you commit. Nothing here needs Rust, Node or any other runtime.

## Get mise

Follow mise's [getting started guide](https://mise.jdx.dev/getting-started.html). It installs `mise` itself and hooks it into your shell (`mise activate`), which is what puts the tools you pin on your `PATH`. Check it works:

```sh
mise --version
```

## Two ways a tool is released today

The tools are moving into this repository one by one. Until a tool has had its first release from here, its releases still come from its own repository, now archived, and its install command names that repository.

| Released from | Tools | Install form |
| --- | --- | --- |
| [rbx-forge/kaji](https://github.com/rbx-forge/kaji/releases), tags `<tool>-vX.Y.Z` | rbx-assets, rbx-flags | an alias plus `version_prefix` |
| its own repository, `github:rbx-forge/<tool>` | rbx-deploy, rbx-apikey, rbx-ops, rbx-questionnaire, rbx-download, rbx-grant, rbx-open, rbx-account | the repository name |

A tool's first release from kaji moves it to the alias form, and its page then shows the new lines. rbx-observe documents its own install for now: see [its page](../tools/rbx-observe/README.md#install).

### Tools released from kaji

Every tool of this repository is released from `rbx-forge/kaji`, so mise needs two things: an alias that names the repository, and `version_prefix`, which picks this tool's tags out of everybody's. In a project's `mise.toml`:

```toml
[tool_alias]
rbx-assets = "github:rbx-forge/kaji"

[tools]
rbx-assets = { version = "latest", version_prefix = "rbx-assets-v" }
```

Or from the command line, which writes the same two entries with the version pinned:

```sh
mise config set tool_alias.rbx-assets "github:rbx-forge/kaji"
mise use --pin "rbx-assets[version_prefix=rbx-assets-v]"
```

For rbx-flags, replace `rbx-assets` with `rbx-flags` in every line, the prefix included (`rbx-flags-v`). rbx-flags ships a Windows build only.

`mise config set` edits the highest-precedence config file loaded in the current directory. In a project that also has a `mise.local.toml`, that is the local file, which is not committed: write the `[tool_alias]` block into `mise.toml` by hand there.

### Tools still released from their own repository

```sh
mise use --pin github:rbx-forge/rbx-deploy
```

The same line works for every tool in the second row of the table above: replace `rbx-deploy` with the tool's name. rbx-deploy is the one whose command differs from its name: it installs `rbx`.

## Per project or for the whole machine

**Per project** is the default and the recommended form. Run `mise use` at the root of the game's repository: it installs the tool and writes it into the project's `mise.toml`, creating the file if there is none. `--pin` writes the exact version that was resolved:

```toml
[tools]
"github:rbx-forge/rbx-deploy" = "0.22.2"
```

Commit `mise.toml`. Every machine that runs `mise install` in the repository, and every CI job, then gets the same version, and moving to a new one is a commit someone can review.

**For the whole machine**, add `-g`: the pin goes into mise's global config (`~/.config/mise/config.toml` by default) and the tool works in every directory.

```sh
mise use -g --pin github:rbx-forge/rbx-deploy
```

A tool released from kaji needs its alias in the global config too:

```sh
mise config set -g tool_alias.rbx-assets "github:rbx-forge/kaji"
mise use -g --pin "rbx-assets[version_prefix=rbx-assets-v]"
```

Inside a project that pins the same tool, the project's version wins over the global one.

### The lockfile

`mise.lock`, beside `mise.toml`, records what each pin resolved to and, for every platform, the download URL and its checksum. mise does not create one until it is turned on, in the project's `mise.toml`:

```toml
[settings]
lockfile = true
```

`mise lock` then writes it without installing anything, and `mise use`, `mise install` and `mise upgrade` keep it current. Commit it next to `mise.toml`. `mise install --locked` installs exactly what it records and fails on a tool it does not list.

## In a game's CI

A CI runner has no global mise config: it reads only what the repository commits. So a pin made with `-g` on your machine does not exist there, and neither does a global `[tool_alias]`. A game's `mise.toml` has to carry every tool its workflows run, with the alias block of each tool released from kaji:

```toml
[tool_alias]
rbx-assets = "github:rbx-forge/kaji"

[tools]
"github:rbx-forge/rbx-deploy" = "0.22.2"
rbx-assets = { version = "0.2.0", version_prefix = "rbx-assets-v" }
```

On GitHub Actions, [`jdx/mise-action`](https://github.com/jdx/mise-action) installs them; when a `mise.lock` is committed, it installs with `--locked`, so a tool written into `mise.toml` by hand, with no `mise lock` after it, fails the job:

```yaml
steps:
  - uses: actions/checkout@v7
  - uses: jdx/mise-action@v5
  - run: rbx check --offline
```

## Upgrading

A pinned version does not move by itself. To see which pins have a newer release:

```sh
mise outdated --bump
```

To move one, which installs it and rewrites the version in `mise.toml` (and in `mise.lock` when it is on):

```sh
mise upgrade --bump github:rbx-forge/rbx-deploy
```

A tool released from kaji goes by its alias: `mise upgrade --bump rbx-assets`. Running the install line again does the same: `mise use --pin github:rbx-forge/rbx-deploy` (with `-g` for a global pin) resolves the newest release and writes it over the old one.

## Checking the version

Every tool answers `--version`:

```sh
rbx --version
rbx-apikey --version
```

It prints the command's name and version, such as `rbx-apikey 0.5.1`. `mise ls` lists every tool mise has installed, and which config file asked for each.

## Shell completions

Only rbx-deploy ships them: `rbx completions <shell>` writes a script for bash, zsh, fish or PowerShell, and `--env` and `--place` then complete with the names in the `rbxplace.toml` of the directory you are in. Where each script goes is on [rbx completions](../tools/rbx-deploy/docs/completions.md).

## Without mise

Each release also publishes one archive per platform with a `SHA256SUMS`. Each tool's page links its releases, and most show a build from source with Cargo.
