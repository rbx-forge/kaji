# Configuration

`rbx-grant` reads two files, both optional: `rbxgrant.toml` for the list of assets, and `rbxplace.toml` for the universe when you pass `--env`. Everything else is on the command line.

## rbxgrant.toml

The project's list of asset ids to grant, in the current directory. It holds one key:

```toml title="rbxgrant.toml"
assets = [
  1234567890, # lobby music
  1234567891, # door sound
]
```

| Key | Type | Meaning |
| --- | --- | --- |
| `assets` | array of integers | The asset ids to grant. Required when the file is there |

**When it is read.** Only when the command line gives no id and no `--file`. Ids given explicitly are never added to it: `rbx-grant 1234567892 --env prod` grants that one id, not it and the whole list. The file is always looked up in the current directory: there is no flag to point elsewhere, so run the command from the project root.

**What it refuses.** An unknown key is an error, so a typo (`asset = [...]`) is reported instead of read as an empty list. A file that is there but does not parse stops the run with `reading rbxgrant.toml` and the parser's reason. An `assets` list that is empty stops the run with `No asset ids given.` A byte order mark at the start of the file is ignored.

**Repeats** are sent once, and the first line of the run counts the ones dropped.

A comment per entry is the point of the file: an id says nothing about what it is, and a grant cannot be revoked. Review the list in a pull request like any other change.

## rbxplace.toml

With `--env <name>`, the universe is the `universe_id` of the `[<name>]` section of `rbxplace.toml`, the file other rbx-forge tools share:

```toml title="rbxplace.toml"
[prod]
universe_id = 9876543210
[prod.places]
main = 109876543210987
```

`rbx-grant` reads only the env's `universe_id`. `--places <path>` points at another file; without `--env` the file is not read at all, and `--universe-id <id>` needs none.

`--env` names one env. `--env all` and an env group are refused, since a grant goes to one universe: name one env, or pass `--universe-id`. An env the file does not have is refused with the list of the ones it has.

## Environment

| Variable | Meaning |
| --- | --- |
| `RBX_API_KEY` | The Open Cloud API key, when `--api-key` is not given. An empty or blank value counts as no key |
