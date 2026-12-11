# rbx init

Create a group, a universe and its places from the command line, and record them in `rbxplace.toml` as you go. Universes and places are created and renamed with your Open Cloud API key when one is set, and with the [session cookie](cookie.md) otherwise; groups take the cookie only. See [Credentials](#credentials).

```sh
rbx init create-group --name "My Studio" --icon assets/group-icon.png --public --record
rbx init create-universe --name "[TEST] My Game" --env test
rbx init create-place --universe-id 987654321 --name "Lobby" --place lobby
```

Each step writes what it created into `rbxplace.toml`, so no id is copied by hand. Missing names are asked for on a terminal. Every question comes before the creation, which cannot be undone.

Already have a group and universes? `rbx init list-universes --group <id>` prints the ids; write the envs yourself ([the file](env.md#the-file)) and check with `rbx env list`.

## Credentials

| Command | With `RBX_API_KEY` / `--api-key` set | Without a key |
| --- | --- | --- |
| `create-universe` | the key, `universe:write` (plus `universe.place:write` for `--name`) | the cookie |
| `create-place` | the key, `universe.place:write` | the cookie |
| `rename-place`, `rename-universe` | the key, `universe.place:write` | the cookie |
| `create-group`, `list-groups` | the cookie: Roblox takes no key for these | the cookie |
| `list-universes`, `list-places` | nothing | nothing |

Without a key, nothing changes: every command sends the requests it always did. A blank `RBX_API_KEY=` counts as no key.

!!! warning "Both scopes on all experiences"
    Roblox refuses these routes to a key whose scope is narrowed to some experiences, even to the very universe being written to. Measured on 2026-12-11:

    - `universe:write` bound to one experience: `403 Scope must be configured to allow all resources.` on universe creation.
    - `universe.place:write` bound to the universe in the path: `403 Resources not authorized.` on place creation.

    Grant both on **all experiences**. With [rbx-apikey](../../rbx-apikey/docs/configuration.md), that is `all_universes = true` on the key's entry.

Roblox documented the two creation routes for API keys on 2026-12-10, marked **Experimental**: their behaviour may change. What was measured with them:

- A universe made with a key is private and inactive, named `<user>'s Place: <date>_1` until renamed. `--name` renames its root place through Open Cloud (`PATCH /cloud/v2/universes/{universe}/places/{place}`), and the universe follows.
- `--group` works with a key whose owner holds the top role in the group. Without `--group`, the universe goes to the key's owner. `--user` or `[owner] type = "user"` cannot pick anyone else: Roblox creates under whoever owns the credential.
- `rename-place` with a key needs the place's universe: `--universe-id`, or the env of `rbxplace.toml` that lists the place.
- The confirmation names the credential (`With the API key from --api-key / RBX_API_KEY: ...`) rather than an account, since no Roblox route says who owns a key.

### When the key is refused

A `401` or a `403` on these routes means Roblox refused the key before doing anything, so nothing was created or renamed. `rbx init` then says which scope the key needs and that it has to cover all experiences, and:

- falls back to the cookie with a warning, if the run already has one without asking anybody: `--cookie`, `RBX_COOKIE`, or `--auto-cookie`;
- otherwise stops and gives both ways out: give the key the scope on all experiences, or unset `RBX_API_KEY` (and drop `--api-key`) to use the cookie.

Any other failure never falls back. A `400` is the key accepted and the request refused (a bad `--template-place-id` answers `400 Invalid template place.`), which the cookie would not change. After a `5xx` or a network error the universe or place may exist, and sending the request again with the cookie could make a second one, which cannot be deleted.

## Commands

### rbx init create-group

Create a group. Costs 100 Robux.

| Flag | Required | Description |
| --- | --- | --- |
| `--name` | yes | Display name |
| `--icon` | yes | PNG or JPEG |
| `--description` | no | Description |
| `--public` | no | Anyone can join (default: invite only) |
| `--record` | no | Write the group as `[owner]` in `rbxplace.toml`, creating the file if needed |
| `--yes` / `-y` | no | Skip the confirmation |

`--record` refuses before spending anything if the file already has an `[owner]` or does not parse, so a failed script can be re-run without buying a second group. Roblox decides which accounts may create a group; its docs do not list the conditions.

### rbx init create-universe

Create a universe with a root place, from Roblox's empty baseplate or a template.

| Flag | Description |
| --- | --- |
| `--group` / `--user` | Owner. Without either: `[owner]` in `rbxplace.toml`, else your account |
| `--template-place-id` | Place to clone (default: empty baseplate) |
| `--name` | Name, which Roblox shows from the root place |
| `--env` | Env to record it as. Asked for on a terminal |
| `--place` | Key for the root place (default `main`; another key also writes `root`) |
| `--no-record` | Leave `rbxplace.toml` alone. Not combinable with `--env` or `--place` |
| `--yes` / `-y` | Skip the confirmation |

```
$ rbx init create-universe
  Universe name (empty to keep the template's): My Test Game
  Env name in rbxplace.toml: (my_test_game) test
⚠ As builderman (156): create universe 'My Test Game' under group 1234567 and record it as [test]? [y/N] y
Created universe (id 9876543299) with root place (id 111222333)
Added [test] to rbxplace.toml
```

| The run | Recorded in `rbxplace.toml` |
| --- | --- |
| `--no-record` | no |
| `--env <name>` | yes, even with `--yes` or without a terminal. A missing file or an existing env is an error |
| no `--env`, on a terminal, file present | yes, after asking |
| no `--env`, with `--yes`, without a terminal, or no file | no |

It extends `rbxplace.toml` but never creates it.

### rbx init create-place

Add a place to an existing universe. It is recorded under the env whose `universe_id` matches.

| Flag | Description |
| --- | --- |
| `--universe-id` | The universe (required) |
| `--template-place-id` | Place to clone |
| `--name` | Name. Asked for on a terminal |
| `--place` | Key under `[<env>.places]`. Asked for on a terminal |
| `--no-record` | Leave `rbxplace.toml` alone |
| `--yes` / `-y` | Skip the confirmation |

If several envs use the universe, pass `--env`.

### rbx init rename-place

| Flag | Description |
| --- | --- |
| `--place` | The place **id** (required) |
| `--name` | New name (required) |
| `--universe-id` | The place's universe. Only with an API key, and only when no env of `rbxplace.toml` lists the place |
| `--yes` / `-y` | Skip the confirmation |

!!! warning "`--place` is an id here"
    Everywhere else `--place` is a key from `rbxplace.toml`. Here it is a number; `--place lobby` does not parse.

### rbx init rename-universe

Rename a universe, through its root place.

| Flag | Description |
| --- | --- |
| `--universe-id` | The universe (required) |
| `--name` | New name (required) |
| `--yes` / `-y` | Skip the confirmation |

### rbx init list-groups

The groups your account is in, with role and rank. Needs the cookie.

### rbx init list-universes

A group's universes, published or not. Needs no credential.

| Flag | Description |
| --- | --- |
| `--group` | The group (required) |

### rbx init list-places

A universe's places. Needs no credential. Takes `--universe-id`.

## The listings are public

`list-universes` and `list-places` answer anonymously, for private universes too: the existence, id and name of a universe or place are public on Roblox. Do not count on an unlisted universe to keep a project quiet, and rename test places before creating them under a real account, since Roblox's default names include the owner's username.
