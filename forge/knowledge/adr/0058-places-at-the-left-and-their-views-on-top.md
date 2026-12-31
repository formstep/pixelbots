# 58. Places stand at the left, and their views on top

Archive note (card #255): the terminal drawings named below are preserved at commit `5316268a`.
Read one with `git show 5316268a:docs/design/sidebar-screens.md`. The decision's text is unchanged.

Date: 2026-12-26 · Status: accepted (Onur, 2026-12-26). Built with card #196, but for a bot's
`instructions`, `permissions` and `skills` (point 3), and the iPhone (point 9). Changes ADR 50, point 1; ADR 53,
points 1, 2 and 5; ADR 54, points 1 to 5. ADR 68 changes points 1 and 4: knowledge and the settings are views
of the factory, which stands under what waits.

## Context

Onur, 2026-12-26, asked for a left sidebar with the projects, the bots, the factory and the settings, and
over the page a header for what is selected: chat, board. A selected bot shows what it's working on. And: "I
want to get rid of Travis." Asked whether the lead should go too, Onur kept it as a bot like the others, named
`lead`.

Nine drawings were made with Onur that day, and accepted as they stand
([docs/design/sidebar](../../../docs/design/sidebar/README.md)).

## Decision

1. The row of tabs goes. The places stand at the left: what waits, the projects, the bots, knowledge, the
   factory, the settings. Over the page stand the views of the place that's lit.
2. A project has `board`, `chat`, `files` and `about`. It opens on its board.
3. A bot has `work`, `instructions`, `permissions`, `skills` and `memory`. `work` shows its cards in every
   project. The list of bots is always the whole team (ADR 52).
4. The factory has `chat`, `activity` and `used`. Its chat is what was the lead's chat, and the lead answers
   there what belongs to no project. `activity` holds what needs a look, what goes on, what was done lately,
   routines, connections, runs and the log.
5. What waits is a place of its own again. Each ask stands there whole and is answered there. It can still be
   answered where it arose, and it's still Forge's words, never the lead's (ADR 53, points 3 and 4).
6. A message written on a bot's page goes to the factory's chat with that bot addressed, and the answer stands
   there. Chats with single bots don't come back (ADR 51).
7. The sidebar shows from 110 columns. Under that it's hidden, and `esc` opens it.
8. The lead is shown as `lead`, like every other bot by its id.
9. The iPhone has three tabs: what waits, the projects, the bots.

## Consequences

- Any place is one list away, and moving through it shows each page at once. Before, a bot had no page in the
  terminal and a project was two steps in.
- The page loses 30 columns. At 164 a long card title wraps onto a second row, and at 120 three columns of
  cards show instead of five.
- The page of all projects goes. Which of them ask you, the sidebar says.
- `◆ N waiting` is in the header only where the sidebar is hidden.
- Older chats with single bots are kept, but no page shows them any more. ADR 51 had them readable from the
  bot's page.
- Every page, size and key is in
  [docs/design/sidebar-screens.md](../../../docs/design/sidebar-screens.md). It also names what it replaces in
  terminal-after-review-screens.md and travis-first.md.
