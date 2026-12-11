# Security policy

`rbx-assets` handles an Open Cloud API key, and what it does with it cannot be
undone: Roblox offers no way to delete an uploaded asset, and every rejected
upload counts against the account that made it. That makes the threat model
worth stating.

## Reporting a vulnerability

Report it privately, through GitHub: on this repository, open the **Security**
tab and choose **Report a vulnerability**, or go straight to
<https://github.com/rbx-forge/kaji/security/advisories/new>.

Do not open a public issue for a vulnerability. Do not paste a real API key
into a report: a redacted reproduction is always enough.

What helps: the `rbx-assets --version`, the command you ran, what you expected,
what happened, and why it is a security problem rather than a bug. A proof of
concept is welcome but never required.

**What to expect.** This is a solo-maintained project. An acknowledgement
within a week is the realistic commitment; a fix lands as fast as the severity
warrants. You will be credited in the advisory and the changelog unless you
ask otherwise. There is no bounty program.

## Supported versions

Only the latest release. At 0.x, fixes go out as a new release rather than
being backported.

## What counts

In scope:

- The API key written to disk, logged, printed, or sent to any host other
  than `apis.roblox.com`.
- An upload sent without a confirmation: on a run that was not given `--yes`
  and had nobody to ask, or on a `--dry-run`.
- An upload of a file the printed plan did not list, or a batch sent after a
  rejection the run had already seen.
- A file name, path or other project detail sent to Roblox in an asset's
  name or description, instead of the configured text.
- Dependency vulnerabilities with a plausible path to any of the above.

Out of scope:

- An API key reaching what it is allowed to reach.
- Moderation decisions, quotas, rate limits and other Roblox-side behavior.
  Report those to Roblox.
- Anything requiring an attacker who already has your credentials, or write
  access to your machine or your repository.

## Verifying a download

Each release archive carries a build provenance attestation, a signed
statement of which workflow run and commit produced it:

```sh
gh attestation verify rbx-assets-v0.0.0-x86_64-unknown-linux-gnu.zip --repo rbx-forge/kaji
```

The same archives are copied to `rbx-forge/rbx-assets`, so an archive downloaded from there verifies with `--repo rbx-forge/kaji` too.
