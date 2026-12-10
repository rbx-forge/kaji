# Quick start

The first task: open a project's place in Studio by its name, then join it in the client.

## 1. Install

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

## 2. Name the places

In the project root, `rbxplace.toml` names each env's places. A project set up with rbx-deploy already has it; otherwise write it:

```toml title="rbxplace.toml"
[prod]
universe_id = 9876543210
places.main = 123456789012345
places.lobby = 109876543210987

[dev]
universe_id = 9876543212
places.main = 345678901234567
```

Each top-level table is an env. `universe_id` is required in each; `places` maps a name to a place id. See [rbxplace.toml](configuration.md) for the rest.

## 3. Open a place

```sh
rbx-open prod main
```

```text
✓ Opening prod/main (place 123456789012345)
```

Studio starts on that place, signed in as whoever is signed in to Studio. If the account cannot edit the place, Studio opens an empty, unsaved copy instead: see [Troubleshooting](troubleshooting.md#a-place-that-opens-empty-and-unsaved).

`dev` has one place, so its name can be left out:

```sh
rbx-open dev
```

With no argument at all, `rbx-open` asks for an env, then for a place.

## 4. Join it in the client

```sh
rbx-open prod main --play
```

```text
✓ Joining prod/main (place 123456789012345)
```

The client joins as whoever is signed in to the Roblox app: the link carries no account.

## Next

- No project at hand: `rbx-open --place-id <id>` or `rbx-open --universe-id <id>` work in any folder ([Commands](commands.md#naming-the-place)).
- A scratch place: `rbx-open --new` ([Commands](commands.md#a-new-place)).
