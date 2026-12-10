# Command and flags

`rbx-download` is one command with no subcommand:

```sh
rbx-download [OPTIONS] [IDS]...
```

Each id is downloaded in turn and reported on its own line. One that fails or is refused does not stop the others.

## Arguments and flags

| Argument or flag | Meaning |
| --- | --- |
| `[IDS]...` | Asset ids to download. Numbers only: anything else is a usage error |
| `-f, --file <FILE>` | Read more ids from a file, added to the ones on the command line (format below) |
| `-o, --output <OUTPUT>` | Directory to write into, created if missing. Default `downloads` |
| `--public` | Use the public backend even when an API key is set. Not with `--asset-version` |
| `--type <TYPE_SPEC>` | Give the asset type yourself and skip the economy lookup: a numeric AssetTypeId or an alias (see [Types and extensions](#types-and-extensions)) |
| `--asset-version <N>` | Download version `N`. Open Cloud only: needs an API key and exactly one id |
| `--raw` | Keep an Animation wrapper as it is, instead of following it to its KeyframeSequence |
| `--force` | Overwrite a file that is already there with different bytes |
| `-a, --api-key <API_KEY>` | Open Cloud API key, or `RBX_API_KEY`. Selects the Open Cloud backend |
| `--cookie <COOKIE>` | `.ROBLOSECURITY` cookie for the public backend, or `RBX_COOKIE` |
| `--no-auto-cookie` | Never look for a signed-in Studio |
| `--auto-cookie` | Use a signed-in Studio's session without asking. Not with `--no-auto-cookie` |
| `-h, --help` | Print help |
| `-V, --version` | Print the tool's version. The asset's version is `--asset-version` |

`--help` never prints the value of `RBX_API_KEY` or `RBX_COOKIE`.

## The ids file

`--file` reads ids separated by spaces, commas or newlines. `#` starts a comment that runs to the end of the line, on a line of its own or after an id. Blank lines are fine:

```text
# hats for the lobby
1234567890, 1234567891
1234567892  # the one with the feather
```

A word that is not a number stops the run before anything is downloaded, with its line number: `invalid asset id on line 3: 'hat'`.

The ids from the file are added after the ones on the command line. With neither, the run stops: `No asset ids given.`

## Backends

| Situation | Backend |
| --- | --- |
| No API key | Public `assetdelivery.roblox.com`, with a cookie if one is resolved |
| `--api-key` or `RBX_API_KEY` set | Open Cloud `asset-delivery-api` |
| `--asset-version <N>` | Open Cloud, which then needs a key |
| `--public` | Public, always |

An empty or blank key (`RBX_API_KEY=`) counts as no key.

The **public** backend needs a cookie for most assets, public ones included: since April 2025 Roblox answers `401` to an anonymous request apart from a few ids it exempted ([announcement](https://devforum.roblox.com/t/creator-action-required-new-asset-delivery-api-endpoints-for-community-tools/3574403)). With a cookie it reaches public assets and the ones your account can see. The **Open Cloud** backend uses the key's permissions: the key needs the `legacy-asset:manage` scope. It is the only one that serves `--asset-version`. The first line of a run names the backend: `Downloading 3 asset(s) via Public...` or `via Cloud...`.

Both backends read the asset's name and type from `economy.roblox.com` first, unless `--type` is given.

## The cookie

A `.ROBLOSECURITY` cookie is a full-account credential: more powerful than any API key, and not revocable per tool. It is only used on the public backend, and only in this order:

1. `--cookie` or `RBX_COOKIE`, a value you chose. An empty value (`RBX_COOKIE=`) means no cookie and stops here: Studio is not looked up.
2. A signed-in Roblox Studio on this machine, **if you say yes**. An interactive run asks once:

    ```text
    Roblox Studio is signed in on this machine. Send that session cookie? It is a full-account credential, more powerful than any API key. [y/N]
    ```

    Anything but `y` or `yes` is a no. A run with nowhere to ask (CI, a pipe, a scheduled job) does not use it and says so on stderr, then goes on without a cookie. `--auto-cookie` is the standing yes, `--no-auto-cookie` the standing no.

When the Studio session is used, a line on stderr says so. The cookie is sent to two hosts, `assetdelivery` for the bytes and `economy` for the asset's name and type, and never written to disk.

Roblox may answer with a new cookie value. The rest of the run sends the new one, kept in memory only, and one warning on stderr says that the stored cookie will expire: replace `RBX_COOKIE` (or what you pass to `--cookie`), or sign in to Studio again if it came from there.

## Types and extensions

The extension comes from the asset's AssetTypeId, read from Roblox's asset details. A type nobody has measured is saved as `.bin` rather than under a plausible guess.

| Extension | AssetTypeId |
| --- | --- |
| `png` | 1, 2, 11, 12, 13, 18, 21, 34 |
| `ogg` | 3 |
| `mesh` | 4 |
| `lua` | 5 |
| `rbxl` | 9 |
| `mp4` | 62 |
| `ttf` | 73 |
| `m3u8` | 86 (`GamePreviewVideo`: the asset is an HLS playlist that names its video segments elsewhere, not a video file) |
| `rbxm` | 8, 10, 17, 19, 24, 27 to 32, 38, 40 to 58, 61, 64 to 72, 76 to 79, 88 to 90 |
| `bin` | Any other |

`AnimatedImage` (95) is one of the types saved as `.bin`: what its bytes are has not been measured yet, and it is tracked in [issue #21](https://github.com/rbx-forge/kaji/issues/21).

`--type` skips the lookup. It takes a numeric AssetTypeId, mapped by the table above, or an alias, in any case:

| Alias (and its synonyms) | Extension |
| --- | --- |
| `image` (`png`, `decal`) | `png` |
| `audio` (`ogg`, `sound`) | `ogg` |
| `mesh` | `mesh` |
| `lua` (`luau`, `script`) | `lua` |
| `place` (`rbxl`) | `rbxl` |
| `model` (`rbxm`) | `rbxm` |
| `animation` (`anim`) | `rbxm`, and the asset is treated as an animation (below) |
| `video` (`mp4`) | `mp4` |
| `font` (`ttf`) | `ttf` |

With `--type`, no name is read either, so the file is `<id>.<ext>`. The same type applies to every id of the run.

## Animations

An animation asset is often a wrapper: a small model whose `AnimationId` points to the KeyframeSequence that holds the animation. When the asset's type is an animation type (AssetTypeId 24, 48 to 56, 61 or 78, or `--type animation`) and its bytes are such a wrapper, the referenced asset is downloaded instead and saved as `.rbxm` under the original id:

```text
    ↪ animation wrapper → KeyframeSequence 1234567899
  ✓ 1234567890_Wave.rbxm
```

The KeyframeSequence is always its latest version, even with `--asset-version`. `--raw` keeps the wrapper as it is.

## File names

Files are saved as `<id>_<name>.<ext>`, or `<id>.<ext>` when the name is unavailable or nothing of it survives. The name keeps letters, digits, spaces, dashes and underscores, and drops every other character.

The file name does not carry the asset version, so two versions of one asset share a name. When the file is already there:

- with the same bytes, it is left alone and reported `(already there)`, with or without `--force`;
- with different bytes, that asset is refused with the file's path, the other ids still download, and the run exits non-zero. `--force` overwrites it instead.

A file is written beside its name as `.<name>.<pid>.part` and moved into place once complete, so a download that fails or is interrupted never leaves a truncated file under the asset's name, and `--force` never destroys the file it replaces until the new one is whole. Each run removes the part files older than a minute that a killed run left in the output directory, and only names of that shape for an asset id: another tool's partial download is never touched.

## Network

A connection gets 30 seconds to open, and the server 60 seconds of silence before the request is given up. There is no cap on the transfer as a whole: a large place on a slow link takes as long as it takes while its bytes keep arriving.

A request that meets a rate limit (429), a server error (5xx), a timeout or a failed connection is sent again, up to three more times, waiting 1, 2 and then 4 seconds, or as long as a rate limit says. A rate limit that asks for more than two minutes is reported rather than waited out. Every request is a download that changes nothing, so sending it twice is safe. A body that breaks off halfway is not retried: that asset fails and the others go on.

The API key and the cookie go only to the host they were given for. Asset delivery redirects to a CDN, and every hop that leaves that host is followed without them, including a later hop back to it. An error never prints the URL it was requesting, since a CDN location is a signed download link, nor the body of a refusal from a CDN or from wherever a redirect led. Other refusals show their status and the first 300 characters of their body.

## Output

stdout carries one line per id, then a count:

| Line | Meaning |
| --- | --- |
| `✓ <file>` | Written |
| `= <file> (already there)` | The same bytes were already there, left alone |
| `✗ asset <id>: <path> is already there with different bytes (--force overwrites it)` | Refused |
| `✗ asset <id>: <reason>` | Failed, with the reason on one line ([Troubleshooting](troubleshooting.md)) |

```text
Done: 3 ok, 1 already there, 1 refused, 1 failed
```

`already there` and `refused` appear in the count only when there are some. There is no `--json`.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Every id was written or already there |
| 1 | An id failed or was refused, or the run stopped before downloading (no ids, a bad ids file, `--asset-version` without a key, an unknown `--type`) |
| 2 | A usage error, refused before anything runs: an id that is not a number, a missing flag value, `--public` with `--asset-version`, `--auto-cookie` with `--no-auto-cookie` |

An error that stops the run is printed on stderr as `Error: <message>`.
