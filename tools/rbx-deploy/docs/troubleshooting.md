# Troubleshooting

The errors `rbx` users meet most, by what they say. Each one names the cause and the fix; most messages already carry the fix on their last line.

## Credentials

### No API key

```
--api-key or RBX_API_KEY env var is required for this operation.
Create a key at: https://create.roblox.com/dashboard/credentials
```

**Cause.** The command calls Open Cloud and no key was given. In CI, the usual cause is a secret that is not passed to the step that needs it.

**Fix.** Set `RBX_API_KEY`, or pass `--api-key`. In a GitHub Actions workflow, under the step's own `env:`. See [Authentication](../../../docs/authentication.md).

### A scope is missing

```
The key in use does not carry that scope. `RBX_API_KEY` is a single variable shared by every tool, ...
```

or, where `rbx` knows which scope the call needed:

```
Roblox refused activate universe: the key needs `legacy-universe:manage`.
```

**Cause.** Roblox refused the call for a scope the key does not hold. Most often the key in `RBX_API_KEY` is not the one you think: it is shared by every tool, and a key from another project or another shell is the usual culprit.

**Fix.** Check which key is loaded with [`rbx-apikey doctor`](../../rbx-apikey/docs/doctor.md), then load the right one or add the scope to it. Which scope each command needs is on [Scopes by command](reference/scopes.md).

### A cookie is required

```
A .ROBLOSECURITY cookie is required for this command. Pass --cookie, set RBX_COOKIE, or sign in to Roblox Studio locally.
```

`rbx meta sync` says the same about one field: `A .ROBLOSECURITY cookie is required for this field`.

**Cause.** The command, or one field in the plan, has no Open Cloud endpoint, and no cookie was found. In a run with no terminal (CI, a pipe, `--json`), a signed-in Studio is found but not sent, and stderr says so first:

```
a Roblox Studio session is signed in on this machine and was not used: sending it needs --auto-cookie, or set RBX_COOKIE to a value you chose. Nothing was sent.
```

