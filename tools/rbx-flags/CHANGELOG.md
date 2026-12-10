# Changelog

## [Unreleased]

## [0.2.0] - 2026-12-10

- **`check` exits 3 on drift**, no longer 2: clap already exits 2 on a command line it cannot parse, so a launcher testing for 2 ran `apply` after a typo too. Exit 0 is still in step, 1 an error, 2 a usage error. Launch scripts that test `$? -eq 2` need `3`.

## [0.1.0] - 2026-12-09

First release.

- **`rbxflags.toml`**, the project file: a `[policy]` table whose four keys are all required (`file`, `legacy`, `foreign`, `studio_running`), one `[flags.<name>]` table per flag with `value` and `reason`, one `[betas.<id>]` table per beta with `enabled` and `reason`. Values are typed by the flag's prefix; unknown keys, unknown prefixes, empty reasons, values of the wrong type and `_PlaceFilter` or `_DataCenterFilter` entries are refused. `init` writes it with a comment on each policy key.
- **Flags** are written to `%LOCALAPPDATA%\Roblox\ClientSettings\ClientAppSettings.json`, the file Studio reads at start and no update removes, as native JSON types. Keys rbx-flags did not write are kept and listed (`foreign = "keep"`) or deleted (`foreign = "remove"`); the file's key order and layout (BOM, line breaks, indentation) are kept, so is the exact text of every value rbx-flags does not change, and a key found twice is reported; writes go through a temp file renamed over the old one; a file that is not a JSON object or is read-only stops the run.
- **Betas** are written to `HKCU\Software\Roblox\RobloxStudio\BetaFeatureInformation` through a `QVariant` codec that refuses any value it would not write back byte for byte. An id Studio does not list is refused with the ids it lists. Flags are written while Studio runs, and the run says to restart it. With a beta to change while Studio runs, the run is refused, or the betas are skipped with `studio_running = "skip-betas"` (also `--studio-running`). A run that stops part way says what it wrote and the copies it kept, in its JSON document too.
- **A ledger**, `%LOCALAPPDATA%\rbx-flags\state.toml`, records what rbx-flags wrote and the value before, so a key a project no longer declares is put back, and a key or beta changed by hand since is never overwritten without `--force`. It records each flags file and beta write before making it, and the next read of any command settles one cut off, so every key and beta keeps the right owner.
- **Legacy files** left in a Studio version folder are listed with a warning, not as drift (`legacy = "report"`), or deleted after a copy (`legacy = "remove"`).
- **Backups** of the flags file, of deleted legacy files and of the beta value (as a `.reg` file) in `%LOCALAPPDATA%\rbx-flags\backups\` before each change.
- `apply [--dry-run] [--force]`, `check [--online]` (exit 0 in step, 2 drift, 1 error), `show [--betas]`, `reset [--dry-run] [--force]` (which also deletes the flags file when rbx-flags created it and nothing is left in it), `--json` on every command with `schema_version`.
- Flag names are looked for in the installed Studio's executable and Lua, cached per build; a miss is a warning.
- `check --online` shows the value Roblox serves for each forced flag, and says when forcing it is redundant.
- Roblox Studio only, Windows only.

[Unreleased]: https://github.com/rbx-forge/kaji/compare/rbx-flags-v0.2.0...HEAD
[0.2.0]: https://github.com/rbx-forge/kaji/compare/rbx-flags-v0.1.0...rbx-flags-v0.2.0
[0.1.0]: https://github.com/rbx-forge/kaji/releases/tag/rbx-flags-v0.1.0
