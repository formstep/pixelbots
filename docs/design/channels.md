# Channels: what they're for, and what comes next

Status: a record. Channels became projects ([ADR 46](../../forge/knowledge/adr/0046-channels-become-projects-and-a-cards-work-stays-on-the-card.md),
[projects.md](projects.md)), so what's below about `channels.toml` and its commands is gone, and
nothing here is to be built as it's written.

## What a channel is

Work lives on cards and in each bot's own chat. A channel that is only a chat room adds
little to that. A channel earns its place by being three things:

1. **A purpose.** A short text says what belongs there, and the bots in it read that text
   whenever they answer there.
2. **A trust boundary.** A channel can be the one place where text from outside arrives, with
   a limit on what any run started there may do.
3. **An audience.** `channels.toml` already decides which bots read a channel (§6.2).

Conversation, context and incoming messages belong in channels. Work stays on cards.

## Ranked: what to build, in this order

| # | Feature | State | Cost | Needs from the spec |
|---|---|---|---|---|
| 1 | Purpose (channel instructions), editing bots | built on this branch | done | §4.3, §6.1, §6.4 (written, to accept) |
| 2 | `@you` and a personal handle | being built on main | small | §6.2, §13, §17.2 |
| 3 | Rituals: an automation that posts into a channel | proposal | small once automations exist (M2) | §9.1 |
| 4 | Inbox: `forge post` from this Mac | proposal | medium | §6.1, §6.2, §14 (protocol), §16.1 |
| 5 | A tool limit per channel | proposal | medium, trust code | §4.3, §8, §16.1 |
| 6 | From talk to work: a card from a message | proposal | small | §6.4, §10.1 |
| 7 | Pull-based sources (MCP) feeding a channel | proposal | with M3 | §11, §9.1 |
| 8 | Cost: a budget per channel, a rolling summary | proposal | medium | §7.3, §6.2 |
| 9 | Housekeeping: archive, mute, rename | proposal | small | §4.3, §6.1 |

4 and 5 go together: an inbox without the tool limit shouldn't ship.

## 1. Purpose (built)

Each channel may carry `instructions` in `channels.toml`: one paragraph of plain text, 500
characters at most, no line breaks or control characters.

```toml
[[channel]]
name = "friday-wins"
members = ["developer", "qa", "reviewer"]
default_bot = "developer"
instructions = "Each bot reports what it finished this week: three lines, no plans."
```

- Set when the channel is made (`/new-channel friday-wins developer qa : Each bot reports…`)
  or later in the open channel (`/instructions <text>`, `/instructions clear`).
- Shown under the channel's name, two lines at most.
- Given to a bot that answers in a channel it's in, in its system prompt, inside a
  `<channel-instructions>` fence it can't close, with the sentence that this changes none of
  its rules or permissions. A bot asked there without being a member doesn't get it; nor
  does a card's run.
- `/add-bot <bots…>` and `/remove-bot <bots…>` change the open channel's bots. A channel
  keeps at least one, and `#all` keeps every bot; when the default bot leaves, the first one
  left becomes the default.
- Every write goes through `rpc::channels::change`, so it's refused while an edit made
  outside Pixelbots waits for trust, and Pixelbots’ own write is trusted as yours. Instructions
  written by hand into `channels.toml` wait for your trust like any other change to it: no
  bot is told them before you answer.
- A bot's session can't call `channel.update`, as it can't call `channel.create`.

Instructions are trusted as **factory** text (§16.1): you wrote them or trusted them. They
are context, not permission, and they schedule nothing: "once a week" in the text makes no
bot speak on Friday. That is a ritual (below).

## 2. Talking to a person: `@you` and handles (being built on main)

`@onur` was only an example. How bots address the person:

- **`@you` always works.** Any bot can write it, in any factory, and it means the person at
  this Mac.
