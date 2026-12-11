# rbx-download

Download Roblox assets by id: images, audio, meshes, models, animations, places and more, each saved under its id and its name with the extension its asset type calls for.

```sh
rbx-download 1234567890                     # one asset, into ./downloads
rbx-download --file ids.txt -o assets       # a list, into a folder of your choice
rbx-download 1234567890 --asset-version 3   # one version, through Open Cloud
```

[Quick start](quickstart.md){ .md-button .md-button--primary } [Command and flags](commands.md){ .md-button } [Troubleshooting](troubleshooting.md){ .md-button }

**Public first.** With no key, it reads `assetdelivery.roblox.com`, which needs a cookie for most assets, public ones included, since April 2025. An API key switches to Open Cloud, the only backend that pins a version.

**A cookie only when you say so.** A signed-in Studio's session is a full-account credential: it is used only after a yes, and never in a run that cannot ask.

**Nothing half-written.** A file is written beside its name and moved into place once complete. A file already there with other bytes is refused, not overwritten, unless you pass `--force`.

**One failure stops nothing.** Each id is attempted and reported on its own line; the run ends with a count and exits non-zero if any failed.

## When to reach for it

- You need the file behind an asset id: a decal to edit, a sound to check, a place to open offline, a mesh to inspect.
- You need an older version of an asset you can access with a key (`--asset-version`).
- You need an animation as its KeyframeSequence, not the wrapper that points to it: that is the default.

It downloads and nothing else: no upload, no listing of an account's assets, no search.

## Install

=== "Rokit"

    ```sh
    rokit add rbx-forge/rbx-download
    ```

=== "mise"

    ```sh
    mise use --pin github:rbx-forge/rbx-download
    ```

=== "mise.toml"

    ```toml
    [tools]
    "github:rbx-forge/rbx-download" = "0.4.4"
    ```

Both read `rbx-forge/rbx-download`, the release mirror of the archives built in `rbx-forge/kaji`. See [Installation](../../../docs/installation.md) for global pins, upgrades and CI.

Archives for Linux x86_64, Windows x86_64 and macOS Apple Silicon, with a `SHA256SUMS`, are on the [releases page](https://github.com/rbx-forge/rbx-download/releases). To build from source instead, with Rust 1.88 or newer:

```sh
cargo install --git https://github.com/rbx-forge/kaji rbx-download --locked
```

## In 30 seconds

```sh
rbx-download 1234567890
```

```text
Downloading 1 asset(s) via Public...
  ✓ 1234567890_Lobby Banner.png

Done: 1 ok, 0 failed
```

The file is `downloads/1234567890_Lobby Banner.png`. Run the same command again and it is reported `(already there)`, untouched.

## Read next

- [Quick start](quickstart.md): a list of assets from a file, end to end.
- [Command and flags](commands.md): every flag, the backends, the cookie, the file names, exit codes.
- [Troubleshooting](troubleshooting.md): each error message, its cause and its fix.

---

A community tool under [MPL-2.0](https://github.com/rbx-forge/kaji/blob/main/tools/rbx-download/LICENSE), not affiliated with Roblox Corporation. Source and changelog on [GitHub](https://github.com/rbx-forge/kaji/tree/main/tools/rbx-download).
