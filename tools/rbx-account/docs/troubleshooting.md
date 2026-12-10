# Troubleshooting

Every error goes to stderr after `error:` and exits 1. When a lower-level error caused it, the cause follows after a colon.

## Platform

### Not supported on this platform

```text
rbx-account is not supported on this platform.
Studio stores its signed-in accounts in the Windows registry or the macOS keychain, and neither exists here.
```

A build for Linux or another system. Studio does not exist there.

### macOS

```text
macOS support is not yet tested. Contributions welcome!
```

```text
--player is Windows only for now.
```

The macOS version is a stub: every command stops on the first message, `--player` on the second. Tracked in [issue #20](https://github.com/rbx-forge/kaji/issues/20).

## Accounts

### No accounts found

```text
No accounts found. Log into Roblox Studio first.
```

Not an error (exit 0): `list` and the picker found no account signed in to Studio. Sign in to Studio with each account you want to switch to.

### The registry key is missing

```text
Could not open LoggedInUsersStore registry key. Is Roblox Studio installed?
```

```text
No 'users' value found in LoggedInUsersStore
```

Studio has not written its list of signed-in accounts on this machine. Install Studio and sign in once.

### No account matching a name

```text
No account found matching 'qa'. Use `rbx-account list` to see available accounts.
```

The name is not the user id, alias or username of an account signed in to Studio. An alias whose account is not signed in is skipped, so an alias can end here too. Run `rbx-account list`, and sign in to Studio as the account if it is missing.

### The picker in a script

```text
No account named, and --non-interactive forbids the picker. Pass an alias, username or user id, or run `rbx-account list` to see them.
```

Name the account.

### An alias file that does not parse

```text
Failed to parse aliases at C:\dev\scratch\game\rbxaccount.toml: ...
```

```text
Failed to read aliases at C:\dev\scratch\game\rbxaccount.toml: ...
```

The file named is not valid TOML, or not an `[aliases]` table of names and numbers, or cannot be read. Every command stops on it, since it is read before anything else. See [Aliases](configuration.md).

### Writing the account failed

```text
Failed to write credential: ...
```

Windows refused to update the `RobloxStudioAuthuserid` credential; the Windows error follows.

## Flag combinations

```text
--force only applies to --player: a Studio switch closes nothing.
```

Drop `--force`, or add `--player`.

```text
`list` and `current` read Studio only: the Player keeps no account this tool can read back. --player applies to switching.
```

Drop `--player` from `list` or `current`.

## The Roblox Player

### Not installed

```text
The Roblox Player is not installed: nothing handles roblox-player: links.
```

Install the Roblox Player, sign in once, and close it.

### The Player is open

```text
The Roblox Player is open, and it rewrites its sign-in when it exits. Close it first, or pass --force to close it, game in progress included.
```

Close the Player, or pass `--force`.

```text
The Roblox Player was opened during the switch. Close it, then retry.
```

A Player started between the check and the write. Nothing was written. Close it and run the command again.

### The Player is signed out

```text
The Roblox Player is signed out, so it holds no session to replace. Open the Roblox Player and sign in once, close it, then retry.
```

```text
Could not read C:\Users\you\AppData\Local\Roblox\LocalStorage\RobloxCookies.dat. Open the Roblox Player and sign in once, then retry.
```

The switch replaces the session in the Player's cookie store, and there is none (or no store yet). Open the Player, sign in as any account, close it, and run the command again.

```text
The Roblox Player signed out during the switch, so its cookie store no longer holds a session to replace. Nothing was written. Open the Roblox Player and sign in once, close it, then retry.
```

The same, discovered at the write.

### No Studio session for the account

```text
Studio lists QaAccount but holds no session for it. Sign in to Studio as QaAccount once, then retry.
```

The account is in Studio's list but Credential Manager holds no session for it, and the Player's session is obtained with it. Sign in to Studio as that account.

```text
The Studio session stored for 9876543210 is not in the expected format. Studio may have changed how it stores sessions.
```

The stored session could not be read: Studio may have changed how it stores sessions, and the tool needs an update.

### Roblox refused the session or the ticket

```text
Roblox rejected the Studio session of QaAccount (HTTP 401): it has expired or was signed out. Sign in to Studio as QaAccount again, then retry.
```

Sign in to Studio as the account again.

```text
Roblox did not issue a sign-in ticket for QaAccount (HTTP 429)
Roblox did not redeem the sign-in ticket (HTTP 500)
Roblox did not say whose the new session is (HTTP 503)
Roblox refused the sign-in ticket request (HTTP 403) without a CSRF token
Roblox refused to redeem the sign-in ticket (HTTP 403) without a CSRF token
```

Roblox answered with an error status (the codes above are examples). Nothing was written. Wait and run the command again.

```text
Roblox answered the ticket request without a ticket. The endpoint may have changed.
Roblox redeemed the sign-in ticket without setting a session. The endpoint may have changed.
Unexpected answer from users.roblox.com
```

Roblox answered in a shape the tool does not expect. Nothing was written. If it repeats, the tool needs an update.

```text
Roblox issued a session for user 1234567890, not QaAccount (9876543210). Nothing was changed.
```

The new session belongs to another account. Nothing was changed; report it.

### Could not reach Roblox

```text
Could not reach auth.roblox.com: ...
Could not reach users.roblox.com: ...
```

No answer, or no answer within 30 seconds. Check the network and run the command again. Nothing was written.

### Closing the Player failed (`--force`)

```text
Could not close the Roblox Player (process 4242): Windows refused to open it (...). Close it yourself, then retry.
```

```text
Could not close the Roblox Player (process 4242): Windows would not say which program it is (...). Close it yourself, then retry.
```

A Player the tool cannot close, for instance one running as administrator. Close it yourself.

```text
Could not close every Roblox Player (process 4242 had not exited 10 seconds after being closed). Closed: none. Still open: process 4242. Nothing was written: the Player's cookie store and Studio are as they were. Close the rest, then retry.
```

Some Players were closed and others were not. Nothing was written. Close the ones still open and run the command again.

```text
A Player was opened during the switch and cannot be closed. Nothing was closed or written, and the new Player session was not used: ...
```

A Player started during the exchange with Roblox and could not be closed. Close it and retry.

```text
The switch stopped after closing the Roblox Player (process 4242), which was not reopened: ...
```

The Player was closed but the store could not be written; the reason follows. The Player stays closed, and the store is as it was.

### The cookie store

```text
Could not keep a backup of the Player's cookie store: ...
Could not keep a backup at C:\Users\you\AppData\Local\Roblox\LocalStorage\RobloxCookies.dat.rbx-account.bak: ...
```

The backup could not be written. A backup that cannot be prepared stops the switch before anything is sent or closed. Check the folder is writable.

```text
C:\Users\you\AppData\Local\Roblox\LocalStorage\RobloxCookies.dat is not in the expected format: ...
The Player's cookie store is not text
Windows could not decrypt the Player's cookie store: ...
```

The store is not what the tool expects. Open the Player, sign in once, close it, and retry.

```text
The Player's cookie store changed during the switch and can no longer be decrypted. Nothing was written: ...
```

The Player rewrote its store during the switch. Close it and retry.

```text
Could not write C:\Users\you\AppData\Local\Roblox\LocalStorage\RobloxCookies.dat.rbx-account.<process>.<n>.tmp: ...
Could not replace C:\Users\you\AppData\Local\Roblox\LocalStorage\RobloxCookies.dat: ...
```

The new store could not be written beside the old one, or renamed over it. The old store is left whole.
