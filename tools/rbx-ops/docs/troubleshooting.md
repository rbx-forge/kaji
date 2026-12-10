# Troubleshooting

The errors `rbx-ops` users meet most, by what they say, with the cause and the fix.

## Nothing happened

```
Nothing sent. Re-run with --apply to perform it.
```

Or a line like it: `Nothing written. Re-run with --apply.`, `Add --apply to do it.`

**Cause.** Not an error: every write is a dry run until you pass `--apply`. The lines above it say what would have been sent.

**Fix.** Read them, then run the same command with `--apply`. See the [Safety model](reference/safety.md).

## Credentials

### No API key

```
Roblox Open Cloud API key required. Pass --api-key or set RBX_API_KEY.
```

**Cause.** No key in `--api-key` or `RBX_API_KEY`, or a value that is empty or only whitespace: `RBX_API_KEY=` counts as no key.

**Fix.** Set `RBX_API_KEY` to a key bound to the experience, or pass `--api-key`. See [Authentication](../../../docs/authentication.md).

### A scope is missing

```
The key in use does not carry that scope. `RBX_API_KEY` is a single variable shared by every tool, so the usual cause is a key left over from another project rather than a wrongly declared one. ...
```

**Cause.** Roblox refused the call for a scope the key does not hold. `RBX_API_KEY` is shared by every tool, so the key loaded is often not the one meant for this job: a read-only key in the shell where you now try a write, or a key from another project.

**Fix.** Check which key is loaded with [`rbx-apikey doctor`](../../rbx-apikey/docs/doctor.md). Each command's scope is on [API keys and scopes](reference/scopes.md); keep the write scopes in a key of their own.

## Choosing the experience

### No target

```
no target. Pass --env <name> to resolve one from rbxplace.toml, or --universe-id <id> to name it directly.
```

**Cause.** The command acts on one universe and was given neither.

**Fix.** Pass `--env <name>` in a directory with an `rbxplace.toml`, or `--universe-id <id>` anywhere. See [Configuration](reference/configuration.md#targeting-an-experience).

### `rbxplace.toml` or the env is missing

```
Failed to read rbxplace.toml. Use --places to point elsewhere, or pass the universe/place ids directly via per-subcommand flags.
```

```
Environment 'prod' not found in rbxplace.toml.
Available: dev, staging
```

**Cause.** `--env` is resolved through `rbxplace.toml` in the current directory: there is none, or it has no such env.

**Fix.** Run from the project root, point `--places` at the file, use a name listed after `Available:`, or pass `--universe-id` instead.

### `--env all` is refused

```
`--env all` is refused here. Restricting a player across every environment at once is never what someone means, and it is not undoable in one step either.
```

`ban`, `data` and `restart` word it for what they do. `analytics` says `` `--env all` is not supported here: name a single env. ``, and the other commands `` `--env all` names several universes; this command acts on one. Name one env. ``

**Cause.** By design: each env is a different experience, and nothing here acts on production because it matched a glob.

**Fix.** Name one env, and run the command once per env if you mean several.

### `group` has no group

```
no group id. Pass `--group <id>`, or run this where a rbxplace.toml names a group as its [owner].
```

**Cause.** `rbx-ops group` takes its group from `--group`, or from the `[owner]` of `rbxplace.toml`. The file has no `[owner]`, or its owner is a user rather than a group, and the message then says which.

**Fix.** Pass `--group <id>`.

## Roblox limits

### Rate limits

```
Rate limited by Roblox, waiting 51s...
```

This line is a notice, not an error: `rbx-ops` retries a `429` by itself, waiting as long as Roblox says the limit lasts. It gives up when Roblox asks for more than two minutes:

```
Roblox says this limit reopens in 300s, which is too long to wait here. Run the same command again after that.
```

`ban add` and `ban remove` hit a limit of their own, per player:

```
Roblox is still rate-limiting writes for 1234567890 in this universe. The limit is per player, so waiting a minute and re-running the same command is the fix; nothing was applied.
```

**Fix.** Wait, then run the same command again. Nothing was applied by the refused call.

### An analytics query that does not finish

```
Roblox did not finish this query within 60s. It is still running at ...; narrow the range with --days and try again.
```

**Cause.** Roblox queues large analytics queries, and this one outlasted the wait.

**Fix.** Ask for fewer days with `--days`, then run it again.

## Prompts

### A write that asks, with nobody to answer

```
Prompt error: ...
```

or, for `ads` with no campaign named:

```
which campaign should I pause? Pass an id, or --name to take a whole launch group. There is no terminal here to ask on
```

**Cause.** The write asks before it sends, and there is no terminal to answer: a scheduled job, a pipe.

**Fix.** Answer up front: `--yes` skips the confirmation of `ban`, `group`, `restart`, `data` and `ads` writes, together with `--apply`. Only in a job somebody has reviewed. `data delete-store` asks you to type the store's name, and `--yes` skips that too. An `ads` write with no campaign named needs the campaign id, or `--name` for a launch group. See [Confirmations](reference/safety.md#confirmations).
