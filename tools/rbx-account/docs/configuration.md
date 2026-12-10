# Aliases

An alias is a short name for an account: `rbx-account qa` instead of a username or a user id. Aliases are optional; usernames and user ids always work.

```toml title="rbxaccount.toml"
[aliases]
qa = 9876543210
assets = 1122334455
```

Each entry maps a name to a Roblox user id, written as a number. The file holds public user ids, never a credential.

## The two files

| File | Where it is looked for | For |
| --- | --- | --- |
| `rbxaccount.toml` | The current folder, then each parent folder up to the root; the first found is used | The accounts a **project** uses: a group's account, a QA account. Safe to commit |
| `.rbxaccount.toml` | Your home folder | Your own accounts |

Both are read, and they merge name by name: on a name both define, the project file wins. Neither file existing is normal. `rbx-account list` prints the paths of the files in effect.

## How an alias is used

A name is first matched against the user ids of the accounts signed in to Studio, then against the aliases, then against usernames ([How a name is resolved](commands.md#how-a-name-is-resolved)). An alias pointing at an account that is not signed in to Studio is skipped, and the name is tried as a username.

**One account for the whole machine.** Studio has one active account, so a switch made through a project's alias applies to every other checkout too. A switch through an alias says which file chose it:

```text
Switched to QaAccount (9876543210)
  alias from this project - Studio stays on this account until you switch again
```

`this project` is `rbxaccount.toml`, `your personal aliases` is `~/.rbxaccount.toml`. A wrong account shows up there rather than later as a permission error.

## Errors

A file that cannot be read or parsed stops every command, the picker included:

```text
error: Failed to parse aliases at C:\dev\scratch\game\rbxaccount.toml: ...
```

The TOML error follows. A user id written as a string (`qa = "9876543210"`) is one such error: write it as a number.
