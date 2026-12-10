# Troubleshooting

An error goes to stderr after `error:` and exits 1; with `--json`, stdout also gets `{ "schema_version": 1, "error": "..." }`. A refusal starts with `refused:`, a run that stopped part way with `stopped:`. Warnings start with `warning:` and never change the exit code.

## Refusals

A refused run writes nothing. `apply --dry-run` reports the same refusal as `dry run: a run would be refused:`, and exits 1 too.

### Studio is running

```text
refused: Roblox Studio is running and a beta feature has to change. Studio may write the betas back when it exits (not measured), so they are not written while it runs. To go on: close every Studio, or set `studio_running = "skip-betas"` (or pass `--studio-running skip-betas`) to write the flags alone. Nothing was written.
```

A beta has to change, a Studio runs, and the policy is `refuse`. Close every Studio and run it again, or pass `--studio-running skip-betas` to write the flags now and the betas later. A Studio counts as running while `RobloxStudioBeta.exe`, `RobloxStudioInstaller.exe` or the exe recorded for the current build runs, for any user; right after Studio is closed, its process can take a moment to end.

The same message, after `stopped:`, ends a run when a Studio started between the plan and the write: rbx-flags checks again just before writing anything, so nothing is written then either.

### Changed by hand

```text
refused: a flag or a beta rbx-flags wrote was changed by hand since, and was left as it is. To go on: change the project file to match, or pass --force to overwrite it. Nothing was written.
```

A flag or beta the project declares was written by rbx-flags, then changed by someone or something else: the plan shows it as `conflict`. Make the project file say the value you want, or pass `--force` to overwrite the change. A Roblox update can turn a beta on by itself, which shows here too.

### Changed while working

```text
stopped: C:\Users\you\AppData\Local\Roblox\ClientSettings\ClientAppSettings.json changed while rbx-flags was working, so it was not written over. To go on: run it again.
```

The flags file, or `HKCU\Software\Roblox\RobloxStudio\BetaFeatureInformation`, changed between the read and the write. The lines after it say what was written before it stopped (the flags file can be, when the beta value is the one that changed). Run the command again.

## The project file

### No project file

```text
error: no rbxflags.toml here. `rbx-flags init` writes one, or pass --config <path>
```

`apply` and `check` need the project file. Run from the project root, pass `--config`, or run `rbx-flags init`. `show` and `reset` work without one.

### init over an existing file

```text
error: rbxflags.toml already exists: nothing was written
```

`init` never replaces a file. Edit it, or delete it first.

### A file that does not parse

```text
error: rbxflags.toml: ...
```

The TOML error follows the path: a syntax error, a missing policy key (every one is required), an unknown key (refused, so a typo is not ignored), a value that is not one of the policy's values. See [Configuration](configuration.md).

### A flag name or value

```text
error: rbxflags.toml: `RenderSurfaceAppearanceLocalAssets` has no fast flag prefix: FFlag, DFFlag, SFFlag, FInt, DFInt, FLog, DFLog, FString or DFString
```

```text
error: rbxflags.toml: `FFlagMy-Flag` is not a fast flag name: after `FFlag` it takes letters, digits and underscores
```

```text
error: rbxflags.toml: `FFlagRenderSurfaceAppearanceLocalAssets` takes a boolean, not the string "true"
```

Spell the name with its prefix, and give the value the type the prefix says: a boolean for `FFlag`, `DFFlag`, `SFFlag`; an integer for `FInt`, `DFInt`, `FLog`, `DFLog`; a string for `FString`, `DFString`.

```text
error: rbxflags.toml: `FFlagSomethingX_PlaceFilter` is a `_PlaceFilter` entry, whose value is a string: a value, then the ids it applies to. rbx-flags does not write filter entries yet, because whether Studio honours one set locally was not measured. Declare the flag without the suffix to set it everywhere
```

Names ending in `_PlaceFilter` or `_DataCenterFilter` are refused. Declare the flag without the suffix.

### An empty reason

```text
error: rbxflags.toml: flag `FFlagRenderSurfaceAppearanceLocalAssets` has an empty `reason`: say why the project needs it
```

```text
error: rbxflags.toml: a beta id is empty
```

Every flag and beta needs a `reason` that is not blank, and a beta needs an id.

### A beta Studio does not list

```text
error: Studio lists no beta feature `CreateAssetAsync`. If it is new, open Studio once since the update that brought it, so Studio lists it. The ids Studio lists: ...
```

Check the id against `rbx-flags show --betas`. A beta that arrived with a Studio update is listed once Studio has run since that update.

## The flags file

### Not a JSON object

```text
error: C:\Users\you\AppData\Local\Roblox\ClientSettings\ClientAppSettings.json: it is not a JSON object, so rbx-flags leaves it alone
```

