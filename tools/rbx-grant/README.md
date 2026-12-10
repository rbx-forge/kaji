# rbx-grant

Grant a Roblox universe permission to use assets by id, from the command line: audio or video uploaded by another account or by one of your groups, for a game that is not theirs.

**A grant cannot be revoked.** Roblox's documentation says so, and there is no call to take one back. Read [Before you grant](#before-you-grant) first.

## Install

With [mise](https://mise.jdx.dev), in the project's `mise.toml`. Every tool of the repository is released from `rbx-forge/kaji` under tags `<tool>-vX.Y.Z`, so the alias names the repository and `version_prefix` picks this tool's tags:

```toml
[tool_alias]
rbx-grant = "github:rbx-forge/kaji"

[tools]
rbx-grant = { version = "latest", version_prefix = "rbx-grant-v" }
```

Or from the command line, which writes the same two entries with the version pinned:

```bash
mise config set tool_alias.rbx-grant "github:rbx-forge/kaji"
mise use --pin "rbx-grant[version_prefix=rbx-grant-v]"
```

Or take a binary for your platform from the [releases page](https://github.com/rbx-forge/kaji/releases), which ships a `SHA256SUMS` alongside the archives, or build from source with Rust 1.88 or newer:

```bash
cargo install --git https://github.com/rbx-forge/kaji rbx-grant --locked
```

## Documentation

The full documentation is on the site:

- [Quick start](https://rbx-forge.github.io/kaji/rbx-grant/quickstart/): a project's list of sounds granted to its universe, end to end.
- [Command and flags](https://rbx-forge.github.io/kaji/rbx-grant/commands/): every flag, the key, the output, `--json`, exit codes.
- [Configuration](https://rbx-forge.github.io/kaji/rbx-grant/configuration/): `rbxgrant.toml`, and `rbxplace.toml` for `--env`.
- [Troubleshooting](https://rbx-forge.github.io/kaji/rbx-grant/troubleshooting/): each error message, its cause and its fix.

## Quick start

```bash
# See what would be granted, without sending anything
rbx-grant 1234567890 1234567891 --universe-id 9876543210 --dry-run

# Grant two assets to a universe (asks first; reads the key from RBX_API_KEY)
rbx-grant 1234567890 1234567891 --universe-id 9876543210

# The universe of an env in rbxplace.toml
rbx-grant 1234567890 --env prod

# From a file (format below), without the question, for a script
rbx-grant --file ids.txt --env prod --yes
```

`--universe` is accepted for `--universe-id`. Exactly one of `--universe-id` and `--env` is required.

## Where the ids come from

- **The command line**, as positional ids.
- **`--file <path>`**, added to those. The ids are separated by spaces, commas or newlines, and `#` starts a comment that runs to the end of the line:

  ```text
  # music for the lobby
  1234567890, 1234567891
  1234567892  # the door sound
  ```

- **`rbxgrant.toml`** in the current directory, read only when neither of the above gives an id. A comment per entry says what each one is:

  ```toml
  assets = [
    1234567890, # lobby music
    1234567891, # door sound
  ]
  ```

  An unknown key in it is refused, so a typo is reported instead of read as an empty list.

Repeated ids are sent once.

## Options

- `-f, --file <path>`: read additional asset ids from a file (format above)
- `--universe-id <id>` (or `--universe <id>`): the universe that gets the grant
- `-e, --env <name>`: the env in `rbxplace.toml` whose universe gets the grant
- `--places <path>`: path to `rbxplace.toml` (default: `rbxplace.toml`)
- `--no-dependencies`: grant the assets alone, not the assets they depend on
- `-y, --yes`: grant without asking first
- `--dry-run`: resolve the ids and the universe, print the plan, and send nothing
- `--json`: print one JSON document on stdout (see [JSON](#json))
- `-a, --api-key <key>`: Open Cloud API key, or `RBX_API_KEY`. An empty or blank value counts as no key.

## Before you grant

- **It is permanent.** Roblox's documentation on asset privacy says that a permission granted to an experience cannot be revoked. So the tool lists the ids (the first 20, then a count of the rest), shows the count and the universe, says that the grant cannot be revoked, and asks. `--yes` skips the question. A run that cannot ask (no terminal, or `--json`) refuses without `--yes`. `--dry-run` shows the plan and sends nothing, with or without a key.
- **Which assets need a grant.** Any restricted asset does. Imported audio starts out restricted; audio and video keep their own defaults whatever the Asset Privacy setting. Images, decals and meshes are restricted when their owner has Asset Privacy on, which is the default for accounts and groups created since its full release in 2026 and an opt-in for older ones, and it applies only to assets uploaded after it was turned on. An asset's Permissions page in the Creator Hub shows which it is.
- **Dependencies are granted too.** Each asset is sent with `grantToDependencies` on, so an asset that uses others brings them along. `--no-dependencies` turns it off.

## The key

The call needs an Open Cloud API key with the `asset-permissions:write` scope, and **not just any key with that scope**:

- it has to be a **user's API key** (one created by a user account, not a group);
- that user needs rights on the assets **and** edit access to the target universe, personally or through a role in the group that owns it.

So one person who belongs to two groups can grant group B's audio to group A's universe with their own key. A game's own deploy key is usually the wrong key: it belongs to the group, or to a user with no rights on the other side's assets.

A key without the scope gets a 403, and the error names the scope and the rule above. A 403 can also come from an IP restriction on the key, or from a user with no access to the universe. The key is never printed.

## Output

One line per asset, then a count:

```text
3 asset id(s) from rbxgrant.toml.
Plan: grant universe 9876543210 (env prod) permission to use 3 asset(s), with their dependencies, in 1 request.
  ✓ 1234567890 granted
  ✗ 1234567891 AssetNotFound: Roblox found no asset with this id
  ✓ 1234567892 granted

Done: 2 granted, 1 refused
```

A code Roblox returns that has no explanation here is shown exactly as Roblox wrote it, with Roblox's message when it sends one.

Since dependencies are granted along, Roblox may report an error about an asset the request did not name, a dependency most likely (that answer has not been measured), or an error that names no asset. Either is shown on its own line with Roblox's code and text, and fails the run even when every asset asked for was granted.

The run exits non-zero when any asset was not granted or any such error came back. The ones that were granted stay granted, and running the same command again is safe.

## How Roblox answers

Measured against the live endpoint, `PATCH https://apis.roblox.com/asset-permissions-api/v1/assets/permissions`:

- A grant answers `200` with the granted ids in `successAssetIds`. Sending the same grant again answers the same `200`: it is idempotent.
- **An asset that cannot be granted also comes back in a `200`**, listed in `errors` with a code (`AssetNotFound` for an id that does not exist). So each asset's outcome is read from the body, never from the status.
- A key without the scope gets `403` with `Scope not authorized.`
- More than 50 assets in one request gets `400` with `Maximum 50 assets in one batch request.` The tool sends at most 50 per request, one request after another.

A rate limit (429), a server error (5xx), a timeout or a failed connection is sent again, up to three more times, waiting 1, 2 and then 4 seconds, or as long as a rate limit says. A rate limit that asks for more than two minutes is reported rather than waited out. Since a grant is idempotent, sending it twice is safe. A request that still fails stops the run: the assets of earlier requests stay granted, the later ones are not sent, and the same command finishes the job.

## JSON

With `--json`, stdout carries one JSON document and nothing else: the per-asset lines and the count are not printed, since the document holds them. stderr gets the two lines before the requests (where the ids came from, and the plan), any wait before a retry, and the error the run ends with. A run with `--json` cannot ask, so it needs `--yes` or `--dry-run`.

Once the command line parses, every run writes its document, including one that stops before sending anything (no ids, no target, no key, no `--yes`). That one holds only the reason:

```json
{
  "schema_version": 1,
  "error": "refusing to grant without a confirmation: ..."
}
```

A run that got as far as its plan writes:

```json
{
  "schema_version": 1,
  "universe_id": "9876543210",
  "env": "prod",
  "grant_to_dependencies": true,
  "dry_run": false,
  "assets": [
    { "asset_id": "1234567890", "status": "granted" },
    { "asset_id": "1234567891", "status": "refused", "code": "AssetNotFound", "hint": "Roblox found no asset with this id" }
  ],
  "granted": 1,
  "not_granted": 1
}
```

Ids are strings. `status` is `planned` on a dry run, otherwise `granted`, `refused`, `unreported` (Roblox's answer did not mention it), `request_failed` (its request failed) or `not_sent` (a request before it failed). A refused asset carries Roblox's `code`, Roblox's own text as `roblox_message` when it sent one, and this tool's explanation as `hint` when it has one.

`other_errors` lists the errors about an asset the request did not name (`"kind": "other_asset"`, with its `asset_id`) or about no asset (`"kind": "no_asset"`), with the same `code`, `roblox_message` and `hint`. It is left out when empty, as are `env` and `error` (the failure that stopped the run) when there is none.

## License

[MPL-2.0](LICENSE)