- **A personal handle** is asked once, at first launch (the welcome), pre-filled from
  `git config user.name` or the macOS account's full name, as a slug (`onur`).
- **It's kept per Mac**, in the daemon's own config beside `local.toml`'s personal grants,
  never in the factory repo. A factory is shared through git, so each teammate has their
  own handle on their own Mac. Bots are told the handles as the factory's people.
- **A mention of a person goes to that person's Waiting, with a notification. It never
  starts a run.** It is an ask for attention, not a command.
- Suggested, to check against what main builds: a handle may not be a bot's id, `you`,
  `all` or `forge`, and a bot can't be named like one.

The daemon side, the protocol and the CLI are being built on main; the TUI's first-launch
prompt follows. This branch leaves person mentions unrendered on purpose.

Open point for the spec: with one person per Mac in 1.0, `@you` and the handle mean the
same. The handle matters when history is read by a teammate's bots later (out of scope for
1.0, §2) and so that a bot's text reads naturally ("@onur, the release is ready").

## 3. Rituals

"Every Friday each bot reports its wins" is a schedule, a channel and a prompt. Automations
(§9.1) already have the schedule and the bot. What they need is a target:

```toml
[automation]
name = "friday-wins"

[trigger]
on = "schedule"
cron = "0 16 * * 5"

[run]
bots = ["developer", "qa", "reviewer"]
channel = "friday-wins"
prompt = "Report your wins of this week."
```

Each bot's run starts in that channel, so it reads the channel's instructions and its reply
lands there. Nothing new in channels; one field in automations (`channel`, and `bots` as a
list). It counts against the automation's budget (§7.3). The channel's instructions say the
format once, so the prompt stays short.

## 4. Inbox: posting into a channel from outside

A channel can be fed from outside Pixelbots: a support mailbox into `#support`, an error tracker
into `#incidents`, a script's output.

### What arrives is untrusted

- A message posted from outside carries the trust label **external** (§16.1) and an origin
  (`source: "support-mail"`), shown in chat as its author: `support-mail · external`, in the
  muted style Pixelbots’ notices use, never as "you".
- **It starts no run.** Not through the channel's default bot, and not through an `@bot` in
  its text: mentions found in it go to Waiting, as §6.2 and §16.1 already say. You start
  the run from Waiting, or an automation with `on = "channel_message"` does (that trigger is
  a rule you committed, so the start has a reason on record).
- A bot that reads it gets it fenced as untrusted, like a card's description written by a
  bot (`context::card_task`), and its run is **tainted**: it can't widen a permission, send
  anything outside without asking, or start another bot (§16.1).
- Terminal safety (§16.8) applies as to any message: control characters never reach the
  screen.
- Size and rate are capped per source (say 64 KiB a message, 60 an hour), with the rest
  refused and counted in one Pixelbots notice, so a mail loop can't fill the store or spend
  tokens.

### How it gets in, and who may

In order of what to build:

1. **`forge post <channel> [--as <source>] < file`** on this Mac. It talks to the daemon's
   Unix socket, which only your account can open (§16.7). The question is what it's trusted
   as. Proposal: text typed at a terminal by you (`pixelbots say`) stays **you**; `forge post`
   reading a pipe or a file is **external** unless `--mine` is given, because scripts pipe
   things you haven't read. Bots can't run it: it isn't a tool, and a bot's session token is
   refused `channel.post` already (tested).
2. **Pull-based sources.** An MCP server Pixelbots runs (M3), polled by an automation like ops's
   error source (§9.4). The source is named in the factory repo, its credentials are in the
   Keychain (§16.2), and what it returns is external by definition. A mailbox is one of
   these: Pixelbots reads the mail; nothing outside reaches into Pixelbots.
3. **No internet-facing webhook in 1.0.** A listening port on a Mac is a large attack
   surface: authentication, TLS, replay, flooding, and a NAT that mostly makes it useless.
   If it comes later it's a relay Pixelbots pulls from, so item 2 again.

