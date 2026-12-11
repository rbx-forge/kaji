# Quick start

The task: you are shipping a survival game. Find the survival experiences Roblox is pushing right now, record one competitor's whole storefront in a file you can compare next month, and look at its carousel images.

No key, no cookie, no sign-in: every step reads what a logged-out visitor sees.

## 1. Install

=== "Rokit"

    ```sh
    rokit add rbx-forge/rbx-observe
    ```

=== "mise"

    ```sh
    mise use --pin github:rbx-forge/rbx-observe
    ```

=== "mise.toml"

    ```toml
    [tools]
    "github:rbx-forge/rbx-observe" = "0.3.4"
    ```

## 2. Find the experiences

Every other command needs a universe id; `charts` hands them out. The fourteen `trending-in-<category>` rankings are Roblox's real genre taxonomy, and `--category` picks one by its suffix:

```sh
rbx-observe charts --category survival --limit 5
```

Each row is a game: the player count Roblox shows on its discovery page, its name, then `universe <id>` and its genre. Run `rbx-observe charts` with no flag to see every ranking and the category names Roblox is serving today.

## 3. Read one experience

Take a universe id from the list:

```sh
rbx-observe game 1111111111115
```

The creator, the description, players, visits, favorites, votes, the maturity label, every place in the universe, and the icon and banner asset ids. If all you have is a game URL, pass it instead: a URL carries a place id, and the tool converts it.

```sh
rbx-observe game https://www.roblox.com/games/2222222222222221/Sea-Trials
```

A bare number is read as a universe id. A place id copied by hand needs `--place`: the two are separate numbering spaces, and see [Three numbering spaces](endpoints.md#three-numbering-spaces) for why the difference matters.

## 4. Record the storefront

```sh
mkdir -p snapshots
rbx-observe snapshot 1111111111115 --json > snapshots/sea-trials-2026-08-15.json
```

One document with the game, every game pass and developer product with its price, every badge with its award counts, the carousel, and `captured_at_unix`. Next month, the same command into a new file, and a `diff` (or `jq`) shows what changed:

```sh
jq '.storefront.summary' snapshots/sea-trials-2026-08-15.json
```

Without `--json`, `snapshot` prints every section for reading, and `--summary` only its closing "At a glance" block.

## 5. See the images

`media` lists the carousel screenshots as permanent asset ids:

```sh
rbx-observe media 1111111111115
```

and `asset` turns ids into the URLs that render them, in one batched call:

```sh
rbx-observe asset 4444444444444441 4444444444444442 --size 1024x1024
```

Every listing ends with a ready-made `rbx-observe asset ...` line for its icons. Only a completed render is reported as a URL: an id Roblox cannot render prints its state instead.

## Next

- A studio's whole catalog: `rbx-observe group <group-id>`, the id from `roblox.com/communities/<groupId>/...`.
- Every flag and the shape of each `--json` document: [Commands](commands.md).
- A command that fails: [Troubleshooting](troubleshooting.md).
