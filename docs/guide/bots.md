# Bots

## What your factory's folder holds

A factory is a folder like this. `forge factory init ~/factories/acme --bots all` makes
`forge.toml`, `channels.toml`, the bots and the glossary; you add the rest as you need it.

```text
forge.toml              the factory: its id, the default model, budgets
channels.toml           the channels besides #all, and which bots are in each
bots/<id>/bot.toml      one bot: its name, model, skills and rules
bots/<id>/system.md     what the bot is for, in your words
skills/<id>/SKILL.md    instructions a bot reads when the work fits them
knowledge/GLOSSARY.md   your words for things, which bots may be given
policies/*.toml         limits for every bot (see asks.md)
routines/*.toml      what starts bots without you typing
workflows/*.toml        steps a card or a routine runs through
mcp/servers.toml        MCP servers bots may use
```

It's yours to keep in Git and share with your team. `factory init` makes no repository, so make
one, once:

```sh
git init ~/factories/acme
git -C ~/factories/acme add -A && git -C ~/factories/acme commit -m "Start the factory"
```

Bots never change these files themselves: a bot proposes a skill change, a glossary term or
a decision, and it waits for you in Waiting as a diff to accept or reject.

## Add a bot

Write its `bot.toml`. Everything but `[bot]` may be left out.

```toml
# bots/docs-writer/bot.toml
[bot]
id = "docs-writer"
name = "Docs writer"
description = "Keeps the README and the user guide true"

[model]
model = "sonnet"

[context]
skills = ["release-notes"]
knowledge = ["glossary"]

[permissions]
files = { read = "always", write = "always", delete = "ask" }
git = { read = "always", write = "ask", push = "never" }
commands = [
  { rule = "npm run docs:build", mode = "always" },
  { rule = "npm test …", mode = "ask" },
  { rule = "rm …", mode = "never" },
]
board = { comment = "always", create_card = "ask" }

[budgets]
tokens = 200000
wall_time = "20m"
```

The folder's name is the bot's id. Beside `bot.toml`, its `system.md` says what it's for:

```markdown bots/docs-writer/system.md
You keep the project's README and its user guide true to what the code does.
Read the code before you write about it, and keep each page short.
```

A skill is a `SKILL.md` whose front matter says when it fits; a bot reads the skills it lists
when the work fits them:

```markdown skills/release-notes/SKILL.md
---
name: release-notes
description: Write release notes from the commits since the last tag. Use when asked for release notes.
---

List the commits since the last tag with `git log`, then group them as Added, Changed and Fixed.
```

`knowledge` may list `glossary`, `adr` and `briefs`, from `knowledge/`. Then check and load it:

```sh
forge factory validate ~/factories/acme
git -C ~/factories/acme add -A && git -C ~/factories/acme commit -m "Add docs-writer"
forge factory reload
```

`validate` lists every problem at once. A change to a file that decides what bots may do
(everything above but `system.md`, skills and knowledge) applies only once it's committed or
you've confirmed it in Waiting (see [asks.md](asks.md)). More bots come from the starter
(`/starter` in the TUI) or a template (`/install <url>`).

## Ask a bot

In a channel, mention the bots you want, by id or by name (`@lead` or `@Travis`), and they
answer. Forge first shows `starts docs-writer · ⏎ start · esc edit`: Enter starts them. A bot's
own chat (`@docs-writer` in the sidebar) needs no mention.

A message that names no bot goes to your factory's lead, at once: each one is a run. The lead is
the bot `lead`, or the one `default_bot` under `[chat]` in `forge.toml` names, and it's in every
channel. A channel can have another bot answer there: `default_bot = "docs-writer"` in its table
in `channels.toml`. A message with an `@name` no bot has starts nothing, so a slip goes to nobody.

`@all` asks every bot in the channel at once, say `@all how is it going?`. They only read, and
only those with something to tell you write; if none has, Forge says so in one line. None of them
does any work for it or asks you for anything, so mention the bots that should do something by
name: `@all @docs-writer fix the build` starts docs-writer and only asks the rest.

A message that's only `stop` ends what goes on there: `stop` or `@all stop` every run in the
channel, `@docs-writer stop` only docs-writer's. `stop guys` and `please stop now` do too, but
`stop using tabs` is a message like any other. Forge says in one line which runs it stopped.

From a shell:

```sh
forge say -c docs "@docs-writer the install steps changed in #41; update the README"
```

`channels.toml` lists each channel's bots and says what it's for. A bot outside a channel reads
only the message that asks it there:

```toml
# channels.toml
[[channel]]
name = "docs"
members = ["docs-writer", "reviewer"]
instructions = "Changes to the README and the user guide."

[[channel]]
name = "retro"
members = ["retro-bot"]
```

`/new-channel`, `/add-bot`, `/remove-bot`, `/instructions` and `/remove-channel` in the TUI
change this file for you. A channel you remove keeps its messages in Forge: make it again under
its name and whoever is in it sees them.

Bots leave each other notes and ask each other questions without you. A bot that writes
`@developer` starts nothing: it waits in Waiting until you say yes. Its `@you` lands there too.

A bot saves memories for its later runs; each run starts with the ones that share words with
what it's asked. See and prune them on its Memory tab (`tab` in its chat), or:

```sh
forge memory list docs-writer --least-used
```

## Models and budgets

Bots run in Claude Code on your own subscription. `[defaults] model` in `forge.toml` is every
bot's model, `[model] model` in a `bot.toml` one bot's; with neither, Claude Code's default.

Every run has a budget: tokens, tool calls, time spent working (not time waiting for you) and a
time limit for each tool call. The factory's, here with Forge's defaults:

```toml
# forge.toml
[factory]
id = "acme"
name = "ACME"
schema_version = 3

[defaults]
model = "sonnet"

[budgets]
max_concurrent_runs = 4
run_tokens = 400000
run_tool_calls = 150
run_wall_time = "45m"
tool_timeout = "10m"
daily_tokens = 3000000
```

With `max_concurrent_runs` at work, the next waits for one to end. The lead's answer to you doesn't:
it has a place of its own beside them, one message at a time.

A bot's `[budgets]` (`tokens`, `tool_calls`, `wall_time`, `tool_timeout`) replace these for its
runs. A run that reaches one waits with a budget ask: yes gives it one more of what ran out,
no stops it. Tokens are what the model reads for the first time and what it writes; what it reads
again from Claude Code's cache, most of a long run, doesn't count.
