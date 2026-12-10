# Quick start

The first task: give a project's QA account an alias, switch Studio to it, and switch back.

## 1. Install

=== "mise.toml"

    ```toml
    [tool_alias]
    rbx-account = "github:rbx-forge/kaji"

    [tools]
    rbx-account = { version = "latest", version_prefix = "rbx-account-v" }
    ```

=== "mise commands"

    ```sh
    mise config set tool_alias.rbx-account "github:rbx-forge/kaji"
    mise use --pin "rbx-account[version_prefix=rbx-account-v]"
    ```

Windows only: see [the platform note](index.md).

## 2. Sign each account in to Studio once

`rbx-account` switches between the accounts Studio already knows. In Studio, sign in with each account you will switch to (Studio keeps every account signed in), then:

```sh
rbx-account list
```

```text
  MainAccount (1234567890) *
  QaAccount (9876543210)
```

`*` marks the account Studio is on. An account missing here has never signed in to Studio on this machine.

## 3. Give it an alias

In the project root:

```toml title="rbxaccount.toml"
[aliases]
qa = 9876543210
```

It holds public user ids only, so it can be committed. See [Aliases](configuration.md).

## 4. Switch

```sh
rbx-account qa
```

```text
Switched to QaAccount (9876543210)
  alias from this project - Studio stays on this account until you switch again
```

The next Studio you open, and the next tool that reads Studio's session, is QaAccount. Check it at any time:

```sh
rbx-account current
```

```text
QaAccount (9876543210)
```

## 5. Switch back

By username, user id or alias, or from the list:

```sh
rbx-account MainAccount
rbx-account
```

## In a script

Pass `--non-interactive`, so a missing name fails instead of waiting for a picker nobody sees, and read state with `--json`:

```sh
rbx-account qa --non-interactive
rbx-account current --json
```

```json
{"account":{"user_id":"9876543210","username":"QaAccount"}}
```

Next: switch the Roblox Player the same way with [`--player`](commands.md#the-roblox-player).
