# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.4] - 2026-12-11

### Changed

- First release built in rbx-forge/kaji; the same archives are published in rbx-forge/rbx-observe as before, so `rokit add` and `mise use github:rbx-forge/rbx-observe` keep working.

## [0.3.3] - 2026-12-07

### Security

- `serde_json` 1.0.157, for RUSTSEC-2026-0649 (a `RawValue` deserialized from a map skipped JSON
  validation) and RUSTSEC-2026-0650 (parsing untrusted input could overflow the stack).
- `url` 2.5.9, for RUSTSEC-2026-0592 (stack overflow in `Url::origin()` on nested `blob:` URLs).

## [0.3.2] - 2026-11-11

### Security

- **Release archives carry a build provenance attestation**:
  `gh attestation verify <zip> --repo rbx-forge/rbx-observe`. The build jobs
  run with read access only, and the publishing job alone may write.

## [0.3.1] - 2026-11-11

### Fixed

- **The README contradicted the tool about creators** (documentation only).
  It said the tool never shows person-level data, while `game` and `snapshot`
  print the creator of every experience, in the text and in `--json`: for a
  user-owned one, the account name and its numeric id. It now says what the
  tool does: the creator is the one identity shown, and nothing is followed
  from it (no profile, presence, inventory, group memberships, other games by
  that user or history). Tests assert that no request is keyed to a user or
  carries the creator's id. A group's owner and roster stay excluded.
- **`group 0` and `asset 0` are refused before any request**, with exit code
  1 and `0 is not a valid id`, as a target of `0` already was. They used to
  be sent to Roblox.

### Security

- **`h2` 0.4.20 and `tokio` 1.54.1**, for RUSTSEC-2026-0258 and -0386. The one
  to read is -0258: a server could make the HTTP/2 client queue empty frames
  without limit, until memory ran out.
