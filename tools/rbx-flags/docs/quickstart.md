# Quick start

The first task: make a project turn on one fast flag and one beta feature in Studio, on this machine and on every machine that runs `rbx-flags apply`.

## 1. Install

=== "mise.toml"

    ```toml
    [tool_alias]
    rbx-flags = "github:rbx-forge/kaji"

    [tools]
    rbx-flags = { version = "latest", version_prefix = "rbx-flags-v" }
    ```

=== "mise commands"

    ```sh
    mise config set tool_alias.rbx-flags "github:rbx-forge/kaji"
    mise use --pin "rbx-flags[version_prefix=rbx-flags-v]"
    ```

## 2. Write the project file

In the project root:

```sh
rbx-flags init
```

```text
Wrote rbxflags.toml. Add the flags and betas the project needs, then `rbx-flags apply`.
```

The file starts with a `[policy]` table, every key commented. Keep the defaults for now; [Configuration](configuration.md#policy) explains each.

## 3. Declare a flag

Add a table for the flag, with its value and why the project needs it:

```toml title="rbxflags.toml"
[flags.FFlagRenderSurfaceAppearanceLocalAssets]
value = true
reason = "draw a local rbxasset:// image on a MaterialVariant in Studio, no upload"
```

The name's prefix says the value's type: an `FFlag` takes `true` or `false`, never `"true"`.

## 4. See the plan, then apply it

```sh
rbx-flags apply --dry-run
```

```text
Flags file: C:\Users\you\AppData\Local\Roblox\ClientSettings\ClientAppSettings.json
  Read at start by Roblox Studio. The Roblox Player was not measured: no claim is made about it.
  set       FFlagRenderSurfaceAppearanceLocalAssets: (absent) -> true
            draw a local rbxasset:// image on a MaterialVariant in Studio, no upload

Dry run: nothing was written.
```

```sh
rbx-flags apply
```

`apply` writes without asking and ends with `Written.`, then the path of each copy it kept. Studio reads the flags file at start: a Studio already open sees the flag after a restart.

## 5. Check

```sh
rbx-flags check
```

```text
Flags file: C:\Users\you\AppData\Local\Roblox\ClientSettings\ClientAppSettings.json
  Read at start by Roblox Studio. The Roblox Player was not measured: no claim is made about it.
  unchanged FFlagRenderSurfaceAppearanceLocalAssets = true

In step with rbxflags.toml.
```

Exit 0 means in step, 2 means something differs, 1 means it could not answer.

## 6. Add a beta feature

List the betas Studio knows (Studio must have run once on this machine):

```sh
rbx-flags show --betas
```

Then declare one by its id:

```toml title="rbxflags.toml"
[betas.CreateAssetAsync]
enabled = true
reason = "AssetService:CreateAssetAsync answers 'not available yet' without it"
```

**Close every Studio**, then `rbx-flags apply`. Betas are never written while Studio runs: with the default policy, the whole run is refused and nothing is written.

## 7. Commit it

Commit `rbxflags.toml`. Everyone else runs `rbx-flags apply` once, and again when the file changes: the flags file survives Studio updates.

To undo everything rbx-flags wrote on this machine:

```sh
rbx-flags reset
```