```text
error: C:\Users\you\AppData\Local\Roblox\ClientSettings\ClientAppSettings.json: it is not valid JSON (...), so rbx-flags leaves it alone
```

rbx-flags never writes over a file it cannot read as a JSON object, and every command reads it. Fix the file by hand, or move it away (a copy may be in `%LOCALAPPDATA%\rbx-flags\backups\`).

### Read-only

```text
error: C:\Users\you\AppData\Local\Roblox\ClientSettings\ClientAppSettings.json is read-only. rbx-flags never changes that attribute: clear it yourself if the file should change
```

Clear the read-only attribute if the file should change.

### A value rbx-flags cannot replace

```text
error: FFlagSomething holds {"a":1} in C:\Users\you\AppData\Local\Roblox\ClientSettings\ClientAppSettings.json: rbx-flags only replaces a boolean, a number or a string
```

The key of a declared flag holds something other than a boolean, a number or a string (an object, an array, `null`), which rbx-flags cannot record to put back later. Fix that key by hand.

### Keys found twice

```text
warning: the flags file holds FFlagSomething more than once. The last value is the one shown, and a write by rbx-flags keeps only that one.
```

A warning. The next write keeps the last value only.

### A legacy file

```text
Legacy flags files (left in a Studio version folder):
  C:\Users\you\AppData\Local\Roblox\Versions\version-0123456789abcdef\ClientSettings\ClientAppSettings.json
  warning: Studio ignores a legacy file while the file above exists (measured), so it is not drift. `legacy = "remove"` has apply delete it, after a copy.
```

A warning under `legacy = "report"`. Set `legacy = "remove"` to have `apply` delete it.

## The betas

### Studio has not written them yet

```text
error: Studio's beta features: HKCU\Software\Roblox\RobloxStudio has no BetaFeatureInformation: open Studio once and look at File > Beta Features, so Studio writes it
```

The project declares betas (or rbx-flags wrote some before) and Studio has not written its list. Open Studio, look at File > Beta Features, close Studio, and run it again.

### A value rbx-flags does not fully understand

```text
error: Studio's beta features: the value does not read back to the same bytes: rbx-flags does not know every part of it, so it will not write it
```

Encoding the decoded value again would not give back the bytes Studio wrote, so writing it could lose something. rbx-flags refuses. Set the beta in Studio's File > Beta Features instead, and report it. Other `Studio's beta features: ...` errors about the value's shape (no `@Variant(...)`, a map missing, an offset) mean the same: the value is not what rbx-flags can read.

```text
error: HKCU\Software\Roblox\RobloxStudio\BetaFeatureInformation is a REG_SZ, not the REG_BINARY Studio writes
```

The value has another type than Studio writes, and rbx-flags stops rather than read it.

### Written, but reads back different

```text
stopped: Studio's beta features: the value was written, but the registry reads back a different one: something else wrote it at the same time. The ledger records the betas as written, so the next run shows what differs. `reg import "C:\Users\you\AppData\Local\rbx-flags\backups\BetaFeatureInformation-<time>.reg"` puts back the value before
```

Another program wrote the value at the same moment. Run `rbx-flags check` to see what differs; `reg import` the named file to put back the value from before the run.

## The machine

### Not Windows

```text
error: rbx-flags runs on Windows only for now: where Studio keeps its flags and betas on macOS was not measured
```

Every command stops on macOS and Linux.

### Windows could not answer

```text
error: could not list the running processes, so whether Studio runs is unknown: ...
```

```text
error: Windows did not give the LocalAppData folder
```

rbx-flags stops rather than guess whether Studio runs, or where the flags file is. Run it again; the Windows error follows the message.

### The ledger

```text
error: C:\Users\you\AppData\Local\rbx-flags\state.toml: ...
```

The ledger is not valid TOML any more. It records what rbx-flags wrote and the values before, which `reset` puts back, so fix it by hand rather than delete it.

## Warnings

```text
warning: SFFlagSomething is synchronized from the game server: a local value is likely ignored
```

An `SF` flag. Declared all the same; it likely does nothing locally.

```text
warning: not found in Studio version-0123456789abcdef: FFlagMisspelled. A misspelled or retired flag does nothing. A flag Roblox stores under a version suffix can also show here.
```

The name was found neither in Studio's executable nor in its Lua. Check the spelling. See [Flag names](configuration.md#flag-names).

```text
warning: no installed Studio recorded: the flag names were not checked
warning: the flag names were not checked: ...
```

No Studio is installed, or the search failed. The run goes on.

## `check --online`

```text
error: could not fetch https://clientsettingscdn.roblox.com/v2/settings/application/PCStudioApp: ...
```

```text
error: the served settings are not the expected document: ...
```

The address could not be reached, or answered something else than the settings document. `check` without `--online` needs no network.
