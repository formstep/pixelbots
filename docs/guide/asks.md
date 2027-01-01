# Asks

## What a bot may do without asking

A bot does what its rules say `always`, never what one says `never`, and asks you about the
rest. Its rules are the `[permissions]` of its `bot.toml` (see [bots.md](bots.md)):

| Rule | What it covers | Left out |
|---|---|---|
| `commands` | a command: exact words, or the words it starts with and then `…` | ask |
| `files` | `read`, `write`, `delete` in the project's checkout | ask |
| `git` | `read`, `write`, `push`, and `hooks` (git hooks running) | ask; `hooks` never |
| `board` | `create_card`, `comment`, `move_card`, `edit_card`, `ready_card` and proposals (see [board-and-routines.md](board-and-routines.md#ask-a-bot-to-change-a-card)) | ask; `ready_card` and proposals never |
| `mcp` | an MCP server's tools (see [connections.md](connections.md)) | ask |
| `projects` | proposing a project or a change to one, and the boards of every project, when you ask for it yourself (see [connections.md](connections.md#projects)); only `ask` or left out | never |
| `bots` | proposing a new bot, or new instructions for one, when you ask for it yourself (see [bots.md](bots.md#let-the-lead-add-one)); only `ask` or left out | never |

Pixelbots reads every command itself and checks each part: in `cargo test && rm -rf build`, the
rule `cargo test …` allows the first part and `rm …` decides the second, so one `never` refuses
the whole line. Bots work in your checkout and nowhere else: never in `.git`, never outside
the project and never in Pixelbots’ own data. Their commands get `PATH`, `CI=1` and the variables
their `permissions.env` names from your login environment, never one that looks like a token.

## Answer an ask

A run that needs your answer waits (`waiting: permission`). Open Waiting in the Mac app's sidebar,
or open the card where it works. The ask shows the exact command or file, the bot's reason,
and the rule that a kept answer would write.

| Answer | What it does |
|---|---|
| once | allows this one call |
| this run | allows it until this run ends |
| this Mac | keeps the rule for this bot on your Mac only, in `local.toml` |
| the team | allows it for this run, and proposes the rule for the bot's `bot.toml` |
| deny | refuses it; the bot is told and goes on. You can write why, or what to do instead |
| edit command | changes the command first; the edit is checked again |

Use the menu beside the first answer for the other scopes. Your words with a no go to the bot,
and nowhere else. If Pixelbots’ background service goes away before it answers, your no may have
arrived or not; check the ask before trying again.

An ask to edit a card shows each field as it would be and as it is. An ask that starts work
shows the whole card and every bot it starts, on which card. If the card changes while the ask
waits, your yes changes nothing and the bot is told to look again.

An edited command can be allowed once or denied, not kept as a rule. A team answer leaves a
proposal in Waiting: accept it and Pixelbots writes the rule into `bot.toml`, uncommitted, for you
to commit; reject it and nothing changes. A run that read something from outside (a page on
the web, shell output you shared) can only be answered once or denied.

The same from a shell:

```sh
pixelbots approval list
pixelbots approval show 31
pixelbots approval resolve 31 run
pixelbots approval resolve 32 once --command "cargo test -p shop"
pixelbots approval resolve 33 deny --say "use edit_file"
```

With `--say`, or your words with a no in the app, the bot reads why you said no, or what to do instead, in place of being told only
that nothing ran: `The person said no: use edit_file`. The chat's line about your answer says it
too. It goes with a no only, and takes at most 4,000 characters; a secret in it is hidden.

## Answer a bot's question

A bot can ask you something it needs from you before it goes on, with up to four choices. Its run
waits until you answer. Choose an answer in the app, or write your own words in its field.
If the warning says that the run read content from outside, the question may come from that
content: don't answer with a secret. From a shell:

```sh
pixelbots approval show 34
pixelbots approval answer 34 --choice 2
pixelbots approval answer 34 "white, but only on the cart"
```

Your answer is at most 4,000 characters, a secret in it is hidden, and it allows the bot nothing: what
it may not do by its rules, it still asks for.

## Also asked

A card whose bot has finished asks too, whether it's done: see
[board-and-routines.md](board-and-routines.md#cards).

Whether a new factory's lead may read your code is asked once, by Pixelbots: see
[bots.md](bots.md#your-first-conversation).

A project the lead proposes, or a change to one, is an ask you accept or refuse: there's no rule to
keep. What you see is all that's made, so read a long one to its end before accepting it.
If it can't be made any more, it says why and you can only refuse it. See
[connections.md](connections.md#projects).

A bot the lead proposes, or new instructions for one, is answered in the same way. What the new bot
`may` do, what it `asks` before and what it `never` does are Pixelbots’ words, from the rules your yes
writes; what it `is told` is the lead's text. See [bots.md](bots.md#let-the-lead-add-one).

Asks survive a restart: a run waits for your answer however long it takes.

## `never` wins

A `never` refuses, whatever else says `always` and whatever you answer. Put limits for every
bot in `policies/`: a policy can only say `ask` or `never`, and with no `bots` it covers all of
them.

```toml
# policies/no-force-push.toml
description = "Nobody force-pushes, and deleting files always asks"
commands = [
  { rule = "git push --force …", mode = "never" },
  { rule = "git push -f …", mode = "never" },
]
files = { delete = "ask" }
board = { ready_card = "never" }
```

## Changes to the factory's files

Pixelbots uses a bot configuration, factory settings, policy, routine, workflow or MCP
file only in a version it trusts: the one in your last commit, one Pixelbots wrote for you, or one
you confirmed. Edit one by hand and it waits in Waiting as a trust ask; until you say yes, the
version before stays in force. Commit the change and run `pixelbots factory reload` instead, and
nothing asks, unless bots can commit there too: a factory folder inside a project, or in the
same repository as one. Then no commit is trusted by itself, and each change asks. A bot never
changes them without you.

## Undo a bot's git command

Before a bot runs a git command that can lose work (`reset --hard`, `checkout -- .`,
`branch -D`, `stash drop`, `rebase` and the like), Pixelbots saves a snapshot: every file in the
checkout, untracked ones too, and every branch and tag. Put one back:

```sh
pixelbots git snapshots
pixelbots git restore 7
```

`restore` first saves what's there now as another snapshot, so a restore can be undone the
same way. In the Mac app, `/put-back` opens the snapshots.

Some git commands lose what no snapshot can bring back, so bots can't run them at all:
`git clean -x` (it deletes ignored files such as `.env`), pruning fetches, `reflog expire`,
shallow fetches. Bots' git runs without hooks unless their `git` rule says `hooks = "always"`,
and with settings no repository can change.
