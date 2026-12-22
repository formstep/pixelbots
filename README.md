# Forge

Forge is a terminal app for working with a small team of AI bots on your own code. You write to
them in a chat, like you would to colleagues. They read the code, change it, run the tests, review
each other's work, and ask you before they do anything you haven't allowed.

It runs on your Mac and uses your own Claude subscription, through Claude Code. There's no Forge
account and no Forge server. What the bots read does go to Anthropic, the same as when you use
Claude Code yourself.

It's version 0.x: good for daily use by one person on their own Mac, and not finished.
[Where it stands](#where-it-stands) has the details.

**On this page:** [what it's like](#what-its-like) · [getting started](#getting-started) ·
[tips](#tips) · [what bots can do](#what-bots-can-do) ·
[the words Forge uses](#the-words-forge-uses) · [commands](#commands-youll-use-most) ·
[where it stands](#where-it-stands)

## What it's like

You open `forge` in your project and type:

```text
@developer the export button does nothing in Safari. Find out why and fix it.
```

Then you close the window and do something else. The bot reads the code, finds the bug and fixes
it. To check the fix it wants to run the tests, which you haven't allowed yet, so it stops and
waits for you. Next time you look, the top of the screen says `◆ 1 waiting`:

```text
◆ developer wants to run a command it isn't allowed yet
$ npm test
in /Users/you/code/shop
reason: check the fix
runs as you on this Mac

  1  allow once
  2  allow for this run · recommended
  3  always allow `npm test …` for developer, on this Mac
  4  always allow, and share with the team · proposes developer's bot.toml
  n  deny
  e  edit the command first
```

You press `2` and it carries on from where it was. When it's done, it tells you what it changed.
The change is in your checkout, so you can read it, keep it or throw it away. If you'd like a second
opinion first, ask `@reviewer`.

## Getting started

### What you need

- A Mac.
- [Rust](https://rustup.rs), and Apple's command line tools (`xcode-select --install`). There's no
  download yet, so you build Forge yourself.
- [Claude Code](https://code.claude.com), signed in to your subscription. Run `claude` once if you
  haven't.

### 1. Install it

From a checkout of this repository:

```sh
scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"      # put this line in your ~/.zshrc too
forge doctor
```

The first build takes a few minutes. The script puts `forge` in `~/.local/bin` and sets up `forged`,
the background service that runs the bots, to start when you log in. `forge doctor` checks the setup
and tells you what to fix.

### 2. Open it in your project

```sh
cd ~/code/shop
forge
```

The first time, Forge asks two things: which code the bots work on, and where your *factory* goes.
The factory is a folder that says who your bots are and what they may do. Both answers are filled
in already, so press `⏎` twice.

### 3. Pick your bots

Forge asks if it may look at your project, and what you'd like help with. Then it suggests bots
that fit. `space` ticks one, `p` shows what it may do, and `⏎` adds the ones you ticked.

### 4. Ask for something

Start small, with something you can check at a glance:

```text
@developer how do I run the tests here? Run them and tell me what fails.
```

Forge shows `starts developer · ⏎ start`, so press `⏎` once more. When the bot asks to run the
tests, press `2` to allow it for this run.

In a channel, name the bot you want: in a new factory, a plain "hello" in `#all` gets no answer. In a
bot's own chat, listed on the left, you can just type.

That's all you need to begin. The [user guide](docs/guide/README.md) goes on from here.

### Just want to look around?

You can try Forge without Claude and without installing it. The bots then give canned answers, and
nothing starts at login:

```sh
cargo build --release
export PATH="$PWD/target/release:$PATH" FORGE_HOME=/tmp/forge-look FORGE_NO_LAUNCHD=1
export FORGE_CLAUDE=$PWD/target/release/forge-fake-claude
cd ~/code/shop && forge
```

When it asks where the factory goes, choose a folder you don't mind deleting. `forge daemon stop`
ends the background service afterwards.

## Tips

**Working with the bots**

- Commit or stash your own work before you ask for a change. A bot you ask in the chat works in
  your checkout, among the files you have open.
- Say how you'll know it's done: "`npm test` passes and the button works in Safari" gets you
  further than "fix the button".
- If you keep allowing the same safe command, such as your tests, answer `3` once. Forge remembers it
  for that bot on this Mac.
- Write `#41` in a message and the bot gets that card to read.
- For a longer back and forth, use the bot's own chat. You don't have to name it there, and `#all`
  stays readable.

**Getting around**

- `esc`, then the arrow keys, moves between screens, channels and bots. Start typing to write again.
- `/` lists every command, and `/help` explains the keys. `alt+⏎` starts a new line.
- `^c` stops the run you're looking at. `^q` closes the app, and the bots keep working.
- `/details` shows each step a bot took, with its commands and token counts.
- Start a line with `!` to run a command in your own shell. Bots don't see its output until you
  `/share` it.

**Keeping control**

- Runs that an automation or a workflow started send a macOS notification when they need you. It
  disappears after a few seconds, but the ask stays in Waiting and in `forge approval list`.
- Did a bot's Git command throw something away? `forge git snapshots` lists what Forge saved just
  before, and `forge git restore 3` brings number 3 back.
- When you edit a bot's rules by hand, Forge keeps using the old ones until you agree to the change.
  `forge factory reload` shows what's waiting for your yes.
- Every run has a token budget, and asks you when it's used up. To spend less, give a bot a smaller
  model: put `model = "sonnet"` under `[model]` in its `bot.toml`.
- Keep your factory folder in Git. Then you can see who changed a rule, undo it, or share your bots.

**When something's off**, run `forge doctor` first, then look in
[When something goes wrong](docs/guide/trouble.md).

## What bots can do

- Read, search and edit files in your project.
- Run commands. Forge checks every part of a command line, so allowing `npm test` doesn't let
  `npm test && rm -rf .` through.
- Use Git, with a snapshot saved before anything that could lose work.
- Open your app in Google Chrome, click through it and read the page.
- Use tools from MCP servers you connect, such as your issue tracker.
- Use an API key without seeing it. Keys stay in your Mac's Keychain, and only the commands you
  named get them.
- Ask each other questions and leave each other notes. One bot can't put another to work without
  your yes.

Use them to hand off a bug or a small feature, to get a commit reviewed before anyone else sees it,
to ask how some old code works, or to write the tests and docs you keep putting off.

They can also start by themselves. An **automation** starts a bot on a commit, a pull request, a
card or a schedule. A **workflow** takes a card through fixed steps on its own branch: build it, test it,
review it, wait for your OK. The guide shows
[how to write both](docs/guide/board-and-automations.md).

## The words Forge uses

| Word | What it means |
|---|---|
| **factory** | the folder with your bots, their rules and what they know, kept apart from your code |
| **project** | the code they work on, in a checkout on your Mac; a factory can have several |
| **bot** | a colleague with one job, its own instructions, skills and rules |
| **channel** | a shared chat; every bot in it can read along, and the ones you name answer |
| **board** | cards in five columns, from Backlog to Done; a bot's card starts it when you move it to Ready |
| **run** | one bot doing one piece of work, saved step by step, so a crash doesn't lose it |
| **ask** | a run waiting for your answer; they're all listed in Waiting |
| **skill** | a how-to a bot reads when the work calls for it |
| **knowledge** | what the whole team shares, such as your glossary and past decisions |
| **memory** | a bot's own notes from earlier runs, which you can read and edit |

Forge comes with starter bots, including a developer, a reviewer, a lead who turns requests into
cards, and a domain expert who looks after your glossary. Change them, or
[write your own](docs/guide/bots.md).

### What's shared and what stays with you

A factory is plain text, TOML and Markdown, so it fits in a Git repository. Clone it on another Mac
and you have the same bots with the same rules. The rest stays on your Mac:

| In the factory, for Git | On your Mac only |
|---|---|
| bots and their instructions | chats |
| what each bot may do | runs and their steps |
| channels and who is in them | the bots' memories |
| skills, glossary, decisions | the board |
| automations and workflows | keys and passwords, in the Keychain |

A team can share one factory, but each person runs their own Forge.

## Commands you'll use most

Most of what the app does also works as a plain command, so you can use it in a script.

| | |
|---|---|
| `forge` | open the app |
| `forge say "@developer hi"` | write one message and print the answer |
| `forge approval list` | what's waiting for you |
| `forge runs` | what the bots are doing and have done |
| `forge card list` | the board |
| `forge project link shop ~/code/shop` | add another project |
| `forge project default shop` | choose where new work goes |
| `forge git snapshots` | what you can bring back |
| `forge automation list` | what starts by itself on this Mac |
| `forge secret set STRIPE_TEST_KEY` | store a key for the commands you gave it to |
| `forge factory reload` | load your factory's files again after an edit |
| `forge doctor` | check your setup |

`forge --help` lists the rest.

To upgrade, pull and run `scripts/install.sh` again. `scripts/install.sh --back` returns to the
build you had, and `forge daemon uninstall` stops Forge from starting at login.
[Installing, upgrading and going back](docs/guide/installing.md) has the details.

## Where it stands

Everything above is built and tested. Automated tests can't reach the real Keychain, or
Forge coming back by itself after a crash, so those were tried by hand on one Mac. Nobody has
watched it start at a login yet. Some details may still change before 1.0;
[PROGRESS.md](docs/PROGRESS.md) says which.

Don't use it yet to run bots for other people, to install templates from people you don't know, or
to leave bots alone with something that matters. It stops while your Mac sleeps and catches up when
it wakes.

Still missing:

- **Opening and merging pull requests.** Forge follows yours and their checks. A workflow stops
  just before opening one.
- **Fixing production errors by itself**: noticing one, repairing it and watching the fix after it's
  deployed. That's where Forge is headed.
- **A signed app to download** that upgrades itself.
- **Removing a project or a factory** once you've added it.
- **Anything other than macOS.**

## Working on Forge

Forge is written in Rust. The code is in `crates/`, [docs/spec.md](docs/spec.md) says how it should
behave, and [docs/PROGRESS.md](docs/PROGRESS.md) lists what's left until 1.0. `forge-dev/` is a
factory like any other, and its bots help build Forge. Start with [AGENTS.md](AGENTS.md).
