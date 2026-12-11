# Security policy

`rbx-flags` writes Roblox Studio's local settings: a JSON file under
`%LOCALAPPDATA%\Roblox` and one value of the current user's registry. It
handles no credential and makes one network request, only with
`check --online`, to Roblox's public settings address. That makes the threat
model short, but worth stating.

## Reporting a vulnerability

Report it privately, through GitHub: on this repository, open the **Security**
tab and choose **Report a vulnerability**, or go straight to
<https://github.com/rbx-forge/kaji/security/advisories/new>.

Do not open a public issue for a vulnerability.

What helps: the `rbx-flags --version`, the command you ran, what you expected,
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

- A write anywhere other than the flags file, the registry value, the legacy
  files the README documents and `%LOCALAPPDATA%\rbx-flags\`.
- A key of the flags file, a beta or any other part of the registry value
  changed or lost beyond what the plan printed, including on a `--dry-run`,
  a `check` or a refused run.
- A request sent anywhere other than `clientsettingscdn.roblox.com`, or sent
  by a command other than `check --online`.
- Dependency vulnerabilities with a plausible path to any of the above.

Out of scope:

- Anything requiring an attacker who already runs code as your Windows user:
  that user can write the same file and registry value without this tool.
- What a flag or a beta does once set. Report that to Roblox.

## Verifying a download

Each release archive carries a build provenance attestation, a signed
statement of which workflow run and commit produced it:

```sh
gh attestation verify rbx-flags-v0.0.0-x86_64-pc-windows-msvc.zip --repo rbx-forge/kaji
```

The same archives are copied to `rbx-forge/rbx-flags`, so an archive downloaded from there verifies with `--repo rbx-forge/kaji` too.
