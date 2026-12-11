# rbx-account

Switch the Roblox account that Studio, or the Roblox Player with `--player`, is signed in as, from the command line, without opening either.

```sh
rbx-account list              # signed-in accounts, * marks the active one
rbx-account current           # the active account
rbx-account qa                # switch Studio, by alias, username or user id
rbx-account                   # pick from a list
rbx-account qa --player       # switch the Roblox Player instead
```

[Quick start](quickstart.md){ .md-button .md-button--primary } [Commands](commands.md){ .md-button } [Aliases](configuration.md){ .md-button } [Troubleshooting](troubleshooting.md){ .md-button }

!!! warning "Windows only"
    `rbx-account` works on Windows. The macOS version is a stub that answers "macOS support is not yet tested" to every command, tracked in [issue #20](https://github.com/rbx-forge/kaji/issues/20), and no macOS build is released. Studio does not exist on Linux, where the tool says it is not supported.

**Nothing opens.** A switch changes the account Studio or the Player starts with next time, and launches nothing.

**Aliases a project can commit.** `rbxaccount.toml` names the accounts a project uses (`qa`, `assets`) by public user id, never a credential.

**Says which file chose.** Studio has one signed-in account for the whole machine, so a switch made through an alias says which file named it.

## When to reach for it

- Before a script that reads Studio's session, such as a [Lune](https://github.com/lune-org/lune) script using `getAuthCookie`, or any tool that borrows Studio's cookie: switch first, so it acts as the right account.
- Moving between a personal account and a group's or a QA account several times a day.
- Testing a game in the Player as another account, with `--player`, without signing out and in again.

## Install

=== "Rokit"

    ```sh
    rokit add rbx-forge/rbx-account
    ```

=== "mise"

    ```sh
    mise use --pin github:rbx-forge/rbx-account
    ```

=== "mise.toml"

    ```toml
    [tools]
    "github:rbx-forge/rbx-account" = "0.5.3"
    ```

Both read `rbx-forge/rbx-account`, the release mirror of the archives built in `rbx-forge/kaji`. The Windows zip, with a `SHA256SUMS`, is on the [releases page](https://github.com/rbx-forge/rbx-account/releases).

## Requirements

- Windows.
- Every account you switch to has signed in to Studio once on this machine. `rbx-account` switches between those accounts; it signs nobody in.
- For `--player`: the Roblox Player installed, and signed in once as any account.

---

A community tool under [MPL-2.0](https://github.com/rbx-forge/kaji/blob/main/tools/rbx-account/LICENSE), not affiliated with Roblox Corporation. Source and changelog on [GitHub](https://github.com/rbx-forge/kaji/tree/main/tools/rbx-account).
