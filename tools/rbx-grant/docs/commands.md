# Command and flags

`rbx-grant` is one command with no subcommand:

```sh
rbx-grant [OPTIONS] <--universe-id <ID>|--env <ENV>> [IDS]...
```

It gathers the ids, resolves the universe, prints the plan, asks, then sends the grant in batches of 50 and reports each asset.

## Arguments and flags

| Argument or flag | Meaning |
| --- | --- |
| `[IDS]...` | Asset ids to grant. Numbers only: anything else is a usage error |
| `-f, --file <FILE>` | Read more ids from a file, added to the ones on the command line (format below) |
| `--universe-id <ID>` | The universe that gets the grant. `--universe` is accepted too |
| `-e, --env <ENV>` | The env in `rbxplace.toml` whose universe gets the grant |
| `--places <PLACES>` | Path to `rbxplace.toml`, read only with `--env`. Default `rbxplace.toml` |
| `--no-dependencies` | Grant the assets alone, not the assets they depend on |
| `-y, --yes` | Grant without asking |
| `--dry-run` | Resolve the ids and the universe, print the plan, send nothing. Needs no key |
| `--json` | One JSON document on stdout instead of the lines for reading (see [JSON output](#json-output)) |
| `-a, --api-key <API_KEY>` | Open Cloud API key, or `RBX_API_KEY`. See [The key](#the-key) |
| `-h, --help` | Print help |
| `-V, --version` | Print the version |

Exactly one of `--universe-id` and `--env` is required; both, or neither, is a usage error. `--help` never prints the value of `RBX_API_KEY`.

## Where the ids come from

- **The command line**, as positional ids.
- **`--file <path>`**, added after those. Ids are separated by spaces, commas or newlines, and `#` starts a comment that runs to the end of the line. A file saved with a byte order mark (Notepad's "UTF-8 with BOM") is read like any other:

    ```text
    # music for the lobby
    1234567890, 1234567891
    1234567892  # the door sound
    ```

- **`rbxgrant.toml`** in the current directory, read only when neither of the above gives an id. It is a fallback, never added to ids given explicitly: an id typed on the command line is a request for that id alone. See [Configuration](configuration.md).

Repeated ids are sent once, in the order of their first occurrence, and the first line of the run says where the ids came from and how many repeats were dropped:

```text
4 asset id(s) from the command line and --file, 1 duplicate dropped.
```

## The target

`--universe-id <id>` names the universe directly. `--env <name>` reads it from `rbxplace.toml` (or the file `--places` names): the `universe_id` of the `[<name>]` section. `--env` takes one env: `--env all` and the name of an env group are refused, since a grant goes to one universe.

## Before you grant

- **It is permanent.** Roblox's documentation on asset privacy says that a permission granted to an experience cannot be revoked. So the tool prints the ids (the first 20, then `... and N more`), and asks:

    ```text
    ⚠ Grant universe 9876543210 (env prod) permission to use 3 asset(s)? A grant cannot be revoked. [y/N]
    ```

    The default is no, and a no stops the run with `Aborted.` before anything is sent. `--yes` skips the question. A run that cannot ask (no terminal, or `--json`) refuses without `--yes`.

- **Which assets need a grant.** Any restricted asset does. Imported audio starts out restricted; audio and video keep their own defaults whatever the Asset Privacy setting. Images, decals and meshes are restricted when their owner has Asset Privacy on, which is the default for accounts and groups created since its full release in 2026 and an opt-in for older ones, and it applies only to assets uploaded after it was turned on. An asset's Permissions page in the Creator Hub shows which it is.

- **Dependencies are granted too.** Each asset is sent with `grantToDependencies` on, so an asset that uses others brings them along. `--no-dependencies` turns it off, and the plan line says `without their dependencies`.

The key is checked before the question, so nobody confirms a grant that then fails for want of a key.

## The key

The call needs an Open Cloud API key with the `asset-permissions:write` scope, and **not just any key with that scope**:

- it has to be a **user's API key** (one created by a user account, not a group);
- that user needs rights on the assets **and** edit access to the target universe, personally or through a role in the group that owns it.

So one person who belongs to two groups can grant group B's audio to group A's universe with their own key. A game's own deploy key is usually the wrong key: it belongs to the group, or to a user with no rights on the other side's assets.

An empty or blank value (`RBX_API_KEY=`) counts as no key. The key is never printed.

## Output

The two lines before the requests (where the ids came from, and the plan), then one line per asset, then a count:

```text
3 asset id(s) from rbxgrant.toml.
Plan: grant universe 9876543210 (env prod) permission to use 3 asset(s), with their dependencies, in 1 request.
  ✓ 1234567890 granted
  ✗ 1234567891 AssetNotFound: Roblox found no asset with this id
  ✓ 1234567892 granted

Done: 2 granted, 1 refused
```

| Line | Meaning |
| --- | --- |
| `✓ <id> granted` | Listed by Roblox as granted |
| `✗ <id> <code>[: explanation] [(Roblox: message)]` | Refused, with Roblox's code, this tool's explanation when it has one, and Roblox's own text when it sent one |
| `? <id>: Roblox's answer did not mention this asset` | Neither granted nor refused in the answer |
| `✗ <id>: its request failed (below)` | Its request failed; the reason follows after `Request failed:` |
| `- <id>: not sent` | A request before it failed, so its own was not sent |
| `✗ <id> <code>, an asset the request did not name (a dependency, most likely)` | An error about an asset not in the plan |
| `✗ an error about no asset: <code>` | An error that names no asset |

The count lists `granted`, then only the outcomes that occurred: `refused`, `unreported`, `in the failed request`, `not sent`, `other error(s)`.

A code with no explanation here is shown exactly as Roblox wrote it, and the run then prints who can grant (the rule in [The key](#the-key)). `AssetNotFound` is the one code explained so far.

With dependencies granted along, Roblox may report an error about an asset the request did not name (a dependency most likely, though that answer has not been measured) or an error that names no asset. Either fails the run even when every asset asked for was granted: an asset reported granted may not work without what failed.

## JSON output

With `--json`, stdout carries one JSON document and nothing else. The per-asset lines and the count are not printed, since the document holds them. stderr gets the two lines before the requests, any wait before a retry, and the error the run ends with. A run with `--json` cannot ask, so it needs `--yes` or `--dry-run`.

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

| Field | Meaning |
| --- | --- |
| `schema_version` | `1` |
| `universe_id` | The universe, as a string |
| `env` | The env `--env` named. Left out with `--universe-id` |
| `grant_to_dependencies` | `false` with `--no-dependencies` |
| `dry_run` | `true` for `--dry-run` |
| `assets[]` | One entry per id, in the order of the plan |
| `assets[].asset_id` | The id, as a string |
| `assets[].status` | `planned` on a dry run; otherwise `granted`, `refused`, `unreported`, `request_failed` or `not_sent` |
| `assets[].code` | Roblox's code, on a refused asset |
| `assets[].roblox_message` | Roblox's own text, when it sent one |
| `assets[].hint` | This tool's explanation, when it has one |
| `other_errors[]` | Errors about an asset the request did not name (`"kind": "other_asset"`, with its `asset_id`) or about no asset (`"kind": "no_asset"`), with `code`, `roblox_message` and `hint` as above. Left out when empty |
| `granted`, `not_granted` | The counts. Both `0` on a dry run |
| `error` | The failure that stopped the run, when one did. Left out otherwise |

Ids are strings: a universe or asset id can outgrow what a JavaScript number holds exactly.

## How Roblox answers

Measured against the live endpoint, `PATCH https://apis.roblox.com/asset-permissions-api/v1/assets/permissions`:

- A grant answers `200` with the granted ids in `successAssetIds`. Sending the same grant again answers the same `200`: it is idempotent.
- **An asset that cannot be granted also comes back in a `200`**, listed in `errors` with a code (`AssetNotFound` for an id that does not exist). So each asset's outcome is read from the body, never from the status.
- A key without the scope gets `403` with `Scope not authorized.`
- More than 50 assets in one request gets `400` with `Maximum 50 assets in one batch request.` The tool sends at most 50 per request, one request after another.

A rate limit (429), a server error (5xx), a timeout or a failed connection is sent again, up to three more times, waiting 1, 2 and then 4 seconds, or as long as a rate limit says. A rate limit that asks for more than two minutes is reported rather than waited out. Since a grant is idempotent, sending it twice is safe. A request that still fails stops the run: the assets of earlier requests stay granted, the later ones are not sent, and the same command finishes the job.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Every asset was granted, or the run was a dry run |
| 1 | An asset was not granted, Roblox reported an error about another asset or about none, a request failed, or the run stopped before sending (no ids, no key, the question answered no or impossible to ask, an `rbxplace.toml` or `rbxgrant.toml` that cannot be read) |
| 2 | A usage error, refused before anything runs: an id that is not a number, neither or both of `--universe-id` and `--env`, a missing flag value |

An error that stops the run is printed on stderr as `Error: <message>`. The assets granted before it stay granted, and running the same command again is safe.
