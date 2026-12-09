<!--
Thanks for the patch. The checklist is short on purpose: it is what CI checks
plus the two things CI cannot.
-->

## What this changes

<!-- One paragraph. Name the tool or tools it touches. If it fixes an issue,
     "Closes #N", one `closes` per number, since `Closes #1, #2` only closes
     the first. -->

## Why

<!-- The reasoning, not the diff. What breaks without it, or what it makes
     possible. -->

---

- [ ] `cargo fmt` and `cargo clippy -p <crate> --all-targets -- -D warnings` are clean for every crate touched
- [ ] `cargo test -p <crate>` passes, and behaviour changes come with a test that fails without them
- [ ] HTTP tests assert the **request** that goes out, not only that a canned response parsed
- [ ] Docs moved with the code (the tool's `README.md`, `docs/`, and a `## [Unreleased]` line in its `CHANGELOG.md`)

**If this PR calls a new Roblox endpoint**, name it here with one line on why
the tool needs it.
