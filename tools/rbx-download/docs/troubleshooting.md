# Troubleshooting

Each message below is printed by `rbx-download` as written. An error that stops the whole run is printed on stderr after `Error:`; an error about one asset is printed on its line, `✗ asset <id>: <message>`, and the run goes on with the next id.

## Before anything is downloaded

These stop the run with exit code 1, and nothing is fetched.

### No asset ids given

```text
Error: No asset ids given. Pass ids positionally or via --file <path>.
```

**Cause:** no id on the command line, and no `--file`, or a file with only comments and blank lines.
**Fix:** pass ids, or ids in a file with `--file`.

### Invalid asset id in the ids file

```text
Error: reading ids from lobby-assets.txt

Caused by:
    invalid asset id on line 3: 'hat'
```

**Cause:** a word in the ids file that is not a number, outside a comment.
**Fix:** start the comment with `#`, or remove the word. Ids are separated by spaces, commas or newlines.

### The ids file cannot be read

```text
Error: reading lobby-assets.txt
```

followed by the system's reason. **Cause:** the path is wrong or the file is not readable. **Fix:** check the path given to `--file`.

### --asset-version with several ids

```text
Error: --asset-version targets a single asset; pass exactly one id.
```

**Cause:** `--asset-version` with more than one id, counting the ids file.
**Fix:** one id per run when pinning a version.

### No key for the Open Cloud backend

```text
Error: the cloud backend needs an Open Cloud key (--api-key or RBX_API_KEY).
```

**Cause:** `--asset-version` without an API key, or with an empty `RBX_API_KEY`.
**Fix:** pass `--api-key` or set `RBX_API_KEY` to a key with the `legacy-asset:manage` scope. Without `--asset-version`, the public backend needs no key.

### Unknown --type

```text
Error: unknown --type 'texture'. Use a numeric AssetTypeId or one of: image, audio, mesh, lua, place, model, animation, video, font
```

