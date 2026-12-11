# rbx-questionnaire

Declare, review and submit a Roblox experience's content questionnaire, the answers that decide its **age rating**, from a file you commit.

```sh
rbx-questionnaire pull   --env prod    # write the questions into rbxquestionnaire.toml
rbx-questionnaire check  --env prod    # every question answered? non-zero if not
rbx-questionnaire submit --env prod    # shows the resulting age rating, then asks
```

[Quick start](quickstart.md){ .md-button .md-button--primary } [Commands](commands.md){ .md-button } [Configuration](configuration.md){ .md-button } [Troubleshooting](troubleshooting.md){ .md-button }

**Nothing is defaulted.** An unanswered question stops a submission. It is never filled in for you: "no" to everything is a true answer for many games and a false filing for others.

**Answers in review.** The declaration is a file next to the game, in version control, where a reviewer can read it and disagree with it.

**Follow-ups tracked.** Some options reveal further questions, required like the rest. The file holds them all, so flipping an answer keeps what you wrote under it.

**Roblox has the last word.** `submit` asks Roblox to validate the answers and preview the rating before it files anything.

These are the Creator Hub's own endpoints, authenticated with a `.ROBLOSECURITY` cookie. Roblox does not document them, and they can change without notice.

## When to reach for it

- A new experience needs its questionnaire filled in before it can be rated.
- Roblox added a question, and the experience's declaration is now incomplete.
- The game changed (a weapon, a chat feature) and its answers have to change with it.
- CI should fail when the declaration no longer covers every question Roblox asks.

## Install

=== "Rokit"

    ```sh
    rokit add rbx-forge/rbx-questionnaire
    ```

=== "mise"

    ```sh
    mise use --pin github:rbx-forge/rbx-questionnaire
    ```

=== "mise.toml"

    ```toml
    [tools]
    "github:rbx-forge/rbx-questionnaire" = "0.5.3"
    ```

Both read `rbx-forge/rbx-questionnaire`, the release mirror of the archives built in `rbx-forge/kaji`. Archives for every platform, with a `SHA256SUMS`, are on the [releases page](https://github.com/rbx-forge/rbx-questionnaire/releases).

## In 30 seconds

```sh
$ rbx-questionnaire pull --env prod --fill no
Wrote rbxquestionnaire.toml with 26 question(s).
Answered 18 of them with 'no'. Read them before submitting: they are what your game declares.
Left blank, no matching option: AI Interaction, Blood, Crude Humor, Fear, Violence.
Fill in each remaining `answer`, then run `check`.
```

The answers land in the file, where they are read and committed. The questions left blank are follow-ups whose options are not "no"; they are only asked when an answer above them says yes. Then:

```sh
rbx-questionnaire check --env prod            # exit 0: every question asked is answered
rbx-questionnaire submit --env prod --dry-run # Roblox validates and shows the rating
rbx-questionnaire submit --env prod           # the same, then asks, then files
```

Roblox keeps the last submission: run `check` in CI, and `submit` when the answers change.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Done. Also a `submit` you answered "no" to, and a `check` whose only finding is a question Roblox no longer asks |
| 1 | An error, a refused submission, or a `check` that found a question unanswered or answered with no matching option |
| 2 | The command line could not be parsed (an unknown flag, a missing value) |

---

A community tool under [MPL-2.0](https://github.com/rbx-forge/kaji/blob/main/tools/rbx-questionnaire/LICENSE), not affiliated with Roblox Corporation. Source and changelog on [GitHub](https://github.com/rbx-forge/kaji/tree/main/tools/rbx-questionnaire).
