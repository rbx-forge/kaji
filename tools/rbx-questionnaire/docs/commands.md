# Commands

```text
rbx-questionnaire <command> [flags]
```

Four commands: `pull`, `show`, `check` and `submit`. There is no `--json` output: every command prints lines for reading, problems on stderr.

## Common flags

Every command takes these. Each one reads the live questionnaire first, so each needs a universe and a cookie.

- `--universe-id <ID>`: the universe to ask about. Takes precedence over `--env`.
- `--env <NAME>`: an environment of `rbxplace.toml` to read the universe id from (see [rbxplace.toml](configuration.md#rbxplacetoml)). One of the two is required.
- `--places-file <PATH>`: where `rbxplace.toml` lives. Default `rbxplace.toml`, in the current folder.
- `-c, --config <PATH>`: the answers file. Default `rbxquestionnaire.toml`, in the current folder.
- `--cookie <COOKIE>`: a `.ROBLOSECURITY` cookie, or `RBX_COOKIE`. Never printed, not even in `--help`.
- `--auto-cookie`: use the session of a signed-in local Studio without asking first.
- `--no-auto-cookie`: never use the session of a signed-in local Studio. Not with `--auto-cookie`.

### Where the cookie comes from

1. `--cookie`, else `RBX_COOKIE`. An empty or blank value (`RBX_COOKIE=`) means "no cookie" and stops here: Studio is not looked up either, and the command fails.
2. A signed-in local Roblox Studio, after a yes. On a terminal it asks once; where nobody can answer (no terminal, or stdout redirected) it refuses and says so. `--auto-cookie` is the yes in advance, `--no-auto-cookie` the no.

The account needs edit access to the universe. In CI, set `RBX_COOKIE` from the secret store.

If Roblox rotates the cookie during a run, the rest of the run uses the new value and one warning on stderr says so. A cookie passed with `--cookie` or `RBX_COOKIE` will then expire and has to be replaced with a fresh one.

## `pull`

Writes `rbxquestionnaire.toml` from the live questionnaire, or adds to it.

```sh
rbx-questionnaire pull --env prod
rbx-questionnaire pull --universe-id 1234567890 --fill no
```

- A missing file is written whole: a header, then one `[[question]]` entry per question, follow-ups included, each with the question's text and options as a comment and a blank `answer`.
- An existing file is only appended to. An answer already there is never rewritten, no entry is ever removed, and your comments and formatting are kept. A question Roblox no longer asks stays in the file (and is reported by `show` and `check`).

Flags, besides the [common ones](#common-flags):

- `--fill <ANSWER>`: write this answer into every blank question that offers it, typically `--fill no`. The option must match the whole word, ignoring case: `no` fills `No`, never "None of the above". A question with no such option stays blank and is listed. Blanks already in the file are filled too, so a second `pull --fill` finishes what a first could not reach. Existing answers are never overwritten.

What it prints:

```text
Wrote rbxquestionnaire.toml with 26 question(s).
Added 1 new question(s) to rbxquestionnaire.toml. Nothing already there was touched.
rbxquestionnaire.toml is up to date (26 question(s)).
```

one of these three, then, as they apply:

```text
Answered 18 of them with 'no'. Read them before submitting: they are what your game declares.
Left blank, no matching option: AI Interaction, Blood, Crude Humor, Fear, Violence.
Fill in each remaining `answer`, then run `check`.
```

## `show`

Prints the questions your answers reach, and the option each one chose. Follow-ups behind an option you did not choose are not shown.

```sh
rbx-questionnaire show --env prod
```

```text
Universe 1234567890, questionnaire <questionnaire id>

  Violence  Yes (Contains Violence)
  Blood     No
```

Then, on stderr, every [problem](#problems) with the file. `show` exits 0 either way: it is for reading. The answers file must exist.

## `check`

Exits non-zero unless every question Roblox asks is answered. The CI contract.

```sh
rbx-questionnaire check --env prod
```

Complete, it prints the count and exits 0:

```text
26 question(s) asked, 16 answered.
```

The first number counts every question in the questionnaire, follow-ups included; the second, the questions your answers reach.

Otherwise it prints each [problem](#problems) on stderr. It exits 1 when one stops a submission, and 0 when the only ones are questions Roblox no longer asks.

A questionnaire with no question in it fails the check: an empty answer from Roblox, or one in a shape this tool does not read, is not a complete declaration.

## `submit`

Validates the answers with Roblox, shows the resulting age rating, asks, then files the declaration.

```sh
rbx-questionnaire submit --env prod --dry-run
rbx-questionnaire submit --env prod
rbx-questionnaire submit --env prod --yes
```

In order:

1. The declaration is planned from the file. Any [problem](#problems) that stops a submission is printed, and nothing is sent.
2. Roblox validates the answers. A refusal prints Roblox's failures and stops.
3. Roblox previews the rating. The answers and the rating are printed:

    ```text
    About to declare, for universe 1234567890:
      Violence  Yes (Contains Violence)
      Blood     No

    Resulting age rating: <the rating Roblox returns>
    ```

    When the preview carries none, the line reads `Roblox did not return a rating for these answers.`

4. If Roblox's preview marks the answers as not submittable (`disableSubmitButton`), the run stops, whatever the flags: `--yes` does not override it, and a `--dry-run` fails on it too, so a dry run that passes is one the real run would file.
5. `--dry-run` stops here: `Dry run, nothing filed.`
6. Without `--yes`, it asks, naming the experience and the account the cookie signs in as. The default is no:

    ```text
    File this declaration with Roblox, for "My Game" (universe 1234567890), as "my_account"? [y/N]
    ```

    A name that cannot be read is said in the question (`its name could not be read`), which is asked all the same. Answering no prints `Nothing filed.` and exits 0.

7. The questionnaire id is read again. If Roblox changed the questionnaire while the command ran, nothing is filed.
8. The declaration is filed: `Submitted (<submission id>).`, or `Submitted.` when Roblox returns no id.

Only the answers your choices reach are sent: a follow-up behind an option you did not choose is not submitted, and keeps its answer in the file.

Flags, besides the [common ones](#common-flags):

- `--dry-run`: validate and show the rating, then stop without filing anything.
- `-y, --yes`: skip the confirmation. For CI, where nobody is there to answer. Without it, the question needs a terminal.

## Problems

`show` and `check` report these problems on stderr, and `submit` prints them when it refuses:

| Problem | Printed as | Stops a submission |
|---|---|---|
| A question asked and not answered (absent from the file, or a blank `answer`) | `unanswered: <topic>`, the question's first line, its options | Yes |
| An answer that matches no option | `'<answer>' is not an option for: <topic>`, the options | Yes |
| An answer that is the start of more than one option | `'<answer>' fits more than one option for: <topic>`, the matches | Yes |
| An entry for a question the questionnaire no longer has | `no longer asked: <topic> (<id>)` | No |

An unanswered question also hides the follow-ups behind it: which ones are asked depends on the answer, so they are reported once it is given.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Done. Also a `submit` you answered "no" to, and a `check` whose only finding is a question Roblox no longer asks |
| 1 | An error, a refused submission, or a `check` that found a problem that stops a submission |
| 2 | The command line could not be parsed (an unknown flag, a missing value) |

An error is printed on stderr as `Error: <message>`. See [Troubleshooting](troubleshooting.md).
