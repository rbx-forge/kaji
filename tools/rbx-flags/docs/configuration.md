# Configuration

`rbxflags.toml` is the project file: the flags and betas the project needs, and the policy that decides what rbx-flags does with what it finds. `rbx-flags init` writes it with every policy key commented. Every command reads `rbxflags.toml` in the current folder; `--config <path>` reads another file.

```toml title="rbxflags.toml"
[policy]
file = "shared"
legacy = "report"
foreign = "keep"
studio_running = "refuse"

[flags.FFlagRenderSurfaceAppearanceLocalAssets]
value = true
reason = "draw a local rbxasset:// image on a MaterialVariant in Studio, no upload"

[betas.CreateAssetAsync]
enabled = true
reason = "AssetService:CreateAssetAsync answers 'not available yet' without it"
```

An unknown key, anywhere in the file, is refused, so a typo is an error rather than a setting silently ignored. A UTF-8 BOM at the start of the file is accepted.

## `[policy]`

**Every policy key is required**: what the tool does is written in the project, never left to a default nobody sees.

| Key | Values | What it decides |
| --- | --- | --- |
| `file` | `"shared"` | The flags file: `%LOCALAPPDATA%\Roblox\ClientSettings\ClientAppSettings.json`, shared by every project on the machine. The only value today (see [The flags file](#the-flags-file)) |
| `legacy` | `"report"`, `"remove"` | A `ClientAppSettings.json` left in a Studio version folder. `report`: `check` and `apply` list it with a warning and leave it; it is not drift, since Studio ignores it while the flags file exists. `remove`: `apply` deletes it after keeping a copy, and `check` counts it as drift |
| `foreign` | `"keep"`, `"remove"` | Keys of the flags file rbx-flags did not write. `keep`: left as they are, and listed. `remove`: `apply` deletes them |
| `studio_running` | `"refuse"`, `"skip-betas"` | What `apply` does while a Studio runs and a beta has to change. `refuse`: nothing is written. `skip-betas`: the flags are written, the betas skipped and listed, exit 0. `apply --studio-running <value>` replaces it for one run |

Flags alone are always written while Studio runs: the running Studio reads them at its next start. `studio_running` is about the betas.

## `[flags.<name>]`

One table per flag:

| Key | Meaning |
| --- | --- |
| `value` | The value, of the type the name's prefix says |
| `reason` | Why the project needs it. Required, and not empty |

| Prefix | Value |
| --- | --- |
| `FFlag`, `DFFlag`, `SFFlag` | boolean |
| `FInt`, `DFInt`, `FLog`, `DFLog` | integer |
| `FString`, `DFString` | string |

- A name without one of these prefixes is refused. After the prefix, a name takes letters, digits and underscores only.
- A value of another type is refused, without conversion: `"true"` for an `FFlag`, `4.0` for an `FInt`.
- A `DF` flag is dynamic: Roblox may serve a new value during a session.
- An `SF` flag gets a warning: it is synchronized from the game server, and a local value is likely ignored.
- **Filter entries are refused.** Roblox serves some flags as `FFlagX_PlaceFilter` or `FIntX_DataCenterFilter`, whose value is a string (a value, then the place or data center ids it applies to). Whether Studio honours one set locally was not measured, so a name ending in `_PlaceFilter` or `_DataCenterFilter` is refused whatever its value. Declare the flag without the suffix to set it everywhere.

`apply` and `check` also look for each name in the installed Studio, and warn about a name they do not find ([Flag names](#flag-names)).

## `[betas.<id>]`

One table per beta feature (File > Beta Features), by its id:

| Key | Meaning |
| --- | --- |
| `enabled` | `true` or `false` |
| `reason` | Why the project needs it. Required, and not empty |

`rbx-flags show --betas` lists the ids Studio knows. A declared beta Studio does not list stops `apply` and `check`, with the list of ids it does know: a new beta appears once Studio has run since the update that brought it.

## On the machine

Everything rbx-flags writes belongs to your Windows user, not to the project.

| Path | What it is |
| --- | --- |
| `%LOCALAPPDATA%\Roblox\ClientSettings\ClientAppSettings.json` | The flags file, read by Studio at start |
| `HKCU\Software\Roblox\RobloxStudio`, value `BetaFeatureInformation` | The betas |
| `%LOCALAPPDATA%\rbx-flags\state.toml` | The ledger: what rbx-flags wrote, and the value before |
| `%LOCALAPPDATA%\rbx-flags\backups\` | A copy of everything before it is replaced |
| `%LOCALAPPDATA%\rbx-flags\names\` | The flag names found in each Studio build, cached |

### The flags file

A JSON object of flag names and values. Measured with Studio 0.749 and 0.750:

- Studio reads this file at start. It calls the older place, `ClientSettings\ClientAppSettings.json` inside a Studio version folder, a **legacy location**, and asks to move it.
- When both exist, **this file wins and the legacy one is ignored entirely**: no merge, and a key only in the legacy file is not applied.
- **A Studio update deletes the old version folder**, legacy file included. This file is in no version folder, so updates leave it alone: there is no need to apply before every launch.
- Values are written as native JSON types (`true`, `4`). Studio reads `"True"` and `"4"` the same, so a key already written either way counts as set.

rbx-flags keeps the keys it did not write and the file's key order, appends new keys at the end, and writes through a temp file renamed over the old one. It keeps the file's layout: a UTF-8 BOM, CRLF or LF line breaks, the indentation, and a final line break or none. A value it does not change keeps its exact text (an integer too large for 64 bits is not rounded, `1.0E2` stays `1.0E2`).

- A file that is not a JSON object is never written over: the run stops.
- A read-only file stops the run; its attribute is never changed.
- A key the file holds **more than once** is reported by `apply`, `check` and `show`; the last value is the one read, and a write keeps only that one.
- When the flags file is a symbolic link, a write replaces the link with a regular file; the file it pointed to is left as it was.

### The betas

`BetaFeatureInformation` is a `REG_BINARY` that Qt's `QSettings` writes as `@Variant(` + a `QDataStream` `QVariantMap` + `)`, in UTF-16LE. rbx-flags decodes it and **refuses to write unless encoding it again gives back the exact bytes Studio wrote**, so nothing it does not understand is lost. Changing a beta sets its `enabled` and stamps its `date` with the current UTC time, as Studio does; every other field and every other beta stays as it was.

- **Studio running**: with a beta to change, the run is refused, or the betas skipped with `studio_running = "skip-betas"`. That Studio writes the betas back when it exits is likely but was not measured. rbx-flags never stops a Studio. A Studio counts as running when `RobloxStudioBeta.exe`, its installer `RobloxStudioInstaller.exe`, or the exe recorded for the current build runs, for any user. A process list Windows cannot walk to its end stops the run rather than reading as "not running".
- **Read back**: after the write, rbx-flags reads the value again. When it differs (another writer at the same moment), the run stops, says so, records the betas as written in the ledger, and names the `.reg` copy that puts back the value before.
- **The online copy**: Studio also keeps a copy of the betas with your account online. rbx-flags writes the registry only; whether the online copy takes over at the next start was not measured.
- **Roblox turns betas on by itself** at times. A beta `check` reports as changed may be Roblox's doing.

### The ledger

The flags file and the betas belong to your Windows user, a project file to one project. The ledger, `%LOCALAPPDATA%\rbx-flags\state.toml`, records each key rbx-flags wrote and the value it had before, and each beta it changed and its state before. Plain TOML, never committed. With it:

- a key rbx-flags did not write is **kept and listed** (`foreign = "keep"`);
- a key it wrote for a project that **no longer declares it** is put back as it was, or deleted if it was absent, at the next `apply` of any project: switching projects is clean;
- a key or beta **changed by hand** since rbx-flags wrote it is never overwritten silently. Still declared, it refuses the run until the project file matches or `--force` is passed. No longer declared, it is left as it is and forgotten.

The last `apply` wins. A Studio already open with other flags sees the new ones when it restarts.

The ledger is saved just before the flags file and just before the beta value are written, with the write about to be made, and again just after. A run killed in between leaves that note behind; the next run of any command, `check` and `show` included, looks at the flags file or the beta value to tell whether the write landed, and saves the answer.

### Backups

Before replacing anything, rbx-flags keeps a copy in `%LOCALAPPDATA%\rbx-flags\backups\`, named with the UTC time:

- `ClientAppSettings-<time>.json`: the flags file as it was;
- `legacy-ClientAppSettings-<time>.json`: a legacy file it deleted;
- `BetaFeatureInformation-<time>.reg`: the beta value as it was. `reg import <file>` puts it back.

The tool never deletes a backup.

### Flag names

`apply` and `check` look for each flag's name in the installed Studio (from `HKCU\Software\ROBLOX Corporation\Environments\roblox-studio`): in `RobloxStudioBeta.exe`, where the engine's flags sit as their names without the prefix, then in the `DefineFastFlag`, `DefineFastInt` and `DefineFastString` calls of Studio's Lua. A name found in neither gets a **warning**, never an error: a misspelled or retired flag does nothing, but a flag Roblox stores under a version suffix can also show here. The answer is cached per Studio build in `%LOCALAPPDATA%\rbx-flags\names\`.
