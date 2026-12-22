# Forge

Forge gives you a small team of AI bots that work on your code, and a terminal app to run the team
from. You write to them in a chat, the way you'd write to colleagues. They read the code, change
it, run the tests, look at each other's work, and come back to you when something is yours to
decide.

It runs on your own Mac, with your own Claude subscription. There's no Forge account and no Forge
server. The bots think with Claude, through Claude Code, so what they read goes to Anthropic, just
as it does when you use Claude Code yourself.

Forge isn't finished. [Where it stands](#where-it-stands) says what you can use today.

## What it's like

You open `forge` in your project and type:

```text
@developer the export button does nothing in Safari. Find out why and fix it.
```

Then you close the window and get on with your day. The developer bot reads the code, finds the
bug and changes it. Now it wants to run a command you haven't allowed before, so it stops and
waits. When you look in again, the top of the screen says `◆ 1 waiting`. You see the exact command,
the folder it would run in and why the bot wants it, and you answer: just this once, for this run,
always on this Mac, always for the whole team, or no. The bot carries on from where it was.

When it's done, it says in the chat what it changed. The change is in your checkout, for you to
read, keep or throw away. If you'd like a second opinion first, ask `@reviewer`.

## What you can use it for

- **Handing off a bug or a small feature**, from the chat or as a card on the board.
- **A second pair of eyes** on a commit, before anyone else sees it.
- **Questions about a codebase**, answered by a bot that has read it.
- **Tests you keep putting off**, and the documentation nobody updates.
- **Routine work that should start by itself**, such as a review of every pull request or a nightly
  check.
- **Taking a card from idea to reviewed change** in fixed steps, with your approval where you want
  it.

It's made for one person on one Mac. A team can share the same bots, but each person runs their
own Forge, with their own chats and board. It also stops when your Mac sleeps, and picks up what it
missed when it wakes.

## The ideas in it

**A factory** is your team, written down: a folder with your bots, what each may do, the channels
they talk in and what they know. It's kept apart from your code.

**A project** is the code they work on, in a checkout on your Mac. One factory can have several.

**A bot** is a colleague with one job. It has a name, instructions in plain words, the skills it
may use, its own memory, and rules for what it may do without asking. Forge comes with starters
such as a developer, a reviewer, a lead and a domain expert, who looks after the words
your project uses. Change them, or write your own.

**A channel** is a shared conversation, like in any chat app. `#all` is always there, with every
bot in it. Add more when a subject deserves its own place: `#reviews` with the reviewer and the
developer, say. Every bot in a channel can read along, but only the ones you name answer.
`@reviewer` asks one and `@all` asks everyone. Each bot also has a chat of its own, where you can
just type. If a bot calls in another bot to do some work, that waits for your yes.

**The board** holds cards, in five columns from Backlog to Done. Give a card to a bot and move it
to Ready, and the bot starts on it.

**A run** is one bot doing one piece of work. Every step is saved as it happens, so you can see
later what it did, and a crash or a restart doesn't lose it.

**An ask** is a run that waits for you. The bot's rules decide what needs one, and Forge enforces
those rules itself: nothing a bot says or reads can widen them. Everything that waits is in one
list, Waiting.

**Skills, knowledge and memory** are three ways a bot knows things. A skill is a how-to it reads
when the work fits. Knowledge is what the whole team shares, such as your glossary and the
decisions you've made. Memory is its own notes from earlier runs, and you can read and edit them.

**Automations and workflows** are for work that shouldn't need you to type. An automation starts a
bot on a commit, a pull request, a card or a schedule. A workflow takes a card through fixed steps
on a branch of its own: build it, test it, review it, wait for your OK.

## What the bots can do

- Read, search and edit files in your project.
- Run commands. Each one is taken apart and checked piece by piece, so `npm test && rm -rf .` isn't
  let through because `npm test` is.
- Use Git. Before a bot runs something that could lose work, Forge saves a snapshot you can go
  back to.
- Open your app in a browser, click through it and read what's on the page.
- Use the tools of MCP servers you connect, such as your issue tracker.
- Use an API key without ever seeing it. Keys stay in your Mac's Keychain, and Forge hands them
  only to the commands you named.
- Ask each other questions, leave each other notes, and suggest changes to their own skills. A
  suggestion is a diff you accept or reject.

## Why a terminal app

Because that's where the work already is. Your code, your tests and Git are a command away, and
you can run one without leaving the chat by starting a line with `!`.

It also suits how you'd use Forge, which is to look in on it and leave again. It opens at once, and
the keyboard does everything. Closing it stops nothing, since the bots run in a background service
called `forged`. Open it in two windows and both show the same thing. Most of it works as a plain
command too, so you can put it in a script.

