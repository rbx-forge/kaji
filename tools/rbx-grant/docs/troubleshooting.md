# Troubleshooting

Each message below is printed by `rbx-grant` as written. An error that stops the run is printed on stderr after `Error:`, and with `--json` it is also the `error` field of the document on stdout. Whatever stops a run, the assets granted before it stay granted, and running the same command again is safe.

## Before anything is sent

These stop the run with exit code 1. Nothing was granted.

### No asset ids given

```text
Error: No asset ids given. Pass ids, --file <path>, or list them in rbxgrant.toml as `assets = [...]`.
```

**Cause:** no id on the command line, no `--file`, and no `rbxgrant.toml` in the current directory, or one whose `assets` is empty.
**Fix:** pass ids, or run from the directory that holds `rbxgrant.toml`.

### An ids file with no id

```text
Error: ids.txt has no asset ids: only comments or blank lines. Add ids to it, or pass them on the command line.
```

**Fix:** add ids to the file given to `--file`.

### Invalid asset id in the ids file

```text
Error: reading ids from ids.txt

Caused by:
    invalid asset id on line 2: 'door'
```

**Cause:** a word in the file that is not a number, outside a comment.
**Fix:** start the comment with `#`. Ids are separated by spaces, commas or newlines.

### rbxgrant.toml cannot be read

```text
Error: reading rbxgrant.toml
```

followed by the TOML parser's message, which points at the line and, for a misspelt key, says ``unknown field `asset`, expected `assets` ``.

**Cause:** a key other than `assets` (an unknown key is refused, so a typo does not read as an empty list), or a file that is not valid TOML.
**Fix:** one key, `assets = [ ... ]`. See [Configuration](configuration.md).

### No target

`rbx-grant` without `--universe-id` or `--env` is a usage error (exit code 2), as are both together. Pass exactly one.

### The env cannot be resolved

```text
Error: resolving env `prod`

Caused by:
    Failed to read rbxplace.toml. Use --places to point elsewhere, or pass the universe/place ids directly via per-subcommand flags.
```

**Cause:** no `rbxplace.toml` in the current directory. **Fix:** run from the project root, pass `--places <path>`, or name the universe with `--universe-id`.

```text
Error: Environment 'prd' not found in rbxplace.toml.
Available: dev, prod
```

**Fix:** one of the envs listed.

```text
Error: `--env all` names several universes; this command acts on one. Name one env.
```

A group name is refused the same way, with its members. **Fix:** name one env: a grant goes to one universe.

### No key

```text
Error: an Open Cloud API key is required. Pass --api-key or set RBX_API_KEY, with a user's API key (one created by a user account, not a group) that carries the `asset-permissions:write` scope.
```

**Cause:** no `--api-key`, and `RBX_API_KEY` unset, empty or blank. Checked before the question. **Fix:** see [The key](commands.md#the-key). `--dry-run` needs no key.

### Nobody to ask

```text
Error: refusing to grant without a confirmation: a grant cannot be revoked, and this run has nobody to ask (no terminal, or --json). Pass --yes to grant without asking, or --dry-run to see the plan.
```

**Cause:** a CI job, a pipe, or `--json`, without `--yes`.
**Fix:** check the plan with `--dry-run` first, then pass `--yes`.

### Aborted

```text
Error: Aborted.
```

**Cause:** you answered no to the question (or pressed Enter: the default is no). Nothing was sent.

## Roblox refused the request

A refused request stops the run. Its assets are reported `its request failed`, the ones after it `not sent`, and the reason is printed after `Request failed:`.

### 403: the key cannot grant

```text
Request failed: Roblox answered 403 Forbidden: Scope not authorized. The key needs the `asset-permissions:write` scope. A 403 can also come from an IP restriction on the key, or from a user with no access to the universe. The key has to be a user's API key (one created by a user account, not a group), and that user needs rights on the assets and edit access to the universe, personally or through a group role. A game's own deploy key is usually the wrong key.
```

**Cause**, one of: the key lacks `asset-permissions:write`; the key is restricted to other IP addresses; the key belongs to a group; the key's user has no access to the universe.
**Fix:** in the Creator Hub, check the key's scope and its allowed IP addresses, and that it was created by a user who can edit the universe and has rights on the assets. See [The key](commands.md#the-key).

### 401: the key was not accepted

```text
Request failed: Roblox answered 401 Unauthorized: ... The key was not accepted: check that it is whole, not expired, and allowed from this IP address.
```

**Fix:** paste the key again in full, or create a new one if it expired.

### Any other status

```text
Request failed: Roblox answered 400 Bad Request: InvalidRequest: ...
```

Roblox's code and message are shown as Roblox sent them, or the body on one line, cut at 300 characters, when it is not one of Roblox's error shapes. **Fix:** read Roblox's sentence.

### A rate limit too long to wait

```text
Request failed: Roblox says this limit reopens in 300s, which is too long to wait here. Run the same command again after that. Roblox answered 429 Too Many Requests: ...
```

**Cause:** Roblox asked for more than two minutes before the next request. Shorter waits are sat out, up to three retries.
**Fix:** run the same command again after that time.

### An answer that cannot be read

```text
Request failed: Roblox answered the grant with a body this tool cannot read, so some assets may have been granted: ...
```

**Cause:** a `200` whose body is not JSON. **Fix:** run the same command again: a grant already in place is accepted again without change.

## Roblox refused an asset

These come back inside a `200`, one line per asset. The run goes on and exits 1 at the end with:

```text
Error: 1 asset(s) not granted. The assets granted so far stay granted, and running the same command again is safe: a grant already in place is accepted again without change.
```

### AssetNotFound

```text
  ✗ 1234567891 AssetNotFound: Roblox found no asset with this id
```

**Fix:** check the id. It may be a universe or place id rather than an asset id.

### Another code

```text
  ✗ 1234567891 SomeCode (Roblox: ...)
```

A code this tool has no explanation for, shown exactly as Roblox wrote it, with Roblox's message when it sent one. The run then prints who can grant: a user's key, with rights on the assets and edit access to the universe. **Fix:** read Roblox's message against that rule.

### Not mentioned

```text
  ? 1234567891: Roblox's answer did not mention this asset
```

**Cause:** the asset was neither in `successAssetIds` nor in `errors`. **Fix:** run the same command again and check its line.

### An error about another asset

```text
  ✗ 1234567899 SomeCode, an asset the request did not name (a dependency, most likely)
  ✗ an error about no asset: SomeCode
```

**Cause:** with dependencies granted along, Roblox reported an error about an asset outside the plan, or one that names no asset. This answer has not been measured, so the tool does not guess further. The run fails with `Roblox reported 1 error(s) about assets the request did not name (a dependency, most likely) or about no asset.` even when every asset asked for was granted.
**Fix:** check what the named asset is and who owns it; the key's user may lack rights on it. `--no-dependencies` grants the assets alone.
