# 46. Channels become projects, and a card's work stays on the card

Date: 2026-12-25 · Status: accepted (Onur, 2026-12-25). Replaces ADR 35, points 1 to 6; its points 7 to
10 (one bot on several cards, each in its own copy of the repository) stand. The whole of it is in
[docs/design/projects.md](../../../docs/design/projects.md).

## Context

Onur asked on 2026-12-25: "Maybe we should get rid of direct messages to bots and only use channel's?
Maybe progress should come back to the channel and Travis should automatically report on the fly?
Maybe we should rename channel to "project" and make each project have a chat, bots, board on it's
own?" And on the code: "If possible make the code simpler and we will migrate birddog etc later".

What the dogfood showed on 2026-12-24: bot chats held 1,909 messages from bots and Forge and 17 from
Onur, since a card's run talks in its bot's chat. A card's run wrote up to 47 messages, so ADR 35's
second point, those runs talking in the channel, would have brought back the flood that `@all` caused.
Channels, boards and linked projects are three things in three files that people keep in step by
giving them one name.

## Decision

1. **A project is one thing:** a name, what it's about, its bots, a folder, its board's columns. It takes
   the place of every channel but `#all`, of `boards.toml` and of the linked projects. Several may work
   in one folder. One of them is the main one.
2. **It's kept in the database.** It's activity, as the board and the chats are.
3. **There are four places to write:** `#all`, a project, a card and a bot's page. An answer comes where
   the question was asked. Nobody lists bot chats any more.
4. **A card's run talks on the card,** whoever started it, and reads all that's said there. Comments are
   messages on the card.
5. **Forge writes one line a card in the project:** finished, done, failed, stopped or can't start. "Done"
   is only ever a person's word: Forge knows that a run ended, not that the work is good. So a finished
   card asks, in Waiting.
6. **The lead answers what names no bot, in every place but a bot's page and a card at work.** Unasked it
   writes once: when a project's last open card is done. It proposes projects, and a person says yes to
   each. What it may do hangs on rules in its `bot.toml`, not on its id.
7. **Until cards have copies of their own, a plan runs one card at a time in a folder.**

## Consequences

- Turns around the decision of 2026-12-16 that a card started from the board talks in its bot's chat.
- ADR 39's columns move from `boards.toml` into the project; ADR 25's retro answers on its card; ADR 38's
  comment key goes, since you write on the card; ADR 45's stop in a chat leaves cards at work alone and
  names them.
- Older factories aren't kept working by themselves. Forge refuses their `channels.toml` and
  `boards.toml` and names the command that makes each project.
- A pulled file can no longer put a bot into a chat, or change what a column starts.
- A teammate who clones the factory doesn't get its projects.
- The steps that change `forge-proto`, the database or what bots may do wait for Onur's review.