- **rustls 0.23.46**, up from 0.23.43, for three advisories:
  GHSA-c8m5-c952-6cm4 (a session's `Debug` output exposed TLS secrets),
  GHSA-w44r-93j7-qv28 (an unauthenticated ServerHello could downgrade later
  handshakes to a classical key share) and GHSA-h2v8-394m-p7vv (certificate
  decompression could allocate up to 1 GiB before authentication). rustls
  sits in `Cargo.lock` but is not built into the binary, whose TLS goes
  through reqwest's default `native-tls`, so no release was exposed: the
  bump keeps the lockfile clean of known advisories.

## [0.3.0] - 2026-08-15

### Changed

- **`snapshot` prints every section** rather than a summary. The command
  promises everything about one experience and delivered twelve lines, which
  was a designer's judgement about what a reader wants imposed on a command
  named for the opposite. `--summary` keeps the short form for whoever does
  want it, and `--json` is unchanged.

## [0.2.0] - 2026-08-15

### Added

- **`snapshot`**: one experience, one JSON document, one timestamp: the
  artifact the tool was missing. Comparing a storefront across weeks is the
  point, and until now it meant running five commands and reconciling five
  files. It reuses what `game` already fetched rather than asking Roblox twice
  for the carousel and the place list. `--places` adds the per-place probing,
  which is opt-in because it costs two unbatchable requests per place.

## [0.1.0] - 2026-08-15

First release. Installable through Rokit.

### Added

- **`charts`**: Roblox's own discovery rankings, including `top-earning` and
  the fourteen `trending-in-<category>` sorts that are its real genre taxonomy.
  The only command that needs no id: it is where the universe ids come from.
  `--sort`, `--category`, `--limit` (rendering only; `--json` stays complete).
- **Eight read commands**: `game`, `storefront`, `badges`, `media`, `places`
  (each taking a universe id, a place id with `--place`, or a roblox.com game URL),
  plus `group` and `asset`. All of them support `--json`.
- **`places`**: every place in a universe, whether each looks published or
  internal, and the live server fleet on it (servers, players, seats, fill
  rate). The published state is an inference from the place's product id and
  says so; Roblox's own `isPlayable` needs a session.
- **`group` reports live players and unlisted games.** The catalog's CCU costs
  one batched request for up to 50 universes. Roblox also hands anonymous
  callers a group's staging and test places: those are counted in the summary
  always and named only under `--all`.
- **The age gate is reported separately from the maturity label.** They are
  independent: two experiences can both be `Minimal` while one is open to
  everyone and the other is 16+.
- **`game` reports the page in full**: description, the maturity label
  (`Minimal`, `Mild (9+)`, …) with the content descriptors Roblox actually
  found, and every place in the universe rather than only the root one. Per
  place public/private is not exposed anonymously, and the output says so
  instead of guessing.
- **`group`**: a studio, its member count and entry policy, and every public
  game it publishes, most-visited first. Its owner, its shout and its
  membership roster are in the payloads and are deliberately not read.
- **Output carries ids, not URLs.** A URL on every row was long, repetitive
  and not even an image link: the CDN URL cannot be built from an asset id, so
  what was printed was the API call. Listings are now one line per item and end
  with a single `rbx-observe asset <ids…>` hint.
- **`asset`**: any asset id resolved to the CDN URL that renders it, batched,
  with `--size` validated before the request. A URL is only reported for a
  `Completed` render. Roblox answers a bad id with a placeholder image and no
  error, so trusting the URL over the state would hand back a working link for
  a wrong id.
- **Asset ids everywhere they exist.** Icon (through the place asset, the only
  public route to an icon's asset id), page banner, every carousel screenshot,
  and the icon of every pass, product and badge.
- **The `AssetTypeId` guard.** `economy.roblox.com/v2/assets/{id}/details`
  answers `200` with an unrelated asset when handed a universe id instead of a
  place id. Any response that is not a Place is refused rather than reported.
- **Adaptive pacing.** One request per second per host, widening 1.5× on every
  429 up to 6s and never narrowing, because the Roblox quota is a sliding
  window rather than a flat rate. Retries on 429 and 5xx with 1s/2s/4s backoff.
- **Docs**: [docs/commands.md](docs/commands.md) and
  [docs/endpoints.md](docs/endpoints.md), the latter carrying every endpoint's
  pagination idiom, its traps, and the measurements behind the pacing.
- **85 tests, none of which touch the network.** HTTP goes through `wiremock`
  and asserts the request that was emitted; the human rendering is snapshotted
  whole with `insta`, since `render()` returns a `String`; and `assert_cmd`
  drives the built binary for the clap surface, the exit codes (2 for a usage
  error, 1 for a bad value) and the messages a user actually meets.
- Repository skeleton: CI (fmt, clippy `-D warnings`, test, doc), a release
  workflow on annotated tags, Dependabot for Actions, contribution and security
  files, issue and PR templates, DCO sign-off from the first commit.

[Unreleased]: https://github.com/rbx-forge/kaji/compare/rbx-observe-v0.3.4...HEAD
[0.3.4]: https://github.com/rbx-forge/kaji/compare/rbx-observe-v0.3.3...rbx-observe-v0.3.4
[0.3.3]: https://github.com/rbx-forge/kaji/compare/rbx-observe-v0.3.2...rbx-observe-v0.3.3
[0.3.2]: https://github.com/rbx-forge/kaji/compare/rbx-observe-v0.3.1...rbx-observe-v0.3.2
[0.3.1]: https://github.com/rbx-forge/kaji/compare/rbx-observe-v0.3.0...rbx-observe-v0.3.1
[0.3.0]: https://github.com/rbx-forge/kaji/compare/rbx-observe-v0.2.0...rbx-observe-v0.3.0
[0.2.0]: https://github.com/rbx-forge/kaji/compare/rbx-observe-v0.1.0...rbx-observe-v0.2.0
[0.1.0]: https://github.com/rbx-forge/kaji/releases/tag/rbx-observe-v0.1.0
