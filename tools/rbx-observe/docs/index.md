# rbx-observe

Read the **public** storefront of a Roblox experience: passes, developer products, prices, badges, carousel screenshots, and the asset ids behind all of it.

```sh
rbx-observe charts --sort top-earning               # Roblox's rankings: where universe ids come from
rbx-observe storefront 1111111111111                # what an experience sells, at what prices
rbx-observe snapshot 1111111111111 --json > 2026-08-15.json
rbx-observe asset 4444444444444441 --size 1024x1024 # an asset id back to an image
```

[Quick start](quickstart.md){ .md-button .md-button--primary } [Commands](commands.md){ .md-button } [Endpoints](endpoints.md){ .md-button } [Troubleshooting](troubleshooting.md){ .md-button }

**No API key. No cookie. No account.** Everything it reads is what a logged-out visitor sees.

**Asset ids, not screenshots.** The icon, the banner and every carousel screenshot are resolved to permanent asset ids, which is what makes a storefront comparable across weeks. `rbx-observe asset` turns any of them back into an image.

**One document per experience.** `snapshot --json` carries every section in one timestamped file, to keep and compare later.

**Polite.** Requests are paced, and the pace widens on every rate limit. It asks about the experiences you name, one at a time.

## When to reach for it

Market research on a category you are shipping into. What do comparable experiences sell, at what prices, how many badges do they hand out and how often, does their page open on a video. All of it is public information; this reads it systematically instead of by hand.

## The boundary

**Game-level, aggregate, public data only. An experience's creator is the one identity shown, and nothing follows a person.**

- No player lists, no account tracking, no per-user history, nothing keyed to a person. Presence, inventories, profiles, a person's group memberships, a group's owner and roster, and the user-keyed game catalog are all public, and all deliberately absent. [Endpoints](endpoints.md#not-used-deliberately) lists each one with its reason.
- The creator of an experience is shown, whether a group or a user: its name and numeric id, and nothing else about the account. Nothing is followed from it.
- No credential of any kind: everything it reads is public, so nothing it reads is yours to protect.

That line separates market research from surveillance. It is a design constraint, not a policy waiting to be relaxed.

## Install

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

Both read `rbx-forge/rbx-observe`, the release mirror of the archives built in `rbx-forge/kaji`. See [Installation](../../../docs/installation.md) for global pins, upgrades and CI.

Archives for Linux x86_64, Windows x86_64 and macOS Apple Silicon, with a `SHA256SUMS`, are on the [releases page](https://github.com/rbx-forge/rbx-observe/releases). To build from source instead, with Rust 1.88 or newer:

```sh
cargo install --git https://github.com/rbx-forge/kaji rbx-observe --locked
```

## In 30 seconds

```sh
rbx-observe charts --sort top-earning --limit 3
```

```text
Top Earning
  top-earning · 94 games
    1.   376 346  Sea Trials                      universe 1111111111115 · RPG
    2.   105 347  Warrior Saga                    universe 1111111111116 · Strategy
    3.    98 120  Harbour Patrol                  universe 1111111111117 · Simulation
  91 more in this sort (--limit)

  player counts are Roblox's own, as shown on the discovery page
  drill in with  rbx-observe game <universe id>
```

The number on each row is the player count Roblox shows on its discovery page.

Take a universe id from the list, then:

```sh
rbx-observe storefront 1111111111115
```

Every game pass and developer product, with its price and icon asset id, then the low, median and high price of what is on sale.

## Read next

- [Quick start](quickstart.md): from a ranking to a snapshot file and its images, end to end.
- [Commands](commands.md): the nine commands, every flag, `--json`, exit codes.
- [Endpoints](endpoints.md): every Roblox endpoint read, its traps, and the rate-limiting model.
- [Troubleshooting](troubleshooting.md): each error message, its cause and its fix.

---

A community tool under [MPL-2.0](https://github.com/rbx-forge/kaji/blob/main/tools/rbx-observe/LICENSE), not affiliated with Roblox Corporation. Source and changelog on [GitHub](https://github.com/rbx-forge/kaji/tree/main/tools/rbx-observe).
