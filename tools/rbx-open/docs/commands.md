# Commands

`rbx-open` is one command with no subcommand:

```text
rbx-open [OPTIONS] [ENV] [PLACE]
```

It names one place, by one of five means, and hands it to Studio (or to the Roblox client with `--play`). The first of these that the command line names is used:

1. a place file: `--file <path>`, or a first argument ending in `.rbxl` or `.rbxlx`;
2. `--new`;
3. `--place-id <id>`;
4. `--universe-id <id>`;
5. `<env> [place]` in `rbxplace.toml`, with a picker for what is left out.

## Arguments and flags

| Argument or flag | Meaning |
| --- | --- |
| `[ENV]` | An env of `rbxplace.toml` (`prod`, `staging`), or a `.rbxl` / `.rbxlx` path. Left out, a picker opens |
| `[PLACE]` | A place of that env (`main`, `lobby`). Left out, the env's only place is taken, or a picker opens |
| `--places <path>` | Where `rbxplace.toml` is. Default: `rbxplace.toml` in the current folder |
| `--place-id <id>` | A place by id. Reads no file, so it works in any folder. Wins over `--universe-id` and `<env> <place>` |
| `--universe-id <id>` | List the universe's places from Roblox and open one. A universe with one place opens without asking. Wins over `<env> <place>` |
| `--file <path>` | A place file whose name has no `.rbxl` / `.rbxlx` extension |
| `--new` | A new place from one of Roblox's templates, picked from a list |
| `--baseplate` | With `--new`: Roblox's baseplate, no list |
| `--template <id>` | With `--new`: this template place id, no list |
| `--play` | Join the place in the Roblox client instead of opening it in Studio |
| `-h`, `--help` | Print help (`-h` for a summary) |
| `-V`, `--version` | Print the version |

No flag takes a credential, and there is no `--json`: the only output is one line saying what was opened.

## Naming the place

### By name

```sh
rbx-open prod main    # env prod, place main
rbx-open staging      # the only place of staging
rbx-open              # pick an env, then a place
rbx-open prod main --places C:/dev/scratch/rbxplace.toml
```

The names come from `rbxplace.toml` ([format](configuration.md)). An env with exactly one place needs no place name; an env with several opens a picker, its places in name order. `all` is refused: `rbx-open` opens one place at a time.

### By id

```sh
rbx-open --place-id 123456789012345
```

Builds the link from the number alone: no file is read and no network call is made.

### By universe

```sh
rbx-open --universe-id 9876543210
```

Lists the universe's places from Roblox, without a credential, and asks which one. Each row shows the place's name and id, and the start place is marked `(start place)`. A universe with one place opens it without asking.

## A place file

```sh
rbx-open game.rbxl
rbx-open --file C:/dev/scratch/place-backup
```

A first argument is taken as a file only when it ends in `.rbxl` or `.rbxlx` (in any case), so an env named `prod` is never mistaken for a file called `prod`. `--file` takes any name. The path is made absolute and handed to the system's opener, so the file association decides which Studio opens it.

A file is opened on its own: with `--play`, `--new`, `--place-id`, `--universe-id` or a place name it is refused.

## A new place

```sh
rbx-open --new                       # pick one of Roblox's templates
rbx-open --new --baseplate           # the baseplate, no list
rbx-open --new --template 109876543210987
```

`--new` is Studio's "New Experience". Without `--baseplate` or `--template` it lists Roblox's templates (no credential), baseplate first, and asks which one. The list needs a terminal: in a script, pass `--baseplate` or `--template`. `--baseplate` makes no network call at all. `--template` takes any place id Studio is allowed to open, including one of your own.

Nothing is created on Roblox. Studio loads the template's content, then unbinds the session from it, so the place exists only in Studio until you publish it with "Publish to Roblox As". Data stores do not work before that. The output says so:

```text
$ rbx-open --new --baseplate
✓ Opening a new place from template 95206881
  Not on Roblox yet: the first save there creates the experience.
```

Picked from the list, the line names the template: `✓ Opening a new <name> place (template <id>)`.

`--new` cannot be combined with `--place-id`, `--universe-id`, an env or place argument, or `--play`.

## Playing instead of editing

```sh
rbx-open prod main --play
rbx-open --place-id 123456789012345 --play
```

`--play` keeps every way of naming a published place and changes the app: the place is joined in the Roblox client, through the `roblox://experiences/start?placeId=<id>` link. It does not choose an account: the client joins as whoever is signed in to it. It is refused with `--new` or a place file, which have nothing published to join.

## How the place is handed over

Studio gets a `roblox-studio:1+task:EditPlace+placeId:<id>+universeId:0` link; a file is passed as its absolute path. The link or path goes to:

- **Windows**: `explorer.exe`, started by its full path from `SystemRoot` (or `WINDIR` when `SystemRoot` is missing or not absolute), with no shell in between.
- **macOS**: `/usr/bin/open`.
- **Linux**: `xdg-open`.
- **WSL**: PowerShell on the Windows side (`Start-Process` for a link, `Invoke-Item -LiteralPath` for a file), then `rundll32.exe`. A file's path is converted with `wslpath -w` first.

What it can tell:

- On Windows, `explorer.exe` failing to start is an error, but its exit code is not read, so a missing Studio goes unnoticed.
- On macOS and Linux, `open` and `xdg-open` report a link or file they cannot open, and that is an error.
- Under WSL, if both PowerShell and `rundll32.exe` fail, the error lists each program and how it ended. `rundll32.exe` exits 0 whatever happens, so when it is the one that took the link, the line says the place was handed to Windows, not that it opened:

```text
✓ Handed place 123456789012345 to Windows
  rundll32.exe cannot tell whether anything opened it: if nothing appears, check that Roblox is installed on the Windows side.
```

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | The place was handed to Studio or the client, and the opener reported no failure |
| 1 | An error: a refused combination, a name not in `rbxplace.toml`, a file that does not exist, a failed listing, an opener that failed |
| 2 | The command line could not be parsed (an unknown flag, `--baseplate` without `--new`, `--play` with `--new`) |

Errors go to stderr, prefixed with `Error:`. See [Troubleshooting](troubleshooting.md) for each one.