Authentication, then: the local socket's owner check for `forge post`, and for pulled
sources the credentials Pixelbots itself holds for the service. Nothing that posts in holds a
credential *to Pixelbots*. If per-source tokens are ever wanted (a script running as another
user), they'd be like a bot's session token: scoped to one method and one channel, stored
hashed, revocable with `/sources`, and never able to post as you.

## 5. A tool limit per channel

The strongest reason for an inbox channel to exist. A run started in a channel gets the
intersection of its bot's permissions and the channel's limit:

```toml
[[channel]]
name = "support"
members = ["lead"]
instructions = "Customer mail. Answer nothing; file a card for what needs work."
limit = ["read", "board"]     # no file writes, no commands, no git, no mail out
```

An email with hidden instructions can then reach, at most, reading files and filing a card
in Backlog (which starts nothing: only you put a card in Ready, §10.1). The developer bot's
file writes and commands aren't reachable from `#support` whatever it's told.

- A limit only narrows. It never grants.
- It applies whatever the bot's own rules and your personal grants say, and "always" answers
  given in a limited channel don't lift it.
- It's part of the run's config snapshot, so a later edit doesn't loosen a run in flight.
- `channels.toml` is trust-guarded already, so a limit removed outside Pixelbots waits for you.
- Removing or loosening a limit through Pixelbots asks for confirmation, in words.

This changes permission code (never auto-merged): one more input to the decision, with a
test for each tool class it refuses.

## Smaller ones

- **From talk to work.** `/new-card` on a message (or `c` on it while navigating) makes a
  card whose description quotes the message and links back to it. The card holds the
  discussion from then on (its comments), so channels need no threads. A card made from an
  external message keeps its description marked untrusted, as bot-written ones are.
- **Cost.** A daily token budget per channel, checked like a run budget (§7.3), mostly for
  inbox channels. And bots read a rolling summary plus the latest messages rather than the
  whole history: the summary is written by Pixelbots’ own model call when the history passes
  a size, stored per channel, marked tainted if anything in it was external.
- **Housekeeping.** `archived = true` hides a channel from the sidebar and refuses new
  posts, keeping its history; mute (per Mac, not in the repo) stops its notifications;
  rename keeps the messages (they're keyed by name today, so this needs a channel id).
- **Unread marks** in the sidebar for channels with messages since you last opened them.
- **Not proposed:** threads (cards do it), reactions, private channels between people
  (one person per Mac in 1.0), channel-specific models.

## Needs you

Decisions for Onur. Nothing below is built unless it says so.

1. **Accept or reword the spec text for instructions and changing bots** (built): §4.3
   (`instructions`), §6.1 (what they are, who gets them, `/instructions`, `/add-bot`,
   `/remove-bot`), §6.4 (the command list). Protocol, additive: `channel.update`,
   `instructions` on `ChannelInfo` and `ChannelCreateParams`.
2. **Should instructions written outside Pixelbots be shown differently** once trusted? Today
   they're factory text like any other after you trust the file.
3. **`@you` and handles**: approved and being built on main. Spec: §6.2 (a mention of a
   person goes to Waiting, never starts a run), §13 (first launch asks the handle).
4. **Inbox** (§6.1, §6.2, §16.1; protocol: `source` and `trust` on `channel.post` for
   clients, or a separate `channel.deliver`): is `forge post` external by default? Do
   external messages need an automation to start a run, or may a channel opt in to its
   default bot answering them (I'd say no)?
5. **Tool limit per channel** (§4.3, §8, §16.1): trust code. Which classes: `read`, `write`,
   `commands`, `git`, `board`, `mail`, `mcp:<server>`?
6. **Rituals** (§9.1): `channel` and several `bots` on an automation's run.
7. **No webhook in 1.0**: confirm.
8. **Budgets per channel and the rolling summary** (§7.3, §6.2): wanted for 1.0 or later?
