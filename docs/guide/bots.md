# Bots

## What your factory's folder holds

A factory is a folder like this. Forge makes `forge.toml`, the lead and the glossary, and the lead
proposes the other bots; you add the rest as you need it.

```text
forge.toml              the factory: its id, the default model, budgets
bots/<id>/bot.toml      one bot: its name, model, skills and rules
bots/<id>/system.md     what the bot is for, in your words
skills/<id>/SKILL.md    instructions a bot reads when the work fits them
knowledge/GLOSSARY.md   your words for things, which bots may be given
policies/*.toml         limits for every bot (see asks.md)
routines/*.toml         what starts bots without you typing
workflows/*.toml        steps a card or a routine runs through
mcp/servers.toml        MCP servers bots may use
```

It's yours to keep in Git and share with your team. Forge makes no repository of it, so make
one, once:

```sh
git init ~/factories/acme
git -C ~/factories/acme add -A && git -C ~/factories/acme commit -m "Start the factory"
```

Bots never change these files themselves: a bot proposes a skill change, a glossary term or
a decision, and it waits for you in Waiting as a diff to accept or reject. The lead proposes new bots
too.

## Your first conversation

A new factory has one bot, the lead, and opens in its chat. If you gave Forge a folder with code, Forge asks
there whether the lead may read it. A yes lets it read files and Git's history on this Mac without
asking, also in projects you make later, and nothing more; what it reads goes to Claude. After "not now" it
asks each time it needs to read.

Either way the lead then asks what you want help with. Tell it, and it proposes the first bots, and a project
if the work takes several cards. Nothing is made until you say yes.

If the lead can't start, the chat says why and what to do: Claude Code isn't installed, isn't logged in, or
your plan's limit is reached.

To take that yes back, stop Forge (`forge daemon stop`), delete the two `[[grants.lead]]` entries with
`action = "read"` and `op = "read"` from the factory's `local.toml` ([where that is](trouble.md)), and open
Forge again. The lead then asks each time.

## Let the lead add one

Type `/new-bot explain each release to our customers`, or just write it in the factory's chat. The
lead may ask you a question or two, then proposes the bot. The ask is in Waiting and shows its name
and job, what it may do, what it asks you before and what it never does, and all that it's told. Yes
makes it: Forge writes `bots/<id>/bot.toml` and `system.md` from what you just read, and it can work
at once. No makes nothing. Commit the new folder to share the bot with your team.

A bot made so may do as much as one of the bots Forge ships, but never as much as its lead. For more,
change the `[permissions]` in its `bot.toml` yourself: no bot can.

To have a bot work otherwise from now on, tell the lead: `tester should always test with an empty file`. It
proposes the new instructions, and you see the lines that go and come. Nothing else of the bot changes.
If you edited them while the ask waited, yes writes nothing and you're asked again with yours.

If the lead had read something from outside, it proposes no bot and no instructions. Ask it again in a
new message.

This takes a line in `bots/lead/bot.toml`, under `[permissions]`: `bots = "ask"`. A new factory's lead
has it. In a factory you already have, add it, commit it and run `forge factory reload`; or
save the file and say yes to it in Waiting. There's no `always`: you say yes to each.

## Rename one

Only you may change a bot's id, on the Mac with its factory. Use
`forge bot rename reviewer code-reviewer`, not a folder move or an edit to `bot.id`.
Its history, memories and permissions come along; [renaming a bot](renaming-bots.md)
says what to finish first and which references to check afterwards.

## Add a bot yourself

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

`knowledge` may list `glossary`, `adr` and `briefs`, from `knowledge/`: the bot is then told which
terms, decisions and specs fit what you ask. Every bot can look up all of them, the factory's skills
and what the other bots are told, whatever it lists. Then check and load it:

```sh
forge factory validate ~/factories/acme
git -C ~/factories/acme add -A && git -C ~/factories/acme commit -m "Add docs-writer"
forge factory reload
```

`validate` lists every problem at once. A change to a file that decides what bots may do
(everything above but `system.md`, skills and knowledge) applies only once it's committed or
you've confirmed it in Waiting (see [asks.md](asks.md)). More bots come from the lead,
or from a template (`/install <url>`).