**Fix:** an alias from the list, or the AssetTypeId as a number. See [Types and extensions](commands.md#types-and-extensions).

### The output directory cannot be created

```text
Error: creating output dir downloads
```

followed by the system's reason. **Fix:** pass a writable directory with `-o`.

### Usage errors

An id that is not a number, `--public` with `--asset-version`, or `--auto-cookie` with `--no-auto-cookie` is refused by the argument parser with exit code 2 and a usage line. Remove one of the two flags, or fix the id.

## Per asset

### Not available on the public backend

```text
✗ asset 1234567890: asset not available (may be private or moderated)
```

**Cause:** the public endpoint answered with an error instead of the file, and named no reason. When it names one, that sentence is shown instead.
**Fix:** a private asset needs a cookie of an account that can see it (`--cookie`, `RBX_COOKIE`, or a signed-in Studio you agree to use), or an Open Cloud key with access to it. A moderated asset cannot be downloaded.

### The public endpoint refused

```text
✗ asset 1234567890: assetdelivery refused the download: 401 Unauthorized: ...
```

**Cause:** the public endpoint answered with an error status. The status and up to 300 characters of the body follow; when the body is Roblox's JSON error, its sentence is shown in place of `assetdelivery refused the download`, before the status.
**Fix:** read Roblox's sentence after the status. If you pass a cookie, check that it has not expired: put a fresh one in `RBX_COOKIE`, or sign in to Studio again.

### The economy lookup failed

```text
✗ asset 1234567890: the economy details lookup failed (tip: pass --type to skip it): 404 Not Found: ...
```

**Cause:** Roblox would not give the asset's name and type, which the file name needs.
**Fix:** pass `--type` with the asset's type: no lookup is made, and the file is named `<id>.<ext>`.

### The Open Cloud lookup failed

```text
✗ asset 1234567890: the asset-delivery lookup failed: 403 Forbidden: ...
```

**Cause:** Open Cloud refused to name a download location: the key lacks the `legacy-asset:manage` scope, is restricted to other IP addresses, or has no access to this asset. The status and Roblox's body say which.
**Fix:** check the key's scope and IP restriction in the Creator Hub. For a public asset and no version, `--public` uses the public backend instead.

```text
✗ asset 1234567890: no download location in asset-delivery response
```

**Cause:** Open Cloud answered without a `location`. **Fix:** run it again; if it persists, the asset may not be downloadable through Open Cloud: try `--public`.

### The download itself failed

```text
✗ asset 1234567890: the CDN download failed: 403 Forbidden
✗ asset 1234567890: the download it redirected to failed: 404 Not Found
```

**Cause:** the CDN, or whatever a redirect led to, refused the file. Only the status is shown: the body of such a refusal can echo the signed link.
**Fix:** run the same command again.

```text
✗ asset 1234567890: more than 10 redirects
✗ asset 1234567890: assetdelivery.roblox.com redirected to an unreadable location
```

**Cause:** a redirect chain that does not end, or a `Location` header that is not a URL. **Fix:** run it again later; this comes from the server side.

### A different file is already there

```text
✗ asset 1234567890: downloads/1234567890_Lobby Banner.png is already there with different bytes (--force overwrites it)
```

**Cause:** the file name carries no version, so the file on disk is another version of the asset, or a file you edited.
**Fix:** keep it and download elsewhere with `-o`, or replace it with `--force`. The run ends with `Error: 1 asset(s) refused: a different file is already there`.

### A rate limit too long to wait

```text
✗ asset 1234567890: assetdelivery refused the download: Roblox says this limit reopens in 300s, which is too long to wait here. Run the same command again after that.: 429 Too Many Requests
```

**Cause:** Roblox asked for more than two minutes before the next request. Shorter waits are sat out, up to three retries.
**Fix:** run the same command again after that time. The files already written are reported `(already there)`.

### A timeout or a broken connection

A request that times out or cannot connect is retried up to three times. A body that breaks off halfway fails that asset at once, and no truncated file is left under its name. **Fix:** run the same command again.

## On stderr, without failing

### The Studio session was not used

```text
a Roblox Studio session is signed in on this machine and was not used: sending it needs --auto-cookie, or set RBX_COOKIE to a value you chose. Nothing was sent.
```

**Cause:** a Studio is signed in, and the run either could not ask (no terminal) or you answered no. The run goes on without a cookie.
**Fix:** since April 2025 Roblox answers `401` without a cookie for most assets, public ones included, so pass `--auto-cookie` or set `RBX_COOKIE` unless the run succeeded without one. `--no-auto-cookie` skips the lookup and this line.

### The Studio session was used

```text
using the Roblox Studio cookie (--auto-cookie to stop asking; --no-auto-cookie or RBX_COOKIE= to refuse)
```

Informational: the run is sending the signed-in Studio's cookie, after your yes or with `--auto-cookie`.

### The cookie was rotated

```text
Roblox rotated the .ROBLOSECURITY cookie during this run. The rest of the run uses the new one, but the cookie you passed (--cookie / RBX_COOKIE) will expire: copy a fresh one from a signed-in session and replace it.
```

For a cookie read from Studio, the line ends instead with `if requests start failing, sign in to Roblox Studio again.` **Fix:** replace the stored cookie before the next run.

## The run's last line

| Message | Meaning |
| --- | --- |
| `Error: 2 download(s) failed` | Some ids failed; the others were written |
| `Error: 1 asset(s) refused: a different file is already there` | Some files were in the way; `--force` replaces them |
| `Error: 2 download(s) failed, 1 refused` | Both |

The files written stay written. Running the same command again reports them `(already there)` and retries the others.

## Known open question

AssetTypeId 95 (`AnimatedImage`) is saved as `.bin`. The bytes are complete; only the extension is unknown, because nobody has measured what format Roblox serves for it. Tracked in [issue #21](https://github.com/rbx-forge/kaji/issues/21).