**Fix.** On your machine, run the command from a terminal and answer `y`, or pass `--auto-cookie`. In CI, set `RBX_COOKIE` from a secret, or keep the command out of CI. `rbx init` creating or renaming a universe or a place needs no cookie when an API key is set ([Credentials](init.md#credentials)). Which commands need a cookie: [The Studio cookie](cookie.md#which-commands-use-it).

### The cookie is empty

```
the Roblox session cookie is empty. RBX_COOKIE= (or --cookie "") means "no cookie", ...
```

**Cause.** `RBX_COOKIE` is set to nothing. That is the explicit "no cookie", which also keeps the Studio lookup out.

**Fix.** Give `RBX_COOKIE` a real value, or unset it (`unset RBX_COOKIE`) so a signed-in Studio can be found.

### The session expired

```
the Roblox session has expired: Roblox refused the .ROBLOSECURITY cookie, so nothing was applied. ...
```

**Cause.** The session check before a cookie write was refused. Nothing was written.

**Fix.** Sign in to Roblox Studio again, or replace the value of `RBX_COOKIE` with a fresh one, then run the same command again.

## Configuration

### `rbxplace.toml` cannot be read

```
Failed to read rbxplace.toml. Use --places to point elsewhere, or pass the universe/place ids directly via per-subcommand flags.
```

**Cause.** `--env` resolves through `rbxplace.toml`, and there is none in the current directory.

**Fix.** Run the command from the project root, point `--places` at the file, or name the target with `--universe-id` and `--place-id` instead of `--env`. A project without the file starts with [`rbx init`](init.md) or [`rbx import`](import.md).

### The env or the place is not in the file

```
Environment 'prod' not found in rbxplace.toml.
Available: dev, staging
```

```
Environment 'prod' has multiple places. Pass --place <name>.
Available: lobby, main
```

**Cause.** `--env` names a section the file does not have, or the env has several places and none is called `main`.

**Fix.** Use one of the names listed after `Available:`. `rbx env list` prints them all; [`rbx completions`](completions.md) completes them for you.

### `--env all` on a command that acts on one env

```
`--env all` names several envs; this command acts on one. Name one env.
```

The message says `universes` or `places` instead of `envs` when that is what the command resolves.

**Cause.** `all` and group names are refused by commands written for a single target.

**Fix.** Name one env, or run the command once per env.

### A lockfile from a newer `rbx`

```
rbxshop.lock.toml was written by a newer version of the tool that wrote it (lockfile version 3); this build understands version 2.
  Fix: update that tool.
```

**Cause.** Someone ran a newer `rbx` on this repository, and this one cannot read what it wrote without losing state.

**Fix.** Upgrade `rbx` to the version the project pins: `mise install` in the repository, or see [Installation](../../../docs/installation.md#upgrading).

## Drift

### `rbx check` exits 2

**Cause.** A check found drift: a config not synced, a generated module out of date, or a value changed on Roblox since the last sync or pull. The rows marked as drift say which. Exit `1` is different: a check could not answer.

**Fix.** Run the command the row names, then commit. Codes and rows are on [`rbx check`](check.md#exit-codes).

### Roblox was changed since the last sync

```
Roblox was changed since this repository last synced or pulled it:
  [prod]
    ...

Syncing would replace those values with the ones in rbxshop.toml, as the plan above shows.
  Bring them in with `rbx shop pull --env prod`, or pass --overwrite-newer to replace them.
```

`rbx config sync` refuses the same way: `[prod] was published since this repository last synced or pulled it`.

**Cause.** Somebody changed a value on the Creator Hub, or synced from another checkout. `sync` reads Roblox before it plans and will not write over that change silently.

**Fix.** Keep what Roblox has, then commit:

```sh
rbx shop pull --env prod
```

Or put the repository's value back:

```sh
rbx shop sync --env prod --overwrite-newer
```

The same two choices exist for `rbx meta` and `rbx config`. See [Comparing with Roblox](check.md#comparing-with-roblox).

## Roblox limits

### Rate limits

```
Rate limited by Roblox, waiting 51s...
```

This line is a notice, not an error: `rbx` retries a `429` by itself, waiting as long as Roblox says the limit lasts. It gives up when Roblox asks for more than two minutes:

```
Roblox says this limit reopens in 300s, which is too long to wait here. Run the same command again after that.
```

`rbx shop sync` says when its retries ran out mid-sync:

```
Roblox is still rate-limiting writes after about a minute of retries.
  Everything created before this point is saved in rbxshop.lock.toml, and this call applied nothing.
  Fix: wait a minute, then run the same command again to continue.
```

**Fix.** Wait, then run the same command again. A sync carries on from where it stopped: what it created is already in the lockfile.

### The place is open in Team Create

```
Place 109876543210987 is locked by an active Team Create session.
Close the Team Create session in Studio and retry.
```

**Cause.** Roblox answers `409` to a place write while the place is open in Team Create.

**Fix.** Close the session in Studio, then upload again.

### The place file is too large

```
build.rbxl is 162529280 bytes (155.0 MiB), over the 157286400 bytes (150 MiB) Roblox accepts for a place file. ...
```

**Cause.** Roblox refuses a place file over 150 MiB. `rbx` checks before sending, because Roblox's own refusal does not say why.

**Fix.** Make the place smaller: move large assets out of the file and load them by id.

## Prompts

### Nobody to ask

```
There is no terminal to ask for confirmation on. Pass --yes.
```

```
--json cannot ask for confirmation: stdout carries the document. Pass --yes.
```

**Cause.** The env is marked `confirm = true` in `rbxplace.toml`, and the run cannot ask: there is no terminal, or stdout carries a `--json` document.

**Fix.** Pass `--yes` in a job you have reviewed. The flag that answers is always the one the message names.
