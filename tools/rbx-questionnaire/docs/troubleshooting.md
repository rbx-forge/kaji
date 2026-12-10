# Troubleshooting

An error is printed on stderr as `Error: <message>`, its causes joined after it with `: `, and the command exits 1. The messages below are quoted as the tool prints them; `<...>` stands for what varies.

## The universe

### `pass --universe-id, or --env with an rbxplace.toml`

**Cause:** neither flag was given, so the command does not know which universe to ask about.

**Fix:** pass `--universe-id <ID>`, or `--env <NAME>` in a folder with an `rbxplace.toml` (see [rbxplace.toml](configuration.md#rbxplacetoml)).

### `reading rbxplace.toml to resolve --env <name>. Pass --universe-id instead if this project has no rbxplace.toml`

**Cause:** `--env` was given and the file could not be read: there is none in the current folder, or `--places-file` names another path.

**Fix:** run from the project root, point `--places-file` at the file, or pass `--universe-id`.

### `rbxplace.toml has no environment named '<name>'. It defines: <names>`

**Cause:** the file has no top-level table of that name. The names listed are the tables that carry a `universe_id`.

**Fix:** use one of the names listed, or add the environment to the file.

### `` environment '<name>' in rbxplace.toml has no `universe_id` ``

**Cause:** the table exists, without a `universe_id` key holding a number.

**Fix:** add `universe_id = <id>` under `[<name>]`, or pass `--universe-id`.

## The cookie

### `no cookie: pass --cookie or set RBX_COOKIE, or sign in to Roblox Studio and answer yes when asked (--auto-cookie answers in advance)`

**Cause:** no `--cookie`, no `RBX_COOKIE`, and no signed-in Studio session that could be used: none was found, `--no-auto-cookie` was passed, or the question was answered no.

When a Studio session was found and not used, this line comes first:

```text
a Roblox Studio session is signed in on this machine and was not used: sending it needs --auto-cookie, or set RBX_COOKIE to a value you chose. Nothing was sent.
```

That is the case of a run with nobody to answer the question: no terminal, or stdout redirected to a file or a pipe.

**Fix:** on your machine, answer `y` when asked, or pass `--auto-cookie`. In CI, set `RBX_COOKIE` from the secret store.

### `the Roblox session cookie is empty. RBX_COOKIE= (or --cookie "") means "no cookie", ...`

**Cause:** `RBX_COOKIE` or `--cookie` is set and empty, blank, or a bare `.ROBLOSECURITY=`. That value means "no cookie", and it also keeps a signed-in Studio out of the run.

**Fix:** give `RBX_COOKIE` a real value, or unset it so a signed-in Studio can be found.

### `Roblox refused this request (403). The cookie is usually the reason: expired, or belonging to an account without edit access to this universe. Body: <body>`

**Cause:** almost always one of the two the message names. The cookie has expired, or the account it signs in as cannot edit this universe. A wrong `--universe-id` or `--env` gives the same answer.

**Fix:** check the universe id first. Then copy a fresh cookie, or sign in to Studio with an account that has edit access to the universe.

### `warning: Roblox rotated the .ROBLOSECURITY cookie during this run. ...`

**Cause:** Roblox answered with a new cookie value. Not an error: the rest of the run uses the new value.

**Fix:** a cookie you passed with `--cookie` or `RBX_COOKIE` will expire: copy a fresh one from a signed-in session and replace it. A cookie read from Studio may expire too: if requests start failing, sign in to Studio again.

## Roblox's answers

These endpoints are undocumented, and Roblox can change them without notice. The errors below are what a change, or an outage, looks like.

### `Roblox returned HTTP <status> for <url>: <body>`

**Cause:** Roblox refused the request with a status other than 403. The body, cut at 400 bytes, is Roblox's reason.

**Fix:** read the body. A 5xx is Roblox's side: try again later.

### `the response to <url> was not the JSON this tool expects (HTTP <status>). ...`

**Cause:** Roblox answered in a shape this version does not read.

**Fix:** update rbx-questionnaire. If the latest version fails too, the endpoint has changed: report it with the message.

### `Roblox answered HTTP <status> for <url>, a redirect to <host>, which this tool does not follow. ...`

**Cause:** Roblox answered with a redirect. These endpoints answer where they are asked, so a redirect is refused rather than followed: following one would send the CSRF token elsewhere, and could turn a submission into a request whose answer reads as filed.

**Fix:** none from your side. Try again later, and report it if it persists.

### `calling <url>: <cause>`

**Cause:** the request did not reach Roblox: no network, a proxy, a timeout (60 seconds per request).

**Fix:** read the cause. The proxy is read from `HTTPS_PROXY` and the other proxy environment variables.

## The answers file

### `` rbxquestionnaire.toml does not exist. Run `rbx-questionnaire pull` to write one ... ``

**Cause:** `show`, `check` and `submit` read the answers file, and there is none at that path.

**Fix:** run [`pull`](commands.md#pull), or point `-c, --config` at the file.

### `parsing rbxquestionnaire.toml: <cause>`

**Cause:** the file is not valid TOML, or an entry lacks a required key: `` missing field `answer` `` (or `id`) names it.

**Fix:** correct the line the cause points at. Every `[[question]]` needs an `id` and an `answer`, blank or not.

### `parsing the existing config: <cause>`

**Cause:** `pull` could not read the existing file to add to it: it is not valid TOML. When `question` in it is something other than `[[question]]` tables, the message is ``` `question` in this file is not an array of tables ``` instead.

**Fix:** correct the file. `pull` never rewrites it to make it fit.

### `no question could be read from questionnaire <id>, so nothing was checked. ...`

**Cause:** `check` read a questionnaire with no question in it: Roblox returned none, or returned them in a shape this version does not read. It fails rather than pass a declaration it could not check.

**Fix:** update rbx-questionnaire, and try again later. Report it if it persists.

## `check` and `submit` findings

These are printed on stderr before the error, one per problem (see [Problems](commands.md#problems)).

### `unanswered: <topic>`

**Cause:** Roblox asks this question and the file does not answer it: no entry, or a blank `answer`. After Roblox adds a question, every check fails this way until it is answered.

**Fix:** run `pull` if the question is not in the file yet, then fill in its `answer`. A "yes" can reveal follow-ups, reported on the next run.

### `'<answer>' is not an option for: <topic>`

**Cause:** the answer matches no option's text, id or start. A follow-up whose options are not yes/no (`Mild`, `Moderate`) is the usual case.

**Fix:** use one of the options listed under it.

### `'<answer>' fits more than one option for: <topic>`

**Cause:** the answer is the start of several options, and choosing between them would be choosing what your game declares.

**Fix:** write enough of the option to tell them apart.

### `no longer asked: <topic> (<id>)`

**Cause:** the file answers a question the questionnaire no longer has. It blocks nothing.

**Fix:** none needed. Delete the entry once you have read why it went; `pull` never removes it.

### `refusing to submit an incomplete declaration`

**Cause:** `submit` found a problem that stops a submission, printed above it, or the file answers no question at all.

**Fix:** fix each problem listed; `check` passes once they are gone.

### `Roblox rejected these answers as invalid`

**Cause:** Roblox's own validation refused the answers. Its failures are printed above the error, as Roblox wrote them.

**Fix:** read the failures, correct the answers, and run `submit --dry-run` again.

### `` Roblox marks these answers as not submittable (`disableSubmitButton` in its preview), so nothing was filed. ... ``

**Cause:** Roblox's preview flags the answers as ones the Creator Hub would not offer to submit. What sets the flag is not documented. `--yes` does not override it, and a `--dry-run` fails on it too.

**Fix:** open the questionnaire page of the experience in the Creator Hub to see why.

### `` the questionnaire changed while this ran (planned against <id>, Roblox now asks <id>); run `pull` and review before submitting ``

**Cause:** Roblox replaced the questionnaire between the start of `submit` and the filing. Nothing was filed: the answers were planned against questions no longer asked.

**Fix:** run `pull`, answer what it adds, review, and `submit` again.

### `reading the confirmation: <cause>`

**Cause:** `submit` without `--yes` asks before filing, and could not read an answer: there is no terminal, as in CI.

**Fix:** pass `--yes` where nobody can answer, after a `--dry-run` you have read.
