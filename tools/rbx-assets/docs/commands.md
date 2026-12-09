# Commands

Every command takes these flags:

- `--config <path>`: `rbxassets.toml` (default in the current folder). Its folder is the project root.
- `-e, --env <name>`: the env of `rbxplace.toml` whose owner uploads.
- `--places <path>`: `rbxplace.toml` (default in the current folder).
- `-a, --api-key <key>`: Open Cloud API key, or `RBX_API_KEY`. It needs `asset:read` and `asset:write`. Never printed.
- `--json`: one JSON document on stdout, with `schema_version`, instead of the lines for reading. A run that stops still prints one, with `error`.

## `init`

Writes `rbxassets.toml` with every default spelled out. `--force` replaces an existing file.

## `sync`

Builds the plan, prints it, asks, then uploads in batches and writes the id modules.

1. Entries uploaded before and not yet `Approved` are read again first. A `Rejected` one stops the run before anything is sent.
2. Each batch is sent, then its moderation awaited (see [`[batching]`](configuration.md#batching)). Each id is written to the lock as soon as Roblox gives it, so a stopped run loses nothing.
3. The run stops at the first rejection, timeout or failed upload. No further batch is sent.
4. Once every batch is settled, the modules of every input with `codegen` are written.

Flags:

- `--dry-run`: print the plan and send nothing.
- `--batch N`: batch size for this run, replacing every configured size.
- `--only <input or glob>`: only these inputs, or files matching these globs. Repeatable. The modules whose files all have an id are written; the others are left as they are and named. Not with `--target local`, which always copies every file.
- `--only-from <file>`: the same selection, read from a file: one path (or input name, or glob) per line, blank lines and lines starting with `#` ignored, `-` for stdin. Paths are relative to the current folder, as for `--only`. Repeatable, and it adds to `--only` (the union). It exists because a long selection overflows the Windows command line. An unreadable file stops the run; a path that matches nothing is the same warning `--only` gives; a list with no path at all is refused, since an empty selection would mean every file. Same restrictions as `--only`. With `-` the terminal is not available to ask, so pass `--yes` (or `--dry-run`).
- `--plan-out <file>`: save the plan as JSON.
- `--plan <file>`: send exactly a saved plan. Refused if a file's bytes changed since, if it was made for another lock section, or if the lock already holds one of its uploads (a plan replayed after its run).
- `-y, --yes`: upload without asking. A run with nobody to ask (no terminal, or `--json`) refuses without it: an uploaded asset cannot be deleted.
- `--target local`: copy the files into Studio's content folder and write local ids; nothing is uploaded (see [`[local]`](configuration.md#local)). Models are not copied: Studio loads them by asset id only, so a model keeps its cloud id and one never uploaded blocks the run (see [Models](configuration.md#models)).
- `--content-dir <dir>`: Studio's content folder, for `--target local`.

A creator with id 0 (`group:0` or `user:0`) is refused when the plan is built, `--dry-run` included, and the error names where it came from: nothing is an owner with id 0, it is how an unset value reads.

Each file is hashed again as it is sent; one edited since the plan stops the run. Two runs at once share the lock: each write holds `<lock>.guard` while it merges, and a content the other run uploaded meanwhile is skipped.

A failed upload after a network error or a 5xx is not sent again: Roblox may have created the asset anyway. The run says the upload is unconfirmed rather than risk a duplicate.

## `check`

The offline publish gate, for CI. Exits 2, listing what to do, when:

- a file has no id in this run's lock section;
- a file is blocked;
- a used entry is not `Approved`;
- a generated module differs from what the lock gives;
- a module, or a file under `[local] scan`, holds a local Studio id;
- a lock entry names a source no `[sources]` table describes.

`--live` reads the used entries that are not `Approved` again first (needs a key), and records what it read. An id that cannot be read is listed, and the others are still read.

An `Approved` asset may still be taken down later; `check` reads the lock. `moderation` and `whois --all` read Roblox.

## `moderation`

Reads every entry that is not `Approved` again, records the states, and prints the rest with their file. Exits 2 while any is left. Without a key it prints the lock as last written.

## `rename`

Gives every asset of the lock section the configured name and description. Each asset is read first, so one already named is not written again. Renaming does not send an asset back to moderation (measured on images). An asset that cannot be read is listed and not renamed; the others are, and the run then exits 2. `--dry-run` lists the changes; `--yes` skips the question.

## `import asphalt [path]`

Reads `asphalt.toml` (default in the current folder) and the `asphalt.lock.toml` beside it, and records their ids in this run's lock section, so nothing is uploaded twice. asphalt keys its lock by the bytes of the file, so each entry is found again by content; `bleed` comes from the asphalt input (asphalt's default is on). When one content has several ids, the first is kept and the others are recorded under `also`. Kinds this tool does not upload (animations, videos, `.svg`, `.bmp`, `.tga`) are left out and listed. asphalt uploads an `.rbxm` or `.rbxmx` as a `Model` or an `Animation` depending on what it holds, so such an entry is recorded as a model only when its file is found and holds no animation; one whose file is gone is left out, since its kind cannot be told. An asphalt input's `web` ids go to the [`existing`](configuration.md#existing-ids-uploaded-by-other-means) table of the input of the same name, keyed as asphalt's modules show them; with no such input, the table to add is printed. A `web` key that a file also gives is skipped and reported: asphalt lets the file win, and so does this tool. Two inputs whose `bleed` differ for one content are reported, and the first is recorded. Moderation states are unknown after an import: run `moderation`.

## `codegen`

Writes the id modules from the lock, without sending anything. Refused while a file has no id. `--check` compares instead and exits 2 when a module is stale. `--target local` maps files with no cloud id to their local copy.

## `forget <hash or path>...`

Drops entries from the lock and prints their ids. Nothing is sent: an asset cannot be deleted. For a content moderation rejected, once the file is replaced, so the next `sync` stops refusing. Also for a content the lock records under another kind than its input now says: the plan blocks it rather than reuse that id or upload over it.

## `whois <id>...`

Who and what an asset id is, from every place that knows:

- the lock: section, kind, recipe, hash, upload date, path at upload, last state;
- the source and licence its file was declared under;
- the files with that content in the working tree;
- Open Cloud: moderation state and name (with a key);
- the public thumbnail (`Blocked` is what a takedown shows) and the public details (creator, creation date).

Exits 2 when one is `Blocked` or `Rejected`. `--all` sweeps every id of the lock, reading thumbnails 100 at a time and the details of flagged ids only; `--details` reads them for all. The public endpoints are undocumented and best effort: an unavailable one is reported, not fatal.
