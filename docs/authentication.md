# Authentication

The tools talk to Roblox with two kinds of credential, and look for them the same way: the same flags, the same environment variables and, for the cookie, the same order, most of it in the library they share ([rbx-core](../tools/rbx-core/README.md)).

| Credential | What it is | Used for |
| --- | --- | --- |
| Open Cloud API key | A key you create in the [Creator Hub](https://create.roblox.com/dashboard/credentials), limited to the scopes and experiences you give it | Everything Open Cloud exposes, which is nearly everything |
| `.ROBLOSECURITY` cookie | The session of a signed-in Roblox account | Only the endpoints Open Cloud does not expose |

Prefer the key. A cookie is a full account session: not scoped, not limited to one experience, and revoked only by signing out everywhere. The tools use one only where Open Cloud has no equivalent, and each tool's page says where.

## The API key

| Source | Notes |
| --- | --- |
| `--api-key <key>`, `-a <key>` | On the command line |
| `RBX_API_KEY` | The same value, from the environment |

A command that needs a key and has none says so before it calls Roblox. The wording differs between tools; rbx-ops says `Roblox Open Cloud API key required. Pass --api-key or set RBX_API_KEY.`, and rbx-deploy says `--api-key or RBX_API_KEY env var is required for this operation`.

`--help` never prints the value of `RBX_API_KEY` (or of `RBX_COOKIE`), so a pasted help page does not leak it.

Which scopes a key needs depends on the command:

- rbx-deploy: [Scopes by command](../tools/rbx-deploy/docs/reference/scopes.md)
- rbx-ops: [API keys and scopes](../tools/rbx-ops/docs/reference/scopes.md)
- the other tools: each command's page names its scope

Declaring keys in a file, with their scopes and experiences, and minting them from there is what [rbx-apikey](../tools/rbx-apikey/docs/index.md) does; `rbx-apikey scopes list` prints every scope it knows, by target type.

### One variable, many keys

`RBX_API_KEY` is one name shared by every tool, and by anything else you have set up. When Roblox refuses a call for a missing scope, the usual cause is not a badly declared key but a key left over from another project in the environment. rbx-ops, and rbx-deploy on some of its calls, add that to the error:

```
The key in use does not carry that scope. `RBX_API_KEY` is a single variable shared by every tool, so the usual cause is a key left over from another project rather than a wrongly declared one. Check what is loaded with `rbx-apikey introspect <name>`, and reload the one you meant with `export RBX_API_KEY="$(rbx-apikey resolve <name>)"`.
```

[`rbx-apikey doctor`](../tools/rbx-apikey/docs/doctor.md) answers "why does this key not work" in one run: which credential is loaded, what Roblox holds for it, whether its scopes cover the tools this directory configures, and one authenticated read.

## The cookie

A tool that needs a cookie looks in this order, and stops at the first answer:

1. `--cookie <value>`, or `RBX_COOKIE`.
2. `--no-auto-cookie` stops here, with no cookie.
3. A Roblox Studio signed in on this machine, **only if you say yes**.

### Studio is asked for first

Finding a signed-in Studio is not the same as being allowed to send its session:

| The run | The Studio session |
| --- | --- |
| `--auto-cookie` | Sent, without asking |
| stdin, stdout and stderr are all terminals | Asked once per process, `[y/N]` on stderr; the answer holds for the rest of the run |
| Anything else: CI, a pipe, cron, `--json` into a file | Not sent, and one line on stderr says how to supply one |

The question:

```
Roblox Studio is signed in on this machine. Send that session cookie? It is a full-account credential, more powerful than any API key. [y/N]
```

When the session is used, one line on stderr says so:

```
using the Roblox Studio cookie (--auto-cookie to stop asking; --no-auto-cookie or RBX_COOKIE= to refuse)
```

`--auto-cookie` and `--no-auto-cookie` cannot be passed together. `--no-auto-cookie` never overrides a cookie you passed with `--cookie` or `RBX_COOKIE`.

!!! warning "The account follows Studio"
    The session read from Studio is whichever account Studio is signed into. Switching accounts there changes the account every later command acts as.

### A blank `RBX_COOKIE` means "no cookie"

`RBX_COOKIE=` (or `--cookie ""`, a value of only whitespace, or a bare `.ROBLOSECURITY=`) is the explicit "no cookie". It stops the chain at step 1, so Studio is not looked up either. Use it to keep a shell or a job away from your Studio session:

```sh
export RBX_COOKIE=
```

A command that needs a cookie then refuses, and says why "sign in to Studio" would not help:

```
the Roblox session cookie is empty. RBX_COOKIE= (or --cookie "") means "no cookie", and a signed-in Roblox Studio is not looked up either, but this command needs one. Set RBX_COOKIE to a real value, pass --cookie, or sign in to Roblox Studio and unset RBX_COOKIE so it can be detected.
```

A command for which the cookie is optional carries on without it.

### Expired and rotated sessions

rbx-deploy and rbx-apikey check the session before their first write with a cookie, with one call to `users.roblox.com`, so an expired one changes nothing:

```
the Roblox session has expired: Roblox refused the .ROBLOSECURITY cookie, so nothing was applied. Renew it (sign in to Roblox Studio again, or pass a fresh --cookie / set RBX_COOKIE) then re-run.
```

A network failure or a 5xx during that check is not reported as an expired session.

Roblox may also answer a request with a new cookie value. The rest of the run then sends the new one, and one warning on stderr says what to do: a cookie you passed with `--cookie` or `RBX_COOKIE` will expire, so copy a fresh one from a signed-in session; one read from Studio may expire, so sign in to Studio again if requests start failing.

The cookie lives in memory for the run and goes only into the `Cookie` header of the Roblox calls that need it. No tool writes it to a file or prints it.

## Which tools need a cookie

| Tool | Cookie | For |
| --- | --- | --- |
| rbx-deploy | some commands | Creating groups with `rbx init`, creating and renaming universes and places when no API key is set (or the key is refused), and the `rbx meta` fields Open Cloud does not expose: [The Studio cookie](../tools/rbx-deploy/docs/cookie.md) |
| rbx-apikey | every command that manages keys | Roblox's API key administration is not on Open Cloud: [Authentication](../tools/rbx-apikey/docs/reference/authentication.md) |
| rbx-ops | optional, one command | `group members` with a role lists that role's holders directly: [The Studio cookie](../tools/rbx-ops/docs/reference/configuration.md#the-studio-cookie) |
| rbx-questionnaire | every command | The Creator Hub's own questionnaire endpoints: [its page](../tools/rbx-questionnaire/docs/index.md) |
| rbx-download | optional | The public backend needs it for most assets since April 2025, and an Open Cloud key replaces it: [its page](../tools/rbx-download/docs/index.md) |
| rbx-assets, rbx-grant | never | API key only |
| rbx-observe | never | Reads only public endpoints, with no credential at all |

rbx-open, rbx-account and rbx-flags work on the Studio and Player installed on this machine, and their pages say what each one reads.

## In CI

A runner has no Studio, and one that had must not lend its session, so the Studio lookup never answers there: a non-interactive run declines. Give a job the credential it needs from your CI's secret store:

```yaml
- run: rbx place upload --env staging --file build.rbxl --yes
  env:
    RBX_API_KEY: ${{ secrets.RBX_API_KEY }}
```

Keep the commands that need a cookie out of CI where you can. Where you cannot, set `RBX_COOKIE` from a secret, and replace it when a rotation warning says it will expire.
