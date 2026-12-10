# Commands

```text
rbx-flags [OPTIONS] <COMMAND>
```

| Command | What it does |
| --- | --- |
| [`init`](#init) | Write `rbxflags.toml`, every policy key spelled out with its meaning |
| [`apply`](#apply) | Write the project's flags and betas on this machine |
| [`check`](#check) | Compare this machine with the project and write nothing |
| [`show`](#show) | Show the flags file and, with `--betas`, every beta, as they are |
| [`reset`](#reset) | Put back every flag and beta rbx-flags wrote, as they were before |
| `help [command]` | Print help |

Every command takes these flags, before or after the command:

| Flag | Meaning |
| --- | --- |
| `--config <path>` | The project file. Default: `rbxflags.toml` in the current folder |
| `--json` | One JSON document on stdout instead of the lines for reading. Notes and warnings stay on stderr. See [JSON output](#json-output) |
| `-h`, `--help` | Print help (`-h` for a summary) |
| `-V`, `--version` | Print the version |

No command asks a question: `apply` and `reset` print the plan and write it.

## `init`

```sh
rbx-flags init
rbx-flags init --config C:/dev/scratch/rbxflags.toml
```

Writes the project file at `--config` (default `rbxflags.toml` in the current folder) with the `[policy]` table, every key commented, and a commented example of a flag and of a beta. Refuses to replace a file that exists. See [Configuration](configuration.md).

## `apply`

```sh
rbx-flags apply --dry-run
rbx-flags apply
rbx-flags apply --studio-running skip-betas
```

Reads the machine, prints the plan, and writes it: the flags file, then the legacy files (with `legacy = "remove"`), then the betas. Needs the project file.

| Flag | Meaning |
| --- | --- |
| `--dry-run` | Print the plan and write nothing |
| `--force` | Overwrite a flag or a beta changed by hand since rbx-flags wrote it. Without it, such a change refuses the whole run |
| `--studio-running <policy>` | `refuse` or `skip-betas`: replaces the project's [`studio_running`](configuration.md#policy) for this run. A launcher that starts a second Studio passes `skip-betas` |

What the plan does with each key of the flags file:

- a declared flag is set to its value (`set`), or left when it already has it (`unchanged`);
- a key rbx-flags wrote for a project that no longer declares it is put back as it was (`restore`), or deleted if it was absent (`remove`);
- a key rbx-flags did not write is kept (`keep`) with `foreign = "keep"`, deleted (`remove`) with `foreign = "remove"`;
- a declared flag changed by hand since rbx-flags wrote it is a `conflict`, which refuses the run unless `--force`; one no longer declared is left as it is and forgotten (`release`).

**While Studio runs, the flags are written all the same**, and the plan says so: Studio reads them at start, so the running Studio sees them after a restart. **The betas are never written while Studio runs**: with `refuse` the whole run is refused and nothing is written; with `skip-betas` the betas are skipped and listed, and the run exits 0. Studio is checked again just before the betas are written, so a Studio started after the plan still stops the run before anything is written.

A run that stops part way, for instance on a failed beta write after the flags file was written, says what it wrote and lists the copies it kept, then exits 1:

```text
stopped: Studio's beta features: ...
Written before it stopped: the flags file.
  kept a copy: C:\Users\you\AppData\Local\rbx-flags\backups\ClientAppSettings-<time>.json
```

`apply` also warns, on stderr, about each declared flag it cannot find in the installed Studio ([Flag names](configuration.md#flag-names)), and about each `SF` flag.

## `check`

```sh
rbx-flags check
rbx-flags check --online
```

Compares the machine with the project and writes nothing. It prints the same rows as `apply --dry-run`, then `In step with rbxflags.toml.` or `Drift: this machine differs from rbxflags.toml.`

| Flag | Meaning |
| --- | --- |
| `--online` | Also fetch the values Roblox serves for Studio, and show each forced flag's served value |

Drift is a flag or a beta to set, a key or beta to put back, a change by hand, a beta skipped while Studio runs, or a legacy file `legacy = "remove"` would delete. A legacy file under `legacy = "report"` is a warning only.

Right after Studio is closed, its process can take a moment to end, so a `check` run at once may still see it running.

`--online` fetches `https://clientsettingscdn.roblox.com/v2/settings/application/PCStudioApp` (public, no credential). Each declared flag gets a line with the value forced and the value served (or `(not served)`), marked **redundant** when Roblox already serves the forced value, and **dynamic** for a `DF` flag (Roblox may serve a new value during a session). It does not claim a served value beats a local one. This is the only network call rbx-flags makes.

The one thing `check` may write is the ledger, after a run that was killed between a write and its record: any command settles that note when it reads the machine ([The ledger](configuration.md#the-ledger)).

## `show`

```sh
rbx-flags show
rbx-flags show --betas
```

The flags file as it is: every key, its value, whether rbx-flags wrote it, and, when there is a project file, whether the project declares it. Then the legacy files, the installed Studio and whether it runs, and the ledger's path. The flags file's path is resolved through Windows' known-folder API. The project file is optional.

| Flag | Meaning |
| --- | --- |
| `--betas` | Also list every beta Studio knows, on or off, and which rbx-flags set and the project declares |

```text
Flags file: C:\Users\you\AppData\Local\Roblox\ClientSettings\ClientAppSettings.json
  Read at start by Roblox Studio. The Roblox Player was not measured: no claim is made about it.
  FFlagRenderSurfaceAppearanceLocalAssets = true  (written by rbx-flags, declared)
Studio: version-0123456789abcdef (C:\Users\you\AppData\Local\Roblox\Versions\version-0123456789abcdef\RobloxStudioBeta.exe), not running
Ledger: C:\Users\you\AppData\Local\rbx-flags\state.toml
```

## `reset`

```sh
rbx-flags reset --dry-run
rbx-flags reset
```

Puts back every flag and beta rbx-flags wrote, as each was before rbx-flags first wrote it, from the ledger, and empties the ledger. Needs no project file.

| Flag | Meaning |
| --- | --- |
| `--dry-run` | Print the plan and write nothing |
| `--force` | Also put back a flag or a beta changed by hand since rbx-flags wrote it |
| `--studio-running <policy>` | `refuse` (the default here, since there may be no project file) or `skip-betas`, to write the flags alone while Studio runs |

Keys and betas changed by hand since are left as they are, and forgotten, unless `--force`. When rbx-flags created the flags file and nothing is left in it, the file is deleted, so a machine that had none has none again; a file that existed before, or that still holds keys rbx-flags did not write, stays. The state folder `%LOCALAPPDATA%\rbx-flags` stays too, with an empty ledger and the backups: delete it by hand to remove every trace.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Done, or nothing to write. `check`: in step |
| 1 | An error, a refusal (Studio running, a change by hand), or a run that stopped part way. `check`: it could not answer. An error wins over drift |
| 2 | A command line that cannot be parsed (an unknown flag) |
| 3 | `check`: the machine differs from the project |

A launcher composes the commands:

```sh
rbx-flags check
if [ $? -eq 3 ]; then rbx-flags apply --studio-running skip-betas; fi
```

`check` exits 3 on drift, which `apply` can act on; a reported legacy file is not drift. Exit 1 is an error (no project file, an unreadable flags file) that `apply` would stop on too, and exit 2 a mistyped command line. Since the flags file survives Studio updates, `apply` only matters when `rbxflags.toml` changes, and betas only while Studio is closed.

## JSON output

With `--json`, stdout carries one JSON document and nothing else; warnings stay on stderr. Every document has `schema_version` (1 today).

### `apply`, `reset` and `check`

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

| Field | Meaning |
| --- | --- |
| `dry_run` | `--dry-run` was given (`apply` and `reset`) |
| `file` | The flags file |
| `read_by` | The apps measured to read it: `["Roblox Studio"]` |
| `studio_running` | A Studio was running when the machine was read |
| `legacy_files` | Each legacy file found: `path`, and `action` (`report` or `remove`) |
| `duplicate_keys` | Keys the flags file holds more than once |
| `flags[]` | One row per key: `name`, `before` and `after` (the value, `null` when absent), `action`, `declared`, `owner`, `reason` (for a declared flag) |
| `betas[]` | One row per beta: `id`, `before` and `after` (`true`, `false`, or `null` when Studio does not list it), `action`, `declared`, `reason` |
| `skipped[]` | What was not written: `what`, and `why` (`studio_running` or `changed_by_hand`) |
| `refused` | `studio_running` or `changed_by_hand` when the run writes nothing, otherwise `null` |
| `restart_needed` | A running Studio has to restart to read what is written |
| `removes_file` | The flags file is deleted: rbx-flags created it, and nothing is left in it |
| `names` | The flag name check: `version` (the Studio build searched) and `unknown` (names not found). `null` when no Studio is installed, and always for `reset` |
| `done` | What was written: `wrote_flags`, `wrote_betas`, `removed_legacy`, `backups`. `null` on a dry run, a refusal, or when there was nothing to write |
| `error` | Why the run stopped after writing what `done` says, otherwise `null` |

- `action` is `unchanged`, `set`, `remove`, `restore`, `release` (forgotten by the ledger, left as it is), `conflict` (changed by hand, refuses the run), `keep` (a foreign key, kept) or `skipped` (a beta not written because Studio runs).
- `owner` says who wrote the value found: `rbx-flags`, or `foreign` (by hand, another tool, or changed since rbx-flags wrote it); `null` when the key is absent.
- A refused `apply` still writes its document, then exits 1. A run that stopped part way has both `done` and `error`, and exits 1: a launcher can tell the flags landed even though the betas did not.
- `check` writes `drift` (a boolean) instead of `dry_run`, `done` and `error`, and `served` with `--online`, otherwise `null`. Each `served` row has `name`, `forced`, `served` (a string, `null` when not served), `redundant`, and `scope` (`fast`, `dynamic` or `synchronized`).

### `show`

`file`, `file_exists`, `read_by`, `flags` (`name`, `value`, `owner`, `declared`: `null` without a project file), `duplicate_keys`, `legacy_files` (paths), `studio` (`version`, `exe`, or `null`), `studio_running`, `state_file` (the ledger), and `betas` (`id`, `enabled`, `owned`, `declared`) with `--betas`, otherwise `null`.

### `init`

```json
{ "schema_version": 1, "written": "rbxflags.toml" }
```

### Errors

A run that stops on an error before it has a plan writes:

```json
{ "schema_version": 1, "error": "..." }
```
