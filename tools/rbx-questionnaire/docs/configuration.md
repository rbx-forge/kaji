# Configuration

rbx-questionnaire reads two files: `rbxquestionnaire.toml`, the answers, which it writes and you edit; and `rbxplace.toml`, which it only reads, to turn `--env` into a universe id. Neither has a JSON schema.

## `rbxquestionnaire.toml`

What the experience declares about its content. Its path is `rbxquestionnaire.toml` in the current folder, or `-c, --config <PATH>`. [`pull`](commands.md#pull) writes it; `show`, `check` and `submit` refuse to run without it.

```toml title="rbxquestionnaire.toml"
# Does your experience contain depictions of violence?
# options: No, Yes (Contains Violence)
[[question]]
id = "d5ef1b27-908d-7f3c-6842-7206aba90d76"
topic = "Violence"
answer = "yes"
```

The file is a list of `[[question]]` tables, one per question, in any order. `pull` writes one for every question, follow-ups included, with the question's text and options as a comment above it so the file reads without calling Roblox. It keeps every comment you add, so the reason for an answer can sit next to it.

### `id`

Roblox's id for the question. Required. It is the identity of an entry: it stays the same when Roblox rewords the question, and it is how `check` tells a new question from one the file already answers. Copy it from what `pull` wrote; never make one up.

An entry whose `id` the questionnaire no longer has is reported as `no longer asked` and blocks nothing.

### `topic`

A label for people, from the section of the questionnaire the question sits in. Optional, and never matched on. It is the name the problems and `show` print.

### `answer`

The answer. Required as a key; `pull` writes it blank (`answer = ""`). A blank answer is an unanswered question, as is a question with no entry: either stops a submission. Nothing is defaulted.

The answer is matched against the question's options, in this order:

1. The option's whole text, ignoring case: `no` matches `No`.
2. The option's id, exactly.
3. The start of the option's text, ignoring case, when only one option starts that way: `yes` matches `Yes (Contains Violence)`.

An answer that starts more than one option is refused rather than resolved to the first: `M`, when the options are `Mild` and `Moderate`, has to be written out further. An answer that matches nothing is refused with the options listed.

`pull --fill` is stricter: it writes its word only into a question with an option whose whole text is that word, so `--fill no` never answers "None of the above" or "Not applicable".

### Follow-up questions

Some options reveal further questions, which exist only once that option is chosen. A follow-up is an entry like any other. It is required when the option above it is the answer, and otherwise neither required nor submitted, and keeps its answer: flipping a "yes" back to "no" loses nothing written underneath it.

Answering "no" throughout reveals none, which is why a declaration that says only "no" passes with fewer answers than the file holds.

### Other keys

Keys besides `id`, `topic` and `answer` are not read.

## `rbxplace.toml`

The project file of [rbx-deploy](../../rbx-deploy/docs/index.md), shared so an environment name means the same universe to every tool. rbx-questionnaire only reads it, and only for `--env`.

```toml title="rbxplace.toml"
[prod]
universe_id = 1234567890

[dev]
universe_id = 1234567891
```

`--env prod` reads the top-level table `[prod]` and its `universe_id`. Everything else in the file is ignored. Its path is `rbxplace.toml` in the current folder, or `--places-file <PATH>`. `--universe-id` takes precedence and needs no file.

## Environment variables

| Variable | Meaning |
|---|---|
| `RBX_COOKIE` | The `.ROBLOSECURITY` cookie, when `--cookie` is not given. Empty or blank means "no cookie", and a signed-in Studio is not looked up either |

The cookie may be the bare value, `.ROBLOSECURITY=<value>`, or a whole browser `Cookie` header with other cookies around it: the `.ROBLOSECURITY` value is taken from it.
