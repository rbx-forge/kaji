# Quick start

The task: pull a handful of public assets (a few decals and a sound for the lobby) into a folder of the project, keep the list of ids in a file, and fetch them again later without duplicating anything.

## 1. Install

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

Check it is on your `PATH`:

```sh
rbx-download --version
```

## 2. List the ids

An asset's id is the number in its Creator Store or Creator Hub URL. Put them in a file, one per line or separated by spaces or commas. `#` starts a comment that runs to the end of the line:

```text title="lobby-assets.txt"
# lobby decals
1234567890, 1234567891
1234567892  # the banner

# ambience
1234567893
```

## 3. Download

```sh
rbx-download --file lobby-assets.txt -o assets/lobby
```

```text
Downloading 4 asset(s) via Public...
  ✓ 1234567890_Lobby Floor.png
  ✓ 1234567891_Lobby Wall.png
  ✓ 1234567892_Lobby Banner.png
  ✓ 1234567893_Harbour Ambience.ogg

Done: 4 ok, 0 failed
```

`assets/lobby` is created if it is not there. Each file is named `<id>_<name>.<ext>`: the name comes from Roblox's asset details, stripped of the characters a file name cannot hold, and the extension from the asset's type (see [File names](commands.md#file-names)).

No key was given, so the public backend was used. If a Roblox Studio is signed in on this machine, the run asks first whether it may send that session's cookie, which lets it reach public assets and the ones your account can see. Without a cookie, Roblox answers `401` for most assets, public ones included, since April 2025. See [The cookie](commands.md#the-cookie).

## 4. Run it again

Add an id to the file and run the same command:

```text
Downloading 5 asset(s) via Public...
  = 1234567890_Lobby Floor.png (already there)
  = 1234567891_Lobby Wall.png (already there)
  = 1234567892_Lobby Banner.png (already there)
  = 1234567893_Harbour Ambience.ogg (already there)
  ✓ 1234567894_Door Sound.ogg

Done: 1 ok, 4 already there, 0 failed
```

A file already there with the same bytes is left alone. One that is there with different bytes (another version of the asset, or a file you edited) is refused and the run exits non-zero; `--force` replaces it.

## 5. When one fails

```text
  ✗ asset 1234567895: asset not available (may be private or moderated)
```

The other ids still download, and the run ends with `Error: 1 download(s) failed` and exit code 1. [Troubleshooting](troubleshooting.md) lists each message with its cause.

## Next

- A specific version of an asset you can access: an Open Cloud key with `legacy-asset:manage`, then `rbx-download <id> --asset-version <n>`. See [Backends](commands.md#backends).
- In CI, nobody can answer the cookie question: the run declines on its own and says so on stderr. `--no-auto-cookie` skips the Studio lookup altogether.
