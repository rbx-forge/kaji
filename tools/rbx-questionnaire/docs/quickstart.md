# Quick start

From nothing to a filed declaration: write the questions into a file, answer them, review them, and submit.

## 1. Install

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

## 2. Name the universe

Each command needs the universe the questionnaire belongs to. In a project that has an `rbxplace.toml`, name an environment of it:

```toml title="rbxplace.toml"
[prod]
universe_id = 1234567890
```

and pass `--env prod`. The file is only read. Without one, pass `--universe-id 1234567890` instead. The examples below use `--env prod`.

## 3. Give it a session

These endpoints take a `.ROBLOSECURITY` cookie, not an API key. The account needs edit access to the universe.

Sign in to Roblox Studio with that account. The first command asks once before it uses the session:

```text
Roblox Studio is signed in on this machine. Send that session cookie? It is a full-account credential, more powerful than any API key. [y/N]
```

Answer `y`. To pass a cookie of your choice instead, set `RBX_COOKIE` or pass `--cookie`.

## 4. Write the questions

```sh
rbx-questionnaire pull --env prod
```

```text
Wrote rbxquestionnaire.toml with 26 question(s).
Fill in each remaining `answer`, then run `check`.
```

Every question Roblox asks is in the file, follow-ups included, each with its text and options as a comment, and a blank `answer`:

```toml title="rbxquestionnaire.toml"
# Does your experience contain depictions of violence?
# options: No, Yes (Contains Violence)
[[question]]
id = "d5ef1b27-908d-7f3c-6842-7206aba90d76"
topic = "Violence"
answer = ""
```

To start from "no" rather than type every answer, `pull --env prod --fill no` writes `No` into each blank question that offers it. The answers it writes are still yours: read them before you submit.

## 5. Answer

Fill in each `answer`. It matches an option by its text, so `no` is enough, and `yes` finds `Yes (Contains Violence)`. See [answers](configuration.md#answer) for the full rule.

```toml
answer = "yes"
```

Some options reveal follow-up questions. The file already holds them; a "yes" makes them required:

```sh
rbx-questionnaire check --env prod
```

```text
  unanswered: Violence
      <the first line of the follow-up question>
      options: Mild, Moderate
```

Each problem names the question's topic, the first line of its text, and the options it offers. Answer the follow-up too (`answer = "mild"`), and run `check` again until it prints the count and exits 0:

```text
26 question(s) asked, 16 answered.
```

The first number counts every question in the questionnaire, follow-ups included; the second, the questions your answers reach. Follow-ups behind an option you did not choose are not required and not submitted.

## 6. Review

```sh
rbx-questionnaire show --env prod
```

prints each question your answers reach, and the option chosen:

```text
Universe 1234567890, questionnaire <questionnaire id>

  Violence  Yes (Contains Violence)
  Violence  Mild
  Blood     No
  ...
```

Commit `rbxquestionnaire.toml` and have it reviewed like any other change: it is what your game declares.

## 7. Submit

See what Roblox makes of it, without filing:

```sh
rbx-questionnaire submit --env prod --dry-run
```

Roblox validates the answers, then previews the rating:

```text
About to declare, for universe 1234567890:
  Violence  Yes (Contains Violence)
  ...

Resulting age rating: <the rating Roblox returns>

Dry run, nothing filed.
```

Then file it:

```sh
rbx-questionnaire submit --env prod
```

The same output, then a question naming the experience and the account, answered "no" unless you type `y`:

```text
File this declaration with Roblox, for "My Game" (universe 1234567890), as "my_account"? [y/N]
```

```text
Submitted (<submission id>).
```

## 8. Keep it current

Roblox keeps the last submission. Add `check` to CI, with `RBX_COOKIE` from the CI's secret store (CI has no terminal to answer the Studio question):

```sh
rbx-questionnaire check --env prod
```

When Roblox changes the questionnaire, `check` fails on the new question. Run `pull` again: it adds what is missing and touches nothing already in the file. Answer, review, and `submit`.
