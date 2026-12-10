# Troubleshooting

Every error goes to stderr after `Error:` and exits 1. When a lower-level error caused it, it follows under `Caused by:`.

## Nothing went wrong, but Studio did not do what was expected

### A place that opens empty and unsaved

The signed-in Studio account has no edit rights on that place, and Studio opened a detached copy: saving it would create a new experience. Sign in to Studio with an account that can edit the place (rbx-account switches accounts from the command line), then open it again.

### Nothing appears on Windows

`explorer.exe` is started and waited for, but its exit code is not read: it is not a reliable sign of success. A missing Studio, or no app registered for `roblox-studio:` links, therefore goes unnoticed and the success line is printed anyway. Check that Studio is installed.

### "Handed ... to Windows"

```text
✓ Handed place 123456789012345 to Windows
  rundll32.exe cannot tell whether anything opened it: if nothing appears, check that Roblox is installed on the Windows side.
```

Under WSL, PowerShell could not take the link and `rundll32.exe` did. It exits 0 whatever happens, so `rbx-open` cannot tell whether anything opened. If nothing appears, Studio (or the Roblox app, for `--play`) is missing on the Windows side.

### `--play` joins as the wrong account

The `roblox://` link carries no account: the client joins as whoever is signed in to the Roblox app. Sign in to the app as the account you want (rbx-account's `--player` switches it), then run the command again.

## Naming the place

### `all`

```text
`rbx-open` opens one place at a time. Name an env instead of `all`.
```

Name one env.

### Failed to read rbxplace.toml

```text
Failed to read rbxplace.toml. Use --places to point elsewhere, or pass the universe/place ids directly via per-subcommand flags.
```

There is no `rbxplace.toml` in the current folder, or it cannot be read; the reason follows under `Caused by:`. Run from the project root, pass `--places <path>`, or name the place without the file: `--place-id <id>` or `--universe-id <id>`.

### Failed to parse rbxplace.toml

```text
Failed to parse rbxplace.toml
```

The file is not valid TOML, or not the expected shape; the TOML error follows under `Caused by:`. A common cause is an env without `universe_id`, which is required in each env. See [rbxplace.toml](configuration.md).

The file is also checked as a whole, so errors about `[groups]`, `root` or two envs with one name can appear here even though `rbx-open` does not use those keys. Each names the key to fix.

### No environments defined

```text
No environments defined in rbxplace.toml.
```

`rbx-open` with no argument has no env to offer. Add an env table, or name the place another way.

### Environment not found

```text
Environment 'prd' not found in rbxplace.toml.
Available: dev, prod
```

The first argument is not an env of the file. Use one of the names listed. A first argument meant as a place file must end in `.rbxl` or `.rbxlx`; otherwise pass it with `--file`.

### Place not found

```text
Place 'mian' not found under [prod.places].
Available: lobby, main
```

Use one of the names listed, or leave the place out to pick it.

### An env with no places

```text
Environment 'dev' has no [<env>.places] entries to pick from.
```

The env has no `places` table. Add `places.<name> = <id>` under it, or pass `--place-id`.

### A universe with no places

```text
Universe 1234567890 reported no places. Check the id: a place id passed where a universe id belongs is the usual mistake.
```

```text
Could not resolve the root place of universe 1234567890. Check the id: this listing answers without any credential, so a missing cookie is not the cause. A place id passed where a universe id belongs is the usual mistake.
```

The id given to `--universe-id` is not a universe Roblox knows. Check it is a universe id, not a place id. To open a place by its id, use `--place-id`.

### The listing failed

```text
Failed to list places for universe 1234567890
Failed to resolve the root place of universe 1234567890
```

Roblox could not be reached, or answered with an error; the cause follows. Check the network and try again, or open by `--place-id`.

## Place files

### No such place file

```text
No such place file: game.rbxl
```

The path does not name a file. Paths are relative to the current folder.

### A file with another target

```text
A place file is opened on its own: `rbx-open game.rbxl` names the file to edit, so there is nothing left for another target to say.
```

A place file was combined with `--new`, `--place-id`, `--universe-id` or a place name. Drop the other target.

### A file with `--play`

```text
`--play` joins a place published on Roblox, and game.rbxl is a file on disk: the client has no id to join. Open it in Studio, or name the place it publishes to.
```

Drop `--play` to edit the file, or name the published place (`<env> <place>` or `--place-id`) to join it.

## New places

### `--new` with a target

```text
`--new` opens a brand-new place, so it cannot be combined with --place-id. Drop one: `rbx-open --new` for an empty place, or the target on its own to open a place that already exists.
```

The same message names `--universe-id` or `an env/place argument`. `--new` names no existing place, so any target contradicts it.

### Not a terminal

```text
`--new` picks a template interactively, and this is not a terminal. Pass `--baseplate`, or `--template <place-id>`.
```

The template list needs a terminal to draw in. In a script, pass `--baseplate` or `--template <id>`.

### No templates

```text
Roblox returned no Studio templates. Pass `--baseplate` for the stock one, or `--template <place-id>` for a specific one.
```

```text
Failed to list the Studio templates
```

The template listing came back empty, or failed. `--baseplate` and `--template` skip it.

## Handing the place over

### explorer.exe not found (Windows)

```text
Cannot find explorer.exe: neither SystemRoot nor WINDIR names an absolute Windows directory. Set SystemRoot (usually C:\Windows) and try again.
```

`explorer.exe` is started by its full path, built from `SystemRoot` or `WINDIR`, never looked up by name. Both are missing, empty or relative in this environment. Set `SystemRoot` to the Windows folder.

```text
Failed to start C:\Windows\explorer.exe
```

The program could not be started; the reason follows.

### open could not open it (macOS)

```text
/usr/bin/open could not open it (exit status: 1)
```

macOS has no app registered for the link, or the file is missing. Install Studio (or the Roblox app, for `--play`).

### Could not reach Studio from this Linux

```text
Could not reach Roblox Studio from this Linux. Tried:
  xdg-open: exit status: 3
  powershell.exe: not found
  /mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe: not found
  rundll32.exe: not found
  /mnt/c/Windows/System32/rundll32.exe: not found
Outside WSL, `xdg-open` needs an app registered for it: Studio has no native Linux build. Under WSL, check that interop is enabled and that Studio is installed on the Windows side.
```

Each program tried is listed with how it ended. The headline says "the Roblox Player" for `--play`, and names the file for a place file. Outside WSL, register an app for `roblox-studio:` links (Studio under Wine, for instance). Under WSL, check that Windows interop is on, so Windows programs can start, and that Studio is installed on Windows.
