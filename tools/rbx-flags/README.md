# rbx-flags

Set Roblox Studio's local fast flags and beta features (File > Beta Features) from a file the project commits, `rbxflags.toml`, so everyone who works on the project, and every script that opens Studio for it, gets the same Studio.

```bash
rbx-flags init              # write rbxflags.toml, every policy key spelled out
rbx-flags apply --dry-run   # what apply would write
rbx-flags apply             # write it
rbx-flags check             # does this machine match? exit 0 yes, 3 no
rbx-flags show --betas      # the flags file and every beta, as they are
rbx-flags reset             # put back everything rbx-flags wrote
```

Documentation: [quick start](https://rbx-forge.github.io/kaji/rbx-flags/quickstart/), [configuration](https://rbx-forge.github.io/kaji/rbx-flags/configuration/), [commands](https://rbx-forge.github.io/kaji/rbx-flags/commands/), [troubleshooting](https://rbx-forge.github.io/kaji/rbx-flags/troubleshooting/).

**Roblox Studio only.** The flags file rbx-flags writes was measured with Studio. The Roblox Player was not measured, so rbx-flags makes no claim about it, whatever it reads.

## Requirements

- **Windows.** On macOS and Linux every command stops with "Windows only for now": where Studio keeps its flags and betas there was not measured.
- For betas: Studio has run once on the machine and written its list of betas. A beta it does not list yet is refused with the ids it does list.

## Install

With [mise](https://mise.jdx.dev), in the project's `mise.toml`. Every tool of the repository is released from `rbx-forge/kaji` under tags `<tool>-vX.Y.Z`, so the alias names the repository and `version_prefix` picks this tool's tags:

```toml
[tool_alias]
rbx-flags = "github:rbx-forge/kaji"

[tools]
rbx-flags = { version = "latest", version_prefix = "rbx-flags-v" }
```

Or from the command line, which writes the same two entries with the version pinned:

```bash
mise config set tool_alias.rbx-flags "github:rbx-forge/kaji"
mise use --pin "rbx-flags[version_prefix=rbx-flags-v]"
```

Or take a binary from the [releases page](https://github.com/rbx-forge/kaji/releases), which ships a Windows zip and a `SHA256SUMS`, or build from source:

```bash
cargo install --git https://github.com/rbx-forge/kaji rbx-flags-cli --locked
```

## The project file

```toml
# rbxflags.toml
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

`rbx-flags init` writes the `[policy]` table with a comment on each key. **Every policy key is required**: what the tool does is written in the project, never left to a default nobody sees. An unknown key is refused, so a typo is reported rather than ignored. `--config <path>` reads another file than `rbxflags.toml` in the current directory.

| Policy key | Values | What it decides |
|---|---|---|
| `file` | `"shared"` | The flags file, `%LOCALAPPDATA%\Roblox\ClientSettings\ClientAppSettings.json`. The only value today: see [Where the flags go](#where-the-flags-go) |
| `legacy` | `"report"`, `"remove"` | A `ClientAppSettings.json` left in a Studio version folder. `report`: `check` and `apply` list it with a warning and leave it; it is not drift, since Studio ignores it while the flags file exists (measured). `remove`: `apply` deletes it, after keeping a copy |
| `foreign` | `"keep"`, `"remove"` | Keys of the flags file rbx-flags did not write. `keep`: left as they are, and listed. `remove`: `apply` deletes them |
| `studio_running` | `"refuse"`, `"skip-betas"` | What `apply` does while a Studio runs and a beta has to change. Flags alone are always written while Studio runs (the running Studio reads them at its next start); this policy is about the betas. `refuse`: nothing is written. `skip-betas`: the flags are written, the betas skipped and listed, exit 0. `apply --studio-running <value>` replaces it for one run |

**Flags.** One table per flag, `[flags.<name>]`, with `value` and a non-empty `reason`. The name's prefix says the value's type, and a value of another type is refused, so `"true"` for an `FFlag` is an error:

| Prefix | Value |
|---|---|
| `FFlag`, `DFFlag`, `SFFlag` | boolean |
| `FInt`, `DFInt`, `FLog`, `DFLog` | integer |
| `FString`, `DFString` | string |

A name without one of these prefixes is refused. An `SF` flag gets a warning: it is synchronized from the game server, and a local value is likely ignored.

**Filter entries are refused in this version.** Roblox serves some flags as `FFlagX_PlaceFilter` or `FIntX_DataCenterFilter`, whose value is a string (a value, then the place or data center ids it applies to). Whether Studio honours one set locally was not measured, so rbx-flags refuses such a name whatever its value, and says so. Declare the flag without the suffix to set it everywhere.

**Betas.** One table per beta, `[betas.<id>]`, with `enabled` and a non-empty `reason`. `rbx-flags show --betas` lists the ids Studio knows.

## Commands

All take `--config <path>` and `--json`, before or after the command. Every flag, exit code and JSON field is on the [commands page](https://rbx-forge.github.io/kaji/rbx-flags/commands/), and every error message, with its cause and fix, on the [troubleshooting page](https://rbx-forge.github.io/kaji/rbx-flags/troubleshooting/).

### `init`

Writes `rbxflags.toml` in the current directory, or at `--config`. Refuses to replace a file that exists.

### `apply`

Reads the machine, prints the plan, and writes it: the flags file, then the legacy files (with `legacy = "remove"`), then the betas.

- `--dry-run` prints the same plan and writes nothing.
- `--force` overwrites a flag or a beta changed by hand since rbx-flags wrote it. Without it, such a change refuses the whole run (see [Several projects, one machine](#several-projects-one-machine)).
- `--studio-running refuse|skip-betas` replaces the project's policy for this run: a launcher that starts a second Studio passes `skip-betas`.

Exit `0` when it wrote or had nothing to write, `1` on an error or a refusal. A refused run writes nothing.

**While Studio runs, the flags are written all the same**, and `apply` says so: Studio reads them at start, so the running Studio sees them after a restart. **The betas are never written while Studio runs** (see `studio_running`).

A run that stops part way, for instance on a failed beta write after the flags file was written, says what it wrote and lists the copies it kept, in its text and in its JSON document (`done` and `error`), then exits `1`.

### `check`

Compares the machine with the project and writes nothing. It never prompts.

- Exit `0`: in step. Exit `3`: something differs (a flag or a beta to set, a key or beta to put back, a change by hand, a beta skipped while Studio runs, a legacy file `legacy = "remove"` would delete). A legacy file under `legacy = "report"` is a warning only. Exit `1`: it could not answer. An error wins over drift. Right after Studio is closed, its process can take a moment to end, so a `check` run at once may still see it running.
- `--online` also fetches the values Roblox serves for Studio, from `https://clientsettingscdn.roblox.com/v2/settings/application/PCStudioApp` (public, no credential), and shows each forced flag's served value: **redundant** when Roblox already serves the forced value, **dynamic** for a `DF` flag (Roblox may serve a new value during a session). It does not claim a served value beats a local one. This is the only network call rbx-flags makes.

`apply --dry-run` and `check` show the same rows.

### `show`

The flags file as it is: every key, its value, whether rbx-flags wrote it, and whether the project declares it (when there is a project file). Then the legacy files, the installed Studio and whether it runs, and the ledger's path. `--betas` adds every beta Studio lists, on or off. It also prints the path of the flags file it used, resolved through Windows' known-folder API.

### `reset`

Puts back every flag and beta rbx-flags wrote, as each was before rbx-flags first wrote it, from the ledger, and empties the ledger. Keys and betas changed by hand since are left as they are (and forgotten) unless `--force`. When rbx-flags created the flags file and nothing is left in it, the file is deleted, so a machine that had none has none again; a file that existed before, or that still holds keys rbx-flags did not write, stays. The state folder `%LOCALAPPDATA%\rbx-flags` stays too, with an empty ledger and the backups: delete it by hand to remove every trace. Needs no project file. `--dry-run` and `--studio-running` work as for `apply`.

## Where the flags go

To `%LOCALAPPDATA%\Roblox\ClientSettings\ClientAppSettings.json`, a JSON object of flag names and values. Measured with Studio 0.749 and 0.750:

- Studio reads this file at start. It calls the older place, `ClientSettings\ClientAppSettings.json` inside a Studio version folder, a **legacy location** and asks to move it.
- When both exist, **this file wins and the legacy one is ignored entirely**: no merge, a key only in the legacy file is not applied.
- **A Studio update deletes the old version folder**, legacy file included. This file is in no version folder, so updates leave it alone: there is no need to apply before every launch.
- Values are written as native JSON types (`true`, `4`). Studio reads `"True"` and `"4"` the same, so a key already written either way counts as set.

The file is shared by every project on the machine, and by anyone who edits it by hand. rbx-flags keeps the keys it did not write, keeps the file's key order, appends new keys at the end, and writes through a temp file renamed over the old one. A file that is not a JSON object is never written over: the run stops. A read-only file stops the run too; its attribute is never changed.

A known limit: when the flags file is a symbolic link, a write replaces the link with a regular file (the temp file is renamed over it); the file it pointed to is left as it was.

rbx-flags keeps the file's layout when it writes it: a UTF-8 BOM, CRLF or LF line breaks, the indentation (spaces or tabs), and a final line break or none. A value rbx-flags does not change keeps its exact text, so an integer too large for 64 bits is not rounded and `1.0E2` stays `1.0E2`; a value it writes is spelled the usual way (`true`, `4`). A key the file holds **more than once** is reported by `apply`, `check` and `show` (`duplicate_keys`); the last value is the one read, and a write keeps only that one.

## Where the betas go

To the registry, `HKCU\Software\Roblox\RobloxStudio`, value `BetaFeatureInformation`, a `REG_BINARY` that Qt's `QSettings` writes as `@Variant(` + a `QDataStream` (`Qt_4_0`) `QVariantMap` + `)`, in UTF-16LE. rbx-flags decodes it and **refuses to write unless encoding it again gives back the exact bytes Studio wrote**, so nothing it does not understand is lost. Changing a beta sets its `enabled` and stamps its `date` with the current UTC time, as Studio does; every other field and every other beta stays as it was.

- **Studio running**: with a beta to change, the run is refused (or the betas skipped, with `studio_running = "skip-betas"`). That Studio writes the betas back when it exits is likely but was not measured; the refusal costs little. rbx-flags never stops a Studio. A Studio counts as running when `RobloxStudioBeta.exe`, its installer `RobloxStudioInstaller.exe` (which updates Studio, then starts it), or the exe the installer records for the current build is running, for any user. A process list Windows cannot walk to its end stops the run rather than reading as "not running".
- **Read back**: after the write, rbx-flags reads the value again. When it differs (another writer at the same moment), the run says the value was written but reads back different, records the betas as written in the ledger, and names the `.reg` copy that puts back the value before.
- **The cloud copy**: Studio also keeps a copy of the betas with your account online. rbx-flags writes the registry only; whether the online copy takes over at the next start was not measured.
- **Roblox turns betas on by itself** at times. A beta `check` reports as changed may be Roblox's doing.

## Several projects, one machine

The flags file and the betas belong to your Windows user, a project file to one project. So rbx-flags keeps a **ledger**, `%LOCALAPPDATA%\rbx-flags\state.toml`: each key it wrote and the value it had before, each beta it changed and its state before. Plain TOML, never committed. With it:

- a key rbx-flags did not write is **kept and listed** (`foreign = "keep"`);
- a key it wrote for a project that **no longer declares it** is put back as it was before, or deleted if it was absent, at the next `apply` of any project: switching projects is clean;
- a key or beta **changed by hand** since rbx-flags wrote it is never overwritten silently. Still declared, it refuses the run until the project file matches or `--force` is passed. No longer declared, it is left as it is and forgotten.

The last `apply` wins. A Studio already open with other flags sees the new ones when it restarts.

The ledger is saved just before the flags file and just before the beta value, each time with the write about to be made, and again just after. A run killed in between leaves that note behind. The next run of any command, `check` and `show` included, looks at the flags file or the beta value to tell whether the write landed and saves the answer: either way, every key and beta keeps the right owner, and `reset` puts back whatever rbx-flags changed.

## Backups

Before replacing anything, rbx-flags keeps a copy in `%LOCALAPPDATA%\rbx-flags\backups\`, named with the UTC time:

- `ClientAppSettings-<time>.json`: the flags file as it was;
- `legacy-ClientAppSettings-<time>.json`: a legacy file it deleted;
- `BetaFeatureInformation-<time>.reg`: the beta value as it was. `reg import <file>` puts it back.

After writing the betas, it reads the value back and stops with the backup's path if the registry does not hold what it wrote. Backups are never deleted by the tool.

## Flag names

`apply` and `check` look for each flag's name in the installed Studio (from `HKCU\Software\ROBLOX Corporation\Environments\roblox-studio`): in `RobloxStudioBeta.exe`, where the engine's flags sit as their names without the prefix, then in the `DefineFastFlag("...")`, `DefineFastInt` and `DefineFastString` calls of Studio's Lua. A name found in neither gets a **warning**, never an error: a misspelled or retired flag does nothing, but a flag Roblox stores under a version suffix can also show here. The answer is cached per Studio build in `%LOCALAPPDATA%\rbx-flags\names\`.

## JSON

With `--json`, stdout carries one JSON document and nothing else; warnings stay on stderr. `apply`, `reset` and `check` write the plan:

```json
{
  "schema_version": 1,
  "dry_run": false,
  "file": "C:\\Users\\you\\AppData\\Local\\Roblox\\ClientSettings\\ClientAppSettings.json",
  "read_by": ["Roblox Studio"],
  "studio_running": false,
  "legacy_files": [],
  "duplicate_keys": [],
  "flags": [
    {
      "name": "FFlagRenderSurfaceAppearanceLocalAssets",
      "before": null,
      "after": true,
      "action": "set",
      "declared": true,
      "owner": null,
      "reason": "draw a local rbxasset:// image on a MaterialVariant in Studio, no upload"
    }
  ],
  "betas": [
    { "id": "CreateAssetAsync", "before": false, "after": true, "action": "set", "declared": true, "reason": "..." }
  ],
  "skipped": [],
  "refused": null,
  "restart_needed": false,
  "removes_file": false,
  "names": { "version": "version-0123456789abcdef", "unknown": [] },
  "done": { "wrote_flags": true, "wrote_betas": true, "removed_legacy": [], "backups": ["..."] },
  "error": null
}
```

- `action` is `unchanged`, `set`, `remove`, `restore`, `release` (forgotten by the ledger, left as it is), `conflict` (changed by hand, refuses the run), `keep` (a foreign key, kept) or `skipped` (a beta not written because Studio runs).
- `owner` says who wrote the value found: `rbx-flags`, or `foreign` (by hand, another tool, or changed since rbx-flags wrote it); `null` when the key is absent.
- `before` and `after` are the values as they are in the file, `null` when absent. For a beta, `true`, `false`, or `null` when Studio does not list it.
- `skipped[].why` is `studio_running` or `changed_by_hand`, and `refused` is one of them when the run wrote nothing. A refused `apply` still writes its document, then exits `1`.
- `done` is `null` on a dry run, a refusal, or when there was nothing to write. A run that stopped part way has both `done` (what it wrote, and the copies kept) and `error`, and exits `1`: a launcher can tell the flags landed even though the betas did not. `names` is `null` when no Studio is installed.
- `check` writes `drift` instead of `dry_run` and `done`, and `served` with `--online` (`name`, `forced`, `served`, `redundant`, `scope`).
- `show` writes `file`, `file_exists`, `read_by`, `flags` (`name`, `value`, `owner`, `declared`), `duplicate_keys`, `legacy_files`, `studio`, `studio_running`, `state_file`, and `betas` with `--betas`.

A run that stops on an error before it has a plan writes `{ "schema_version": 1, "error": "..." }`.

## For launchers

rbx-flags is not built into any launcher. A project's launch script composes it:

```bash
rbx-flags check
if [ $? -eq 3 ]; then rbx-flags apply --studio-running skip-betas; fi
```

`check` exits `3` only on drift, which `apply` can act on; a reported legacy file is not drift. Exit `1` is an error (no project file, an unreadable flags file): `apply` would stop on it too, so the script does not run it. Exit `2` is a command line that cannot be parsed.

Since the flags file survives Studio updates, `apply` only matters when `rbxflags.toml` changes, and betas only while Studio is closed.

## Not in this version

- The Roblox Player, until measured: which file it reads, and its allowlist of flags.
- macOS and Linux (Sober), and Bloxstrap or Fishstrap installs, which keep their own version folders.
- A per-user project file next to the project's; listing each flag's type and default from Studio's executable; writing the betas' online copy; waiting for Studio to close.

## License

[MPL-2.0](LICENSE). A community tool, not affiliated with Roblox Corporation.