## Delete a bot

On the Mac that has the factory, choose **Delete…** from the bot's sidebar row in the Mac app, or press **⌘⌫** while its page is open. From the shell:

```sh
forge bot delete docs-writer
```

Forge asks first. **This can't be undone.** The question names its folder, counts its memories and open cards, and lists the projects that go on without it. Cancel is the default in the app; Return deletes nothing. In the shell, only a yes deletes (`--yes` gives that yes in a script).

Its folder in the factory's repository goes, as a change that's yours to commit: Forge neither commits nor pushes it. Committed files are still in Git's history; changes you haven't committed are lost. Its memories go at once, those already let go too. If any remain, Forge's older backups of the whole factory go too, replaced by one without those memories.

What it said and did stays, with its name and face. Its open cards stay without an assignee and start nobody. Its name goes from projects' lists of bots, and what you always allowed it on this Mac is forgotten. A new bot with the same id gets none of its memories or those answers.

Forge refuses while the bot leads the factory: make another the lead first (`default_bot` under `[chat]` in `forge.toml`). A routine, workflow or policy that names it must be changed first. A run that's queued, at work or waiting must end, and an open ask must be answered. The refusal says which and what to do. A delete stops no work. No bot can delete one or propose its deletion, and neither can a paired phone or Mac.

Removing the folder by hand, or pulling a teammate's commit that removes it, works as before: the bot leaves the team, but this Mac's memories, grants, runs and card assignments stay. If its folder returns, it gets those memories and grants back. To erase them here, delete it through Forge here.

## Ask a bot

You talk to bots in the factory's chat, in a project's chat and on a card. In the factory's chat is
every bot; in a project's chat are its bots and the lead.

The Mac app's sidebar has the lead, bots and projects. Choose a project for Now, Done, Next and
Files; choose a bot for Now and its timeline. Only Chat has a prompt. Talk to a bot, Talk about
a project and Talk about this work open Chat with the right words begun, keeping your draft.
Settings holds knowledge, memory, routines and the team's controls.

Mention the bots you want, by id (`@tester`) or by the `name` in their `bot.toml`, and they answer.
The line over the prompt says whom your message starts; Enter sends it. Talk to a bot begins
its mention for you.

A message that names no bot goes to your factory's lead, at once: each one is a run. The lead is
the bot `lead`, or the one `default_bot` under `[chat]` in `forge.toml` names, and it's in every
project. Every factory has one: `forge factory init` makes it, and Forge refuses a factory without
one with the line that names it. A message with an `@name` no bot has starts nothing, so a slip goes to nobody.

`@all` asks every bot in the chat at once, say `@all how is it going?`. They only read, and
only those with something to tell you write; if none has, Forge says so in one line. None of them
does any work for it or asks you for anything, so mention the bots that should do something by
name: `@all @docs-writer fix the build` starts docs-writer and only asks the rest.

A message that's only `stop` ends what goes on there: `stop` or `@all stop` every run in the
chat, `@docs-writer stop` only docs-writer's. `stop guys` and `please stop now` do too, but
`stop using tabs` is a message like any other. Forge says in one line which runs it stopped.

From a shell:

```sh
forge say --in shop "@docs-writer the install steps changed in #41; update the README"
```

You say which bots are in a project, and what it's about, which every run in it is told. Neither
is in the factory's files, so nothing you pull changes them, and no bot can:

```sh
forge project new docs --bots docs-writer,code-reviewer --about "The README and the user guide." --folder shop
forge project change docs --bots docs-writer,code-reviewer,tester
forge project list
```

A bot that isn't in a project can still be asked there: tag it, and it reads the chat's newest 30
messages and answers. It doesn't join, so `@all` doesn't ask it. When another bot asks it there and
you say yes, it reads only that request.

A factory from before had channels in a file, `channels.toml`. Forge refuses a factory whose file
lists more than `all`, and says which commands make each channel a project before you delete the
file. The project made under a channel's name has its messages.

Bots leave each other notes and ask each other questions without you. A bot that writes
`@backend-developer` starts nothing: it waits in Waiting until you say yes. Its `@you` lands there too.

