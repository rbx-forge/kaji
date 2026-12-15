# The lock

`rbxassets.lock.toml` is plain TOML, one line per uploaded content, readable and diffable without this tool. Commit it: every asset carries the same neutral name, so this file is the only map from an asset id back to a file.

```toml
version = 1

[creators.owner]
"aaaabbbbccccddddeeeeffff0000111122223333444455556666777788889999" = { id = 1234567890, kind = "image", bleed = false, moderation = "Approved", since = "2026-01-02", uploaded = "2026-01-02", path = "art/blue.png", source = "my-pack" }
```

## Sections

`[creators.<label>]` holds the uploads made for one creator. The label is `owner`, or the name of an env with its own owner (see [`[creator]`](configuration.md#creator)). The label, not the creator id, keys the section, so a repository that keeps ids out of git can still commit its lock.

## Keys

Each key is the BLAKE3 hash, in hex, of the source file's raw bytes. The same bytes under two names are one entry; a renamed file keeps its entry.

## Fields

| Field | Meaning |
|---|---|
| `id` | The asset id |
| `kind` | `image`, `audio`, `model` or `mesh` |
| `bleed` | Images: whether alpha bleed was applied before the upload. A different `bleed` in the config uploads again |
| `moderation` | The last state read: `Approved`, `Reviewing`, `Rejected`. Absent after an import, until one is read |
| `since` | The date `moderation` was first seen with its current value |
| `uploaded` | The date of the upload |
| `path` | The file's path at upload, relative to the project root |
| `source` | The `[sources]` id the file was declared under |
| `also` | Other ids known for the same content (an import that met several, or a replaced upload), kept so no id is lost |

Entries the working tree no longer uses are kept: the asset still exists on Roblox, and `whois` can still name it. `forget` removes one on purpose.

## Versions

`version` is the format's version. A newer tool migrates an older lock when it writes it; an older tool refuses a newer lock rather than drop what it does not know.
