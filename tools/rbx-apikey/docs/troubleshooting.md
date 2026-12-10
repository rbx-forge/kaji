# Troubleshooting

The errors `rbx-apikey` users meet most, by what they say, with the cause and the fix. For a key that exists and does not work, start with [`rbx-apikey doctor`](doctor.md): it diagnoses the credential actually loaded.

## The session

Key administration is not on Open Cloud, so every command that lists, creates or changes keys signs in with a `.ROBLOSECURITY` cookie. See [Authentication](reference/authentication.md).

### No cookie

```
No Studio cookie found. Sign in to Roblox Studio with the account that holds the keys, pass --cookie, or set RBX_COOKIE.
```

**Cause.** No `--cookie`, no `RBX_COOKIE`, and no Studio session this run may use. A run with no terminal (CI, a pipe) never sends a signed-in Studio's session, and says so on stderr first.

**Fix.** On your machine, run from a terminal and answer `y`, or pass `--auto-cookie`. In CI, set `RBX_COOKIE` from a secret store, or better, manage keys from a workstation and let CI only read them.

### The cookie is empty

```
the Roblox session cookie is empty. RBX_COOKIE= (or --cookie "") means "no cookie", ...
```

**Cause.** `RBX_COOKIE` is set to nothing, which also keeps the Studio lookup out.

**Fix.** Give `RBX_COOKIE` a real value, or unset it so a signed-in Studio can be found.

### The session expired

```
the Roblox session has expired: Roblox refused the .ROBLOSECURITY cookie, so nothing was applied. ...
```

**Cause.** `update`, `regenerate` and `delete` check the session before their first write, and Roblox refused it. Nothing changed.

**Fix.** Sign in to Studio again, or replace `RBX_COOKIE` with a fresh value.

### A key made by another account

```
"deploy" was created by account 1234567890, and this session is builderman (156). Roblox would answer 404 and the key would stay. Sign in to that account and run this again.
```

**Cause.** The session follows whichever account Studio is signed into, and the key belongs to another one.

**Fix.** Sign Studio into the account that created the key, then run the command again. `list --remote` prints the account first.

## Creating keys

### Roblox refuses the name or the description

```
Roblox refused the name or the description, and does not say which. Sent name: "...". Sent description: "...". ...
```

**Cause.** Roblox answers `InvalidNameOrDescription` to a name or a description that carries `rbx` or `roblox`, without saying which field. `create --force` checks this before it deletes the working key, and stops with a message that names both values.

**Fix.** Set `name` or `description` on the key in `rbxapikey.toml` to drop the word, then run `create` again.

### Roblox fails with a 500

```
Roblox failed on this request rather than refusing it, so it names no field. These are the scope entries that were sent:
  ...
```

**Cause.** The key service throws instead of refusing a scope that carries a target part it does not accept.

**Fix.** Compare the scope entries listed with `rbx-apikey scopes list`, which shows the target each scope takes, and fix the declaration.

### Secret files git would publish

```
These files would hold key secrets in plain text, and git is not ignoring them:
...
Add these lines to the .gitignore at the root of the repository, then run the same command again:
```

**Cause.** The secret would be written to a file inside the repository that git does not ignore. The command stops before it creates, rotates or moves anything.

**Fix.** Add the lines the message prints to `.gitignore`. If git already tracks one of the files, the message also prints the `git rm --cached` to run; a secret that was ever pushed is published, so rotate it.

### A key with no IP allowlist

```
"deploy" has no allowed_cidrs. Either:
  - Add allowed_cidrs to the key in rbxapikey.toml
  - Add default_allowed_cidrs to [settings] in rbxapikey.toml
  - Use --no-ip to allow all IPs
```

**Cause.** `create` and `update` need an IP allowlist for the key, and neither the key nor `[settings]` declares one.

**Fix.** Declare the ranges the key may be used from, or pass `--no-ip` on purpose.

## The files

### No `rbxapikey.toml`

```
rbxapikey.toml not found - create it with at least:

  [keys.<name>]
  envs = ["<env>"]
  scopes = ["<scopeType>:<op1>,<op2>"]
```

**Fix.** Run from the directory that holds the file, or write one: see [Configuration](configuration.md).

### A key that targets an env, with no `rbxplace.toml`

```
this key targets env 'prod', which is resolved through rbxplace.toml, and there is none here. Point --places at it, or name the universe in rbxapikey.toml with universe_ids = [<id>] instead of envs.
```

**Fix.** Point `--places` at the project's `rbxplace.toml`, or declare the key with `universe_ids`.

### The env now points at another universe

```
Lockfile env 'prod' tracks universe_id 1234567890 but rbxplace.toml now resolves to 9876543210. Delete the [envs.prod] section in rbxapikey.lock.toml if intentional (or fix the env in rbxplace.toml).
```

**Cause.** `rbxplace.toml` changed since the lockfile recorded the env, and a key created for the old universe would not reach the new one.

**Fix.** If the move is meant, delete that section of the lockfile and run the command again. If not, fix `rbxplace.toml`.

### A lockfile from another version

```
rbxapikey.lock.toml has schema version 5, and this build reads v4: it was written by a newer rbx-apikey. Update this one.
```

**Fix.** Upgrade `rbx-apikey`: see [Installation](../../../docs/installation.md#upgrading). A lockfile from an older version is not migrated, and the message says how to move its keys over without leaving a live key with no record.

## Reading a key back

### `introspect` fails

```
introspect failed: ...

If that says the token is invalid or expired: the JWT inside the secret only works for about an hour after create or regenerate. `rbx-apikey regenerate deploy` issues a fresh one, then introspect again.
```

**Cause.** Roblox introspects a secret only while it is under an hour old.

**Fix.** Use [`doctor`](doctor.md), which identifies the key through the session rather than by introspecting it, or `regenerate` the key and introspect within the hour.

### `resolve` has nothing to print

```
"deploy": its secret was printed with --stdout and is not stored here. Read it from where you put it, or `rbx-apikey regenerate deploy` for a new one.
```

```
"deploy" has no entry in rbxapikey.lock.toml. Run `rbx-apikey create deploy` first.
```

**Fix.** Do what the message says: read the secret from where you stored it, `regenerate` it, or `create` the key first.

## A key that does not work

A `401` from any tool, with a key that exists, is one of two things Roblox does not tell apart: the wrong secret, or a machine outside the key's IP allowlist. A `403` with a scope hint is usually a key left over from another project in `RBX_API_KEY`. `rbx-apikey doctor` checks the loaded key's validity, scopes and allowlist (`--check-ip`) in one run: see [The checks](doctor.md#the-checks).
