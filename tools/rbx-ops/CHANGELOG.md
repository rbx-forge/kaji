# Changelog

## [Unreleased]

## [0.5.1] - 2026-12-10

- `ads launch` sends its deduplication key as the `idempotencyKey` body field, a UUID, which is where Roblox reads it. It used to send an `x-idempotency-key` header that Roblox no longer documents, so a retried or repeated `launch` could create and pay for a second campaign. The key is still derived from the campaign, so the same command run again within 24 hours returns the campaigns it already created.
- `memorystore set` no longer says an item written without `--ttl` stays until something removes it: Roblox's specification marks the TTL required and caps it at 45 days. The line printed when Roblox reports no expiry says just that.
- `servers versions` and `servers list` say nothing has run recently enough to be listed, instead of naming a 30-day window Roblox does not document.

## [0.5.0] - 2026-12-07

### Added

- **`rbx-ops sessions`: player sessions and their client logs.** Built on the two endpoints Roblox added on 2026-12-05, which take an API key with `universe:read`.
  - `sessions query` finds sessions newest first, by time window (`--since 1h`, `--until`), place version, server job, device, OS, exit (`--exit crashed`), custom event, funnel step, lowest frame rate (`--fps-below 20`), peak memory, device RAM, duration and support requests. Roblox returns at most 500 per query and says how many matched.
  - `sessions logs <session>` shows what the client logged, oldest first, with `--severity` and a case-insensitive `--search` that Roblox matches over the whole log. It takes the session id alone and finds the place and the server from the session, then prints the `servers logs` command for the server side.
  - `sessions places` lists the places with sessions in the last 30 days and their played versions.
  - `--json` on all three and `--csv` on `query` and `logs`, documented in `docs/sessions.md`.

### Security

- `serde_json` 1.0.157, for RUSTSEC-2026-0649 (`RawValue` deserialized from a map skipped JSON validation).

## [0.4.2] - 2026-11-30

### Fixed

- **`RBX_COOKIE=` (or `--cookie ""`) is no cookie in `rbx-group members --role`.** Built on rbx-core 0.5.2: an empty or blank value used to be taken for a session, and the role listing sent it as a `.ROBLOSECURITY=` header with no value. It now lists the role through Open Cloud, as with no cookie at all, and still keeps a signed-in Studio out.

## [0.4.1] - 2026-11-30

### Fixed

- **`RBX_API_KEY` set but empty, or only whitespace, is no key.** Every command that needs one now stops with "API key required" instead of sending a request with an empty key, which Roblox refused with a 401. Built on rbx-core 0.5.1.
- Built on rbx-core 0.5.1: in `rbx-group`, a `Set-Cookie` that deletes the session cookie with its expiry time glued to the zone (`00:00:00GMT`) is no longer taken for a rotation.

## [0.4.0] - 2026-11-30

### Changed

- **`rbx-group` follows a session cookie that Roblox rotates during a run.** Roblox may answer a request with a new `.ROBLOSECURITY` value (`Set-Cookie`), and the old one can then be refused. Built on rbx-core 0.5.0, the rest of the run sends the new value, and one warning on stderr says what to do: a cookie passed with `--cookie` / `RBX_COOKIE` will expire and has to be replaced with a fresh one, and a cookie read from Roblox Studio may expire, so sign in to Studio again if requests start failing. A new value is taken only from the answer to a request that carried the cookie, and a deletion is ignored. The value is never printed, logged or written anywhere.

- **A cookie pasted as a whole browser `Cookie` header is accepted.** A `--cookie` / `RBX_COOKIE` value copied with the other cookies around it (`a=b; .ROBLOSECURITY=<value>`), or with the name in another case or with spaces around it, is now reduced to its `.ROBLOSECURITY` value. Before, it gained a second `.ROBLOSECURITY=` prefix and Roblox refused it.

## [0.3.0] - 2026-11-30

### Changed

