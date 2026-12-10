# Quick start

The task: a game's sounds were uploaded by the studio's audio group, and the game lives in another group. Grant the game's production universe permission to use them, keep the list in the project, and make the step repeatable.

## 1. Install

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

## 2. Get the right key

The grant is one Open Cloud call, and it needs a key that is:

- a **user's** API key, created by a user account in the Creator Hub, not a group's;
- with the `asset-permissions:write` scope;
- held by a user who has rights on the sounds **and** edit access to the game's universe, personally or through a role in the group that owns it.

So the person who belongs to both groups creates the key on their own account. A game's own deploy key is usually the wrong one: it belongs to the group, or to a user with no rights on the other side's assets.

```sh
export RBX_API_KEY=...
```

## 3. List the assets

In the project root, `rbxgrant.toml`, with a comment per entry saying what each one is:

```toml title="rbxgrant.toml"
assets = [
  1234567890, # lobby music
  1234567891, # door sound
  1234567892, # harbour ambience
]
```

And the universe, by env, in `rbxplace.toml` (skip this and pass `--universe-id` instead if the project has none):

```toml title="rbxplace.toml"
[prod]
universe_id = 9876543210
[prod.places]
main = 109876543210987
```

## 4. Read the plan

```sh
rbx-grant --env prod --dry-run
```

```text
3 asset id(s) from rbxgrant.toml.
Plan: grant universe 9876543210 (env prod) permission to use 3 asset(s), with their dependencies, in 1 request.
  1234567890
  1234567891
  1234567892

Dry run: nothing was sent. Without --dry-run, the tool asks before granting.
```

A dry run needs no key. Check the universe id: a grant cannot be taken back.

## 5. Grant

```sh
rbx-grant --env prod
```

The tool lists the ids again, then asks:

```text
⚠ Grant universe 9876543210 (env prod) permission to use 3 asset(s)? A grant cannot be revoked. [y/N]
```

Answer `y`:

```text
  ✓ 1234567890 granted
  ✓ 1234567891 granted
  ✗ 1234567892 AssetNotFound: Roblox found no asset with this id

Done: 2 granted, 1 refused
Error: 1 asset(s) not granted. The assets granted so far stay granted, and running the same command again is safe: a grant already in place is accepted again without change.
```

Here one id was wrong. Fix it in `rbxgrant.toml` and run the same command: the two granted already are accepted again, and the corrected one is granted.

## 6. Make it a step

In a script or CI job, where nobody can answer the question, `--yes` grants without asking and `--json` gives one document to read:

```sh
rbx-grant --env prod --yes --json > grant.json
```

The exit code is 0 only when every asset was granted. See [JSON output](commands.md#json-output).

## Next

- A new sound: add its id to `rbxgrant.toml` and run the same command. Ids on the command line are granted alone, without the file's list.
- [Troubleshooting](troubleshooting.md) when Roblox answers `403`.