## Why your team lives in Git

Your factory is a folder of plain text: TOML for settings, Markdown for words. Put it in a Git
repository and you get a lot for free.

- **It moves with you.** Clone it on another Mac, tell Forge where it is, and the same bots are
  there with the same rules.
- **You can share it.** A colleague who pulls the repository gets the new skill you wrote
  yesterday.
- **You can see what changed.** Who let the developer bot push, and when, is in the history, and
  you can undo it like any other commit.
- **It isn't locked in.** There's nothing to export. Skills are in the open Agent Skills format,
  so other coding agents can read them too.

Not everything goes there, and that's on purpose:

| In Git, shared | On your Mac only |
|---|---|
| bots and their instructions | chats |
| what each bot may do | runs and their steps |
| channels and who is in them | the bots' memories |
| skills, glossary, decisions | the board |
| automations and workflows | keys and passwords, in the Keychain |

Channels are in both: that `#reviews` exists is shared, and what's said in it is yours.

## Where it stands

Version 1.0 isn't out, and there's no download yet, so you build it yourself. Everything above is
built and tested. Tests can't reach two parts, tried by hand on one Mac instead: the real Keychain,
and Forge coming back by itself after a crash. Nobody has watched it start at a login yet.
Some of it rests on decisions made for 0.x only, so details may still change;
[PROGRESS.md](docs/PROGRESS.md) says which.

What 0.x is for: one person, on their own Mac, with their own projects. Bots chat, read, write
and run commands within the rules you set, from messages, cards and automations; they use a
browser, MCP servers and secrets you grant. Each step they took can be looked up, work a git command
of theirs would have lost can be brought back, and an upgrade keeps your data.

What it isn't for yet: running it for others or on their subscription, templates by people you
don't know, and leaving what matters to it unwatched.

What's missing:

- **Pull requests.** Forge follows yours and their checks, but doesn't open or merge them. A
  workflow stops just before.
- **Fixing production errors by itself**: noticing one, repairing it, and watching the fix after
  it's deployed. This is where Forge is headed.
- **A signed app to download**, that upgrades itself. A script builds, installs and upgrades it.
- **Other systems.** It runs on macOS only.

## Try it

You need a Mac, Rust, and [Claude Code](https://code.claude.com) signed in to your subscription.

```sh
scripts/install.sh                        # builds Forge and puts it in ~/.local/bin
export PATH="$HOME/.local/bin:$PATH"
claude                                    # once, to sign in to Claude Code
cd ~/code/shop                            # your project's folder
forge
```

The first time it opens, Forge asks which code the bots work on and where your factory goes: the
folder that says who your bots are and what they may do. Both are filled in, so `⏎` twice makes
it. (`forge factory init` and `forge project link` do the same from a script.) Then it offers to
read your project's folder and suggest bots that fit it.
Pick some, then say hello in `#all`. `/` lists everything you can do from there.

From then on, Forge starts when you log in. `forge daemon uninstall` ends that. To upgrade, pull
and run the script again; `scripts/install.sh --back` returns to the build you had
([more](docs/guide/installing.md)).

**Only looking?** Run this from the repository instead of the script. Forge then starts in the
background only, with a home of its own, and its bots give canned answers without calling Claude:

```sh
cargo build --release
export PATH="$PWD/target/release:$PATH" FORGE_HOME=/tmp/forge-look FORGE_NO_LAUNCHD=1
export FORGE_CLAUDE=$PWD/target/release/forge-fake-claude
```

The [user guide](docs/guide/README.md) goes on from here: writing a bot, what asks mean, the
board, automations, connections, and what to do when something goes wrong.

## Commands you'll use most

| | |
|---|---|
| `forge` | open the app |
| `forge say "@developer hi"` | write one message and print the answer |
| `forge approval list` | what waits for you |
| `forge runs` | what the bots are doing and have done |
| `forge card list` | the board |
| `forge git restore 3` | go back to snapshot 3 (`forge git snapshots` lists them) |
| `forge automation list` | what starts by itself on this Mac |
| `forge secret set STRIPE_TEST_KEY` | give a key to the bot's commands that may use it |
| `forge doctor` | what to fix in your setup |

`forge --help` lists the rest.

## Working on Forge

Forge is written in Rust. `crates/` holds the code, [docs/spec.md](docs/spec.md) says how it should
behave, and [docs/PROGRESS.md](docs/PROGRESS.md) is the list of what's left until 1.0. `forge-dev/`
is a factory like any other, and its bots build Forge.
Start with [AGENTS.md](AGENTS.md).