- **Certificates are checked by the operating system's verifier.** Built on rbx-core 0.3.0 and reqwest 0.13: TLS is still rustls over the OS trust store, but a server's certificate now goes through the platform verifier (rustls-platform-verifier) rather than being checked against the roots read out of the store, so Windows and macOS apply their own checks to it, and no longer read a CA from `SSL_CERT_FILE` or `SSL_CERT_DIR`: install it in the system store (the Windows certificate store, the macOS Keychain). Linux still reads both variables. The crypto underneath is aws-lc-rs rather than ring. The proxy still comes from `HTTPS_PROXY` and the other environment variables only.

## [0.2.3] - 2026-11-11

### Fixed

- **`memorystore set --ttl` sends the durations its help shows as seconds.** `10m` and `2h` went out as written, a form the API does not read; they are now sent as `600s` and `7200s`. A TTL that cannot be read is refused before any request.
- **A data write that does not land keeps every older backup.** `data set`, `reset`, `restore`, `copy` and `delete-key` applied `--keep` as they wrote the backup, before the confirmation, so answering no or a refused request still deleted the oldest backups of the entry. They are pruned once the write has landed.
- **`ads cancel`, `pause` and `resume` refuse an empty `--name`.** Every campaign name starts with the empty string, so `--name ""` selected every campaign on the account. It is refused before any request.
- **The quick start's `servers` commands pass `--place-id`.** Servers belong to a place, and with `--universe-id` alone both stopped at "no target".

## [0.2.2] - 2026-11-11

### Security

- **The API key no longer follows a redirect to another host.** Every command stops at a redirect that leaves the host it called and reports it with its status. A request redirected elsewhere used to go there with its `x-api-key` header.

### Fixed

- **A write answered after a redirect says it may have landed.** `data increment`, `data ordered increment`, `restart launch` and `message` followed a 302 as a GET, and a 4xx from wherever it pointed read as a refusal. The error now says the write may have gone through and how to check, as after a 5xx, and so does a redirect to another host.

## [0.2.1] - 2026-11-10

### Fixed

- `data increment`, `data ordered increment`, `restart launch` and `message` are sent again after a failure to connect, which sent nothing. They are still not sent again once the request has left.
- A wait before a retry says what Roblox answered: a rate limit after a 429, the status after a 5xx. Every wait read "Rate limited by Roblox".

## [0.2.0] - 2026-11-10

### Changed

- **`data ordered set`, `increment` and `delete` are dry runs until `--apply`**, like every other write. They wrote as soon as the question was answered, and `--yes` alone wrote at once. A script that calls one of them now needs `--apply`.

### Fixed

- `group rank` and `unrank` refuse an `--env` that `rbxplace.toml` does not have, `all`, and a group of envs. Each fell back to the top-level `[owner]`, so a typo acted on another group than the one meant.
- A write that is not idempotent is no longer sent again after a 5xx or a timeout: `data increment`, `data ordered increment`, `restart launch` and `message`. Roblox may have applied it before the answer was lost, and a second one added the amount, launched the restart or delivered the message twice. The error says the request may have landed and how to check, and a 2xx whose answer cannot be read says the write is applied. A 429 is still retried: it is a refusal before anything happened.

## [0.1.1] - 2026-11-09

### Security

- Release archives carry a build provenance attestation: `gh attestation verify <zip> --repo rbx-forge/rbx-ops`. The build jobs run with read access only, and the publishing job alone may write.

### Fixed

- `servers versions`, `list` and `logs` take `--universe-id` with `--place-id`, like every other command, and no longer refuse everything but `--env`.

## [0.1.0] - 2026-11-08

First release as a standalone tool.

- `servers`, `analytics`, `ban`, `group`, `restart`, `data`, `memorystore`, `message`, `secret` and `ads`, with `user` hidden from `--help`.
- Every write is dry-run by default and needs `--apply`; `--env all` is refused.
- `--json` on most reads, and on some writes when paired with `--yes`. Each command's page in `docs/` lists which subcommands take it and the fields of each document.
