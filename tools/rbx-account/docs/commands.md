# Commands

```text
rbx-account [OPTIONS] [NAME] [COMMAND]
```

| Command | What it does |
| --- | --- |
| `rbx-account <name>` | Switch to an account: the same as `rbx-account use <name>` |
| `rbx-account` | Pick the account from a list |
| `rbx-account use <name>` | Switch to an account by alias, username or user id |
| `rbx-account list` | List the accounts signed in to Studio |
| `rbx-account current` | Show the account Studio is on |
| `rbx-account help [command]` | Print help |

## Flags

Every flag is accepted before or after the command: `rbx-account --json list` and `rbx-account list --json` are the same.

| Flag | Meaning |
| --- | --- |
| `--no-color` | Never colour the output. The `NO_COLOR` environment variable does the same |
| `--non-interactive` | Fail instead of opening the picker when no account is named, so a script never hangs |
| `--json` | One JSON document from `list` and `current`. Implies `--no-color`. The other commands ignore it |
| `--studio` | Switch Studio. The default; needed only with `--player`, to switch both |
| `--player` | Switch the Roblox Player instead of Studio. See [The Roblox Player](#the-roblox-player) |
| `--force` | With `--player`: close an open Player first, game in progress included. It is not reopened. Refused without `--player` |
| `-h`, `--help` | Print help (`-h` for a summary) |
| `-V`, `--version` | Print the version |

## How a name is resolved

`<name>` is tried, in order, as:

1. the user id of an account signed in to Studio;
2. an [alias](configuration.md), when the account it points at is signed in to Studio (an alias pointing at an account that is not is skipped);
3. the username of a signed-in account, case ignored.

Only accounts signed in to Studio can be switched to, in Studio or in the Player.

## `rbx-account use <name>`

Switch Studio to the account. Studio keeps its one active account for the whole machine, so the switch applies to every project and every tool that reads Studio's session, until the next switch. Nothing is opened, and a running Studio is not touched.

```sh
rbx-account use 9876543210
rbx-account use QaAccount
rbx-account qa                 # the shorthand
```

```text
Switched to QaAccount (9876543210)
  alias from this project - Studio stays on this account until you switch again
```

The second line appears only when an alias named the account, and says which file it came from: `this project` (`rbxaccount.toml`) or `your personal aliases` (`~/.rbxaccount.toml`).

## `rbx-account` (the picker)

With no name, a list of the signed-in accounts opens, Studio's account marked `*` and selected. Escape closes it without switching. With `--non-interactive` it is an error instead. With `--player` alone, no account is marked: the Player's account cannot be read back.

When no account has signed in to Studio, it prints `No accounts found. Log into Roblox Studio first.` and exits 0.

## `rbx-account list`

```text
  MainAccount (1234567890) *
  QaAccount (9876543210)

  project aliases: C:\dev\scratch\game\rbxaccount.toml
  personal aliases: C:\Users\you\.rbxaccount.toml
```

`*` marks Studio's account. The alias files in effect are listed below, when there are any. With no account signed in to Studio, it prints `No accounts found. Log into Roblox Studio first.` and exits 0.

```sh
rbx-account list --json
```

```json
{"accounts":[{"user_id":"1234567890","username":"MainAccount","active":true},{"user_id":"9876543210","username":"QaAccount","active":false}]}
```

`user_id` is a string. `active` is true for Studio's account. With no account, `accounts` is an empty array.

## `rbx-account current`

```text
MainAccount (1234567890)
```

`No active account.` when Studio has none. A user id Studio holds without a matching signed-in account shows as `unknown`.

```sh
rbx-account current --json
```

```json
{"account":{"user_id":"1234567890","username":"MainAccount"}}
```

`account` is `null` when Studio has no active account, and `username` is `null` when the active user id is not among the signed-in accounts.

`list` and `current` read Studio only. With `--player` they are refused.

## The Roblox Player

`--player` switches the Player rather than Studio, with the same accounts and aliases:

```sh
rbx-account qa --player              # the Player, signed in as qa
rbx-account qa --studio --player     # both apps
rbx-account --player                 # pick from a list
rbx-account qa --player --force      # close an open Player first
```

```text
Switched the Player to QaAccount (9876543210) - it opens signed in next time
```

With `--studio --player`, a `Switched Studio to ...` line follows. With `--force`, `Closed the Roblox Player` comes first when one was open.

What it needs:

- **The Player signed in once, as any account.** The switch replaces the session in the Player's cookie store, and a signed-out Player has none to replace. Sign in to it once, close it, and every switch after that works.
- **The Player closed.** An open Player writes its sign-in back when it exits, so `--player` is refused while one runs. `--force` closes it for you, game in progress included, and does not reopen it: every open Player is terminated (not asked to close, since a Player that exits normally writes its store first) and waited for.
- **A Studio session for the account.** The Player's new session is obtained with the account's Studio session.

How a switch runs, everything that can fail without changing anything first:

1. Check that the Player is installed (something handles `roblox-player:` links), and, without `--force`, that it is not running.
2. Read the account's Studio session from Credential Manager.
3. Read and check the Player's cookie store, `%LOCALAPPDATA%\Roblox\LocalStorage\RobloxCookies.dat`: it must hold a session.
4. With `--force`, find every open Player.
5. Prepare a backup of the store.
6. Send the Studio session to `auth.roblox.com` for a single-use sign-in ticket, redeem it for a session of the Player's own, and check with `users.roblox.com` that the new session is the account's.
7. With `--force`, close the open Players.
8. Write the new session into the store, changing nothing else in it, through a temp file renamed over it.
9. With `--studio`, switch Studio last.

A refusal before step 7 leaves both apps as they were. Sessions go only to Roblox's own hosts, over HTTPS, without following a redirect, and are never printed. A connection may take 10 seconds to open, a read 20 seconds, a whole request 30 seconds. These are the only network calls the tool makes, and only `--player` makes them.

### The backup

The store as it was before the switch is kept beside it as `RobloxCookies.dat.rbx-account.bak`, encrypted for your Windows user like the store, and replaced at each switch. It holds the Player's previous session: treat it like the store itself. With the Player closed, copying it back over `RobloxCookies.dat` undoes the switch. A switch that stops before writing keeps the previous backup.

## Where the accounts are

On Windows, Studio lists its signed-in accounts in the registry (`LoggedInUsersStore`, under `HKCU`) and keeps the active user id in Credential Manager (`RobloxStudioAuthuserid`). A Studio switch rewrites that credential and nothing else.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Done, including a picker closed without choosing and a machine with no account signed in |
| 1 | An error. The message follows `error:` on stderr ([Troubleshooting](troubleshooting.md)) |
| 2 | The command line could not be parsed (an unknown flag or command) |
