# Troubleshooting

Each message below is printed by `rbx-observe` as written, on stderr after `Error:`, with exit code 1 unless said otherwise. With `--json`, a run that fails writes no document. Every request is a read, so running a command again is always safe.

## The target

### Not a number or a game URL

```text
Error: "voxels" is neither a number nor a roblox.com game URL
```

**Cause:** the target of `game`, `storefront`, `badges`, `media`, `places` or `snapshot` is neither digits nor a URL.
**Fix:** a universe id, a place id with `--place`, or a game URL.

### A URL with no place id

```text
Error: Could not find a place id in "https://www.roblox.com/discover". A game URL looks like https://www.roblox.com/games/<placeId>/<name>.
```

**Cause:** the target contains a `/` or `roblox.com` but no `/games/<number>`.
**Fix:** copy the URL from the game's page, the one with `/games/` in it.

### An id of 0

```text
Error: 0 is not a valid id
```

No Roblox id is 0, so it is refused before any request, as a target, a group id or one of the asset ids.

### No experience with this universe id

```text
Error: No experience with universe id 2222222222222221. If that number came from a game URL it is a place id: pass --place.
```

**Cause:** Roblox knows no experience under this id. Most often it is a place id read as a universe id: a bare number is a universe id unless `--place` says otherwise.
**Fix:** pass `--place`, or the game URL itself. See [Three numbering spaces](endpoints.md#three-numbering-spaces).

### The place does not resolve to a universe

```text
Error: Failed to resolve place 2222222222222221 to a universe

Caused by:
    https://apis.roblox.com/universes/v1/places/2222222222222221/universe: 404 Not Found
```

**Cause:** the number given with `--place` (or found in the URL) is not a place Roblox knows.
**Fix:** check the id. If it is a universe id, drop `--place`.

## charts

### No sort called ...

```text
Error: No sort called "top-earnings". Run `rbx-observe charts` with no --sort to see the ones Roblox is currently serving.
```

**Cause:** `--sort` matches a ranking id exactly, and Roblox serves no ranking under that one today.
**Fix:** run `rbx-observe charts` and copy an id from the line under each ranking's title.

### No category called ...

```text
Error: No category called "obby". The categories are the suffixes of the `trending-in-…` sort ids, which `rbx-observe charts` lists.
```

**Cause:** `--category` matches the suffix of a `trending-in-<category>` id exactly (`obby-and-platformer`, not `obby`). Given with `--sort`, a ranking has to match both.
**Fix:** run `rbx-observe charts` and take the suffix of one of its `trending-in-…` ids.

## Requests

Requests are paced, one per second at first, and the pace widens by 1.5 times on every rate limit, up to six seconds, for the rest of the run. A request gets 20 seconds. A rate limit (429), a server error (5xx), a timeout or a failed connection is tried again, four attempts in all, waiting 1, 2 and then 4 seconds between them. See [Rate limiting](endpoints.md#rate-limiting).

### Rate limited

```text
Error: https://games.roblox.com/v1/games: rate limited by Roblox after 4 attempts. The quota is per IP and per host; wait a minute and run it again.
```

**Cause:** Roblox's quota per address and per host was still full after four attempts: another tool, or another run, on the same address.
**Fix:** wait a minute and run it again. `snapshot --places` and `places` cost two requests per place: drop `--places` on a large universe.

### A status Roblox answered

```text
Error: https://badges.roblox.com/v1/universes/1111111111111/badges: 404 Not Found
```

**Cause:** Roblox refused one of the requests the command needs, with this status. A 4xx is not retried; a 5xx was tried four times.
**Fix:** check the id given. A 5xx is Roblox's side: run it again later.

### The request failed

```text
Error: Request to https://games.roblox.com/v1/games failed

Caused by:
    ...
```

**Cause:** no answer after four attempts: a timeout, a refused connection, no network. The cause line says which.
**Fix:** check the connection and run it again.

### An answer that cannot be read

```text
Error: Failed to parse the response from https://games.roblox.com/v1/games
Error: Failed to read the response body from https://games.roblox.com/v1/games
```

**Cause:** Roblox answered with a shape the tool does not expect, or the body broke off. A shape change means Roblox changed the endpoint.
**Fix:** run it again. If it persists, open an issue with the command and the URL in the message.

## Usage errors (exit code 2)

Refused by the argument parser before any request, with a usage line:

- an unknown command, or a missing `<target>`, `<group-id>` or asset id;
- a group id or an asset id that is not a number;
- a `--size` outside `50x50`, `128x128`, `150x150`, `256x256`, `420x420`, `512x512`, `1024x1024`;
- a `--limit` that is not a whole number.

## Not errors

Some sections degrade instead of failing the command.

- **`game`: no maturity label, no place list, or no icon asset id.** Those three come from hosts that answer for fewer experiences than the main one, and a failure there leaves the section empty rather than losing the report.
- **`places`: no `published` tag.** The tag is inferred from the place asset carrying a product id. When the place asset cannot be read, the tag is left out (`null` in `--json`) rather than guessed.
- **`places`: `no live servers`.** A place nobody can join answers with an empty fleet, and a server list that could not be read is shown the same way.
- **`group`: no live player counts.** They come from one batched request; if it fails, the games are listed without them.
- **`asset`: a state instead of a URL.** `Error` for an id that does not exist or names something with no image, `Pending` or `Blocked` as Roblox reports them, and `Unanswered` for an id Roblox left out of its answer. Only a `Completed` render is printed as a URL.
- **No social links.** Roblox serves them only to a signed-in caller, and this tool has no credential.
