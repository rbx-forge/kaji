# rbxplace.toml

`rbx-open <env> <place>` reads place ids from `rbxplace.toml`, the file rbx-deploy keeps its envs in. Names are an option, not a requirement: `--place-id`, `--universe-id`, a place file and `--new` read no file and work in any folder.

`rbx-open` looks for `rbxplace.toml` in the current folder. `--places <path>` reads it from somewhere else:

```sh
rbx-open prod main --places C:/dev/scratch/rbxplace.toml
```

## What rbx-open reads

```toml title="rbxplace.toml"
[prod]
universe_id = 9876543210
places.main = 123456789012345
places.lobby = 109876543210987

[dev]
universe_id = 9876543212
places.main = 345678901234567
```

- Each top-level table is an **env**: its table name is what `rbx-open <env>` takes.
- `universe_id` is required in each env, even though `rbx-open` opens by place id: a file without it does not parse.
- `places` maps a **place name** to a place id. An env with one place needs no place name on the command line; an env with no `places` cannot be opened by name.

The same file can hold what rbx-deploy reads (a top-level `[owner]`, `[codegen]` or `[groups]`, an env's `root` or `owner`). `rbx-open` ignores those, but the file is checked as a whole when it is read, so a file rbx-deploy refuses is refused here too: a `[groups]` entry naming an env that does not exist, a `root` that is not one of its env's places, two envs resolving to the same name. The full format is in [rbx-deploy's config files](../../rbx-deploy/docs/reference/config-files.md).

`owner`, `codegen` and `groups` are tables of their own, never envs, and `rbx-open all` is refused: it opens one place at a time. A key the format does not know is reported on stderr and otherwise ignored.

## Pickers

A missing argument becomes a picker:

| Command | What happens |
| --- | --- |
| `rbx-open` | Pick an env, then a place (or the env's only place) |
| `rbx-open prod` | The env's only place, or pick one |
| `rbx-open prod main` | No picker |

The pickers need a terminal. In a script, name both the env and the place, or pass `--place-id`.