A bot saves memories for its later runs. What it learns in a project stays in that project: its runs
there start with those memories, the ones that share words with what it's asked first. For something
that holds everywhere, tell the bot yourself: `@docs-writer remember for every project: say which
commands you ran`. A card, a routine or a run that read something from outside can't save one for
every project. A memory from before Forge kept this says `project not known`, and a run gets it only if
it fits what's asked. Once it holds in a run, it's that project's.

Each memory has a score, from 0.3 to 0.9. At the end of its work a bot says which memories held and which were
wrong: that moves their scores, and those with the highest come first in later runs. One that nobody needs loses
a little each week its bot works in that project, and goes when its score runs out. Work that read something
from outside doesn't count for that. One for every project never goes just because its bot found it wrong: it
comes last, and fades if nobody needs it. When a bot learned the same
in two projects, and it held often enough in both, it becomes one memory for every project by itself.

Bots keep their memories up themselves. Tell one what's wrong or has changed, in the factory's chat:
`@docs-writer forget that the build needs Node 18`, or `@docs-writer why do you believe that?`. It finds
the memory you mean, in any project, and drops it, replaces it or says what it learned it from. By itself,
on a card or in a routine, it changes what it learned in that project, not what holds for every project or in
another one. It may drop one marked `!` from any project, unless that run read something from outside. What's
replaced or dropped can still be read for 30 days, and then its text is deleted. At 500 the one with the
lowest score makes room. A bot of a new factory or of a template, or one you say yes to when a bot proposes it, begins with
no memories, also if an earlier bot had its id: that one's are listed with what's gone. What you answered
"always on this Mac" for the earlier one is dropped as you make a factory; a template's preview
shows it, and the new bot has it too. The same goes for a bot that a template's update brings. If the folder
of a bot with that id is back and waits for your trust, nothing is added until you answer or move it away.
One marked `!` was saved after its bot read something from outside:
later runs are told its number and not its words.

You see everything a bot keeps and change none of it by hand. Open its Memory page in the app:
memories by project, what went lately, and why the bot believes each one. A memory names the
card it was learned on. From a shell, where you see the scores too:

```sh
forge memory list docs-writer
forge memory list docs-writer --gone
forge memory search docs-writer node version
```

A project's bots can also keep files for it, such as a list or a plan, that every bot working in
that project reads and writes without asking you. They're in no folder and not in Git: Forge keeps
them on your Mac, with their older versions. One marked `!` was written after its bot read
something from outside. Read them under `files` on the project's page, or from a shell, where you
can see an older version too:

```sh
forge file list docs
forge file show docs outline.md --version 2
```

## Models and budgets

Claude Code is the default provider. `[defaults] model` in `forge.toml` sets the shared model;
`[model] model` in `bot.toml` overrides it for one bot. With neither, Claude Code uses its default.

For this Mac alone, send `:model @code-reviewer codex gpt-6.3-astra` or
`:model @backend-developer claude sonnet` in chat. Use the bot's id, not its display name.
`:model @code-reviewer` shows its effective choice; `:model @code-reviewer default` restores
inheritance. Each bot has one optional local pin per factory, applied at start or resume only
when the explicit factory provider matches. Switching providers or restoring factory defaults
leaves other-provider pins inactive. These commands start no run and never change another
bot's choice. [The README](../../README.md#choosing-a-model) covers factory-wide selection.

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

`max_concurrent_runs` goes to every Mac with the factory. For this Mac alone, set "Working at once"
in the Mac app's Settings to a number from 1 to 6. It holds at once and in place of the one
in `forge.toml`, and a lower number stops nobody at work. Only you can set it, there: no bot, no phone
and no `forge` command does. To go back to the number in `forge.toml`, stop forged
(`forge daemon stop`), take `bots_at_once` out of the factory's `local.toml`
([where it is](trouble.md#where-forge-keeps-things)) and start it again (`forge daemon start`).

A bot's `[budgets]` (`tokens`, `tool_calls`, `wall_time`, `tool_timeout`) replace these for its
runs. A run that reaches one waits with a budget ask: yes gives it one more of what ran out,
no stops it. Tokens are what the model reads for the first time and what it writes; what it reads
again from Claude Code's cache, most of a long run, doesn't count.
