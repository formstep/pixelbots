# 51. The lead proposes bots, and chats with single bots go

Date: 2026-12-25 · Status: accepted (Onur, 2026-12-25). Built. Changes ADR 46, points 3 and 6. The
whole of it is in [docs/design/travis-first.md](../../../docs/design/travis-first.md). ADR 58
changes where old bot chats are read.

## Context

Onur, 2026-12-25: "I am leaning towards using the project concept from Claude. […] But I want the bots or
team of bots to work inside a project and let the Travis be like my main person that I will talk with to
set up projects and bots." Shown the design with both changes below, Onur chose it.

## Decision

1. There are three places to write: the lead's chat, a project, a card. A bot's page shows the bot. A
   message under it goes to the lead with the bot attached. `@qa` works in the lead's chat and in projects.
2. The lead proposes a new bot, or new instructions for one, and a person says yes to each. Forge writes
   the files, from exactly the text that was shown.
3. A proposed bot may do what one of the bots Forge ships may do, and nothing more. The lead can't change
   any bot's permissions.
4. What a project is about is its instructions: every bot that works in it is given them.
5. Bots stay one team in the factory, and a project picks its own from them.
6. The setup interview of each bot goes, with the forms that make and edit bots. A new factory has only
   the lead, who proposes the first bots.

## Consequences

- A bot can bring about another bot. That is code that limits bots: a test for each refusal, Onur's
  review, and never merged by itself.
- Nothing that a bot asks may come up on its page any more: a bot without a project asks in the lead's
  chat.
- Messages in old bot chats stay readable from the bot's page.
- 2026-12-26, with card #197 (ADR 58): the lead's chat is called the factory's, and the lead `lead`. A message
  under a bot's page goes there with that bot addressed, and it answers itself. Old bot chats are kept, and no
  page shows them.
- 2026-12-27, with card #132: nothing new is written in a bot's chat (point 1), and the setup interviews of
  point 6 are gone. What waited in such a chat is answered in the factory's.
- 2026-12-31, with card #131: points 2 and 3 are built, behind `bots = "ask"` in the lead's `bot.toml`
  (spec §8.1, §10.1). The bots Forge ships that a new one may do as much as don't include its lead, whose
  rules let it propose bots. A run that read something from outside proposes none.
- 2026-12-31, with card #134: point 6 is built. Forge asks once whether the lead may read your code
  (`read_code`, on the Mac only). A yes is kept for that bot, for reading files and Git's history, so it covers
  later projects too. Either answer starts the lead's first run, which can't propose; your reply starts the one
  that can.
