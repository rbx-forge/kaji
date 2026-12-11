# Installation

Every tool installs on its own, with [Rokit](https://github.com/rojo-rbx/rokit) or [mise](https://mise.jdx.dev): tool managers that download a release for your platform, put it on your `PATH`, and record which version a project uses in a file you commit. Nothing here needs Rust, Node or any other runtime.

## Get Rokit or mise

Pick one.

Follow Rokit's [installation guide](https://github.com/rojo-rbx/rokit#installation), or mise's [getting started guide](https://mise.jdx.dev/getting-started.html). mise also hooks itself into your shell (`mise activate`), which is what puts the tools you pin on your `PATH`. Check it works:

```sh
rokit --version
```

```sh
mise --version
```

## Install a tool

Each tool's own repository, `rbx-forge/<tool>`, carries its releases: one archive per platform and a `SHA256SUMS`. Both managers read it. In a project:

=== "Rokit"

    ```sh
    rokit add rbx-forge/rbx-ops
    ```

=== "mise"

    ```sh
    mise use --pin github:rbx-forge/rbx-ops
    ```

For another tool, replace `rbx-ops` with the tool's name. rbx-deploy is the one whose command differs from its name: the command is `rbx`, and Rokit needs to be told so:

=== "Rokit"

    ```sh
    rokit add rbx-forge/rbx-deploy rbx
    ```

=== "mise"

    ```sh
    mise use --pin github:rbx-forge/rbx-deploy
    ```

rbx-account and rbx-flags ship a Windows build only.

### Where the releases come from

Each tool is built and released in [`rbx-forge/kaji`](https://github.com/rbx-forge/kaji/releases), under the tag `<binary>-vX.Y.Z` (`rbx-vX.Y.Z` for rbx-deploy, after its command). The same archives are then copied to the tool's own repository under `vX.Y.Z`, which is what the commands above read.

mise can also read kaji directly. It needs an alias that names the repository, and `version_prefix`, which picks the tool's tags out of everybody's:

```toml
[tool_alias]
rbx-ops = "github:rbx-forge/kaji"

[tools]
rbx-ops = { version = "latest", version_prefix = "rbx-ops-v" }
```

## Per project or for the whole machine

**Per project** is the default and the recommended form. Run the install command at the root of the game's repository: it installs the tool and writes it into the project's `rokit.toml` or `mise.toml`, creating the file if there is none. With mise, `--pin` writes the exact version that was resolved:

```toml
[tools]
"github:rbx-forge/rbx-deploy" = "0.22.3"
```

Rokit writes the same pin into `rokit.toml`:

```toml
[tools]
rbx = "rbx-forge/rbx-deploy@0.22.3"
```

Commit the file. Every machine that runs `mise install` (or `rokit install`) in the repository, and every CI job, then gets the same version, and moving to a new one is a commit someone can review.

**For the whole machine**, add `-g` to mise, or `--global` to Rokit: the pin goes into the manager's global config and the tool works in every directory.

```sh
rokit add --global rbx-forge/rbx-deploy rbx
```

```sh
mise use -g --pin github:rbx-forge/rbx-deploy
```

Inside a project that pins the same tool, the project's version wins over the global one.

### The lockfile

With mise, `mise.lock`, beside `mise.toml`, records what each pin resolved to and, for every platform, the download URL and its checksum. mise does not create one until it is turned on, in the project's `mise.toml`:

```toml
[settings]
lockfile = true
```

`mise lock` then writes it without installing anything, and `mise use`, `mise install` and `mise upgrade` keep it current. Commit it next to `mise.toml`. `mise install --locked` installs exactly what it records and fails on a tool it does not list.

## In a game's CI

A CI runner has no global config: it reads only what the repository commits. So a pin made with `-g` or `--global` on your machine does not exist there. A game's `mise.toml` (or `rokit.toml`) has to carry every tool its workflows run:

```toml
[tools]
"github:rbx-forge/rbx-deploy" = "0.22.3"
"github:rbx-forge/rbx-assets" = "0.2.1"
"github:rbx-forge/rbx-apikey" = "0.5.2"
```

On GitHub Actions, [`jdx/mise-action`](https://github.com/jdx/mise-action) installs them; when a `mise.lock` is committed, it installs with `--locked`, so a tool written into `mise.toml` by hand, with no `mise lock` after it, fails the job:

```yaml
steps:
  - uses: actions/checkout@v7
  - uses: jdx/mise-action@v5
  - run: rbx check --offline
```

With Rokit, [`CompeyDev/setup-rokit`](https://github.com/CompeyDev/setup-rokit) takes the place of `jdx/mise-action`.

## Upgrading

A pinned version does not move by itself. To see which mise pins have a newer release:

```sh
mise outdated --bump
```

To move one, which installs it and rewrites the version in `mise.toml` (and in `mise.lock` when it is on):

```sh
mise upgrade --bump github:rbx-forge/rbx-deploy
```

Running the install line again does the same: `mise use --pin github:rbx-forge/rbx-deploy` (with `-g` for a global pin) resolves the newest release and writes it over the old one. With Rokit, `rokit update` moves the pins of the project.

## Checking the version

Every tool answers `--version`:

```sh
rbx --version
```

```sh
rbx-apikey --version
```

It prints the command's name and version, such as `rbx-apikey 0.5.2`. `mise ls` lists every tool mise has installed, and which config file asked for each.

## Shell completions

Only rbx-deploy ships them: `rbx completions <shell>` writes a script for bash, zsh, fish or PowerShell, and `--env` and `--place` then complete with the names in the `rbxplace.toml` of the directory you are in. Where each script goes is on [rbx completions](../tools/rbx-deploy/docs/completions.md).

## Without a tool manager

Each release also publishes one archive per platform with a `SHA256SUMS`. Each tool's page links its releases, and most show a build from source with Cargo.
