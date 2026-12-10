# rbx-flags

Set Roblox Studio's local fast flags and beta features (File > Beta Features) from a file the project commits, `rbxflags.toml`, so everyone who works on the project, and every script that opens Studio for it, gets the same Studio.

```sh
rbx-flags init              # write rbxflags.toml, every policy key spelled out
rbx-flags apply --dry-run   # what apply would write
rbx-flags apply             # write it
rbx-flags check             # does this machine match? exit 0 yes, 3 no
rbx-flags reset             # put back everything rbx-flags wrote
```

[Quick start](quickstart.md){ .md-button .md-button--primary } [Configuration](configuration.md){ .md-button } [Commands](commands.md){ .md-button } [Troubleshooting](troubleshooting.md){ .md-button }

!!! warning "Windows and Roblox Studio only"
    On macOS and Linux every command stops with "rbx-flags runs on Windows only for now": where Studio keeps its flags and betas there was not measured. The flags file rbx-flags writes was measured with Studio; the Roblox Player was not, so rbx-flags makes no claim about it.

**Every flag has a reason.** Each flag and beta in `rbxflags.toml` carries a non-empty `reason`, reviewed in a pull request like any other change.

**Keys it did not write are kept.** The flags file is shared by every project on the machine. A ledger records what rbx-flags wrote, so other keys are left alone and a project that stops declaring a flag gets it put back.

**A change by hand is never overwritten silently.** A flag or beta edited since rbx-flags wrote it stops the run until the project matches or `--force` is passed.

**A copy before every write.** The flags file, a deleted legacy file and the beta value are each backed up first, and `reset` undoes everything.

## When to reach for it

- A project depends on a fast flag (say, local `rbxasset://` images on a MaterialVariant) or a beta feature (an API that answers "not available yet" without it), and every machine that opens it in Studio needs the same setting.
- A launch script that opens Studio wants to know the machine is in step first: `rbx-flags check` exits 3 when it is not.
- Moving between projects with different flags: `apply` in each puts back what the previous one set.

## Install

=== "mise.toml"

    ```toml
    [tool_alias]
    rbx-flags = "github:rbx-forge/kaji"

    [tools]
    rbx-flags = { version = "latest", version_prefix = "rbx-flags-v" }
    ```

=== "mise commands"

    ```sh
    mise config set tool_alias.rbx-flags "github:rbx-forge/kaji"
    mise use --pin "rbx-flags[version_prefix=rbx-flags-v]"
    ```

Every tool of the repository is released from `rbx-forge/kaji` under tags `<tool>-vX.Y.Z`: the alias names the repository and `version_prefix` picks this tool's tags. The Windows zip, with a `SHA256SUMS`, is on the [releases page](https://github.com/rbx-forge/kaji/releases).

## Requirements

- Windows.
- For betas: Studio has run once on the machine and written its list of betas. A beta it does not list yet is refused, with the ids it does list.

---

A community tool under [MPL-2.0](https://github.com/rbx-forge/kaji/blob/main/tools/rbx-flags/LICENSE), not affiliated with Roblox Corporation. Source and changelog on [GitHub](https://github.com/rbx-forge/kaji/tree/main/tools/rbx-flags).
