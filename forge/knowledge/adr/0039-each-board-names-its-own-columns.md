# 39. Each board names its own columns, and a column says what it acts as

Archive note (card #255): the terminal drawings named below are preserved at commit `5316268a`.
List them with `git ls-tree 5316268a:docs/design/board-columns`. The decision's text is unchanged.

Date: 2026-12-24 · Status: accepted (Onur, 2026-12-24), both points under "Settled" as
recommended. Onur asked for columns per project and chose a project's own set over new names for
the five. Replaces ADR 5's fixed columns.

## Context

Every board has the same five columns: backlog · ready · in progress · review · done (ADR 5). They
fit building software. In Birddog, a factory that finds customers, each board has to explain them:
"Review" there means "sent, waiting for an answer", and how a card was closed is a label.

A column is also a trigger. A card that comes into Ready starts its bot, and only the person, or a
bot on their own request, may put one there. A card that reaches Done starts what waited for it.
So what a column is called and what it does have to come apart before a board can name its own.

## Decision

**A board lists its columns in `boards.toml`**, beside `channels.toml`, left to right:

```toml
[[board]]
project = "prospects"          # left out: the factory's own board
columns = [
  { name = "Found",    as = "backlog" },
  { name = "Draft it", as = "ready" },
  { name = "To send",  as = "in_progress" },
  { name = "Customer", as = "done" },
  { name = "Declined", as = "done", id = "closed" },
]
```

1. **`as` is one of today's five, and every rule reads only that**: who may put a card there, what
   starts, what is released, which permission a bot's move needs. A name decides nothing.
2. **A board that isn't listed keeps the five.** Nothing changes for a factory without the file.
3. **What a board must have:** one or more columns as `backlog`, `in_progress` and `done`, exactly
   one as `ready`, and `review` only if it wants one; at most 5 (Onur, 2026-12-24; 8 when this was
   accepted), so they all show from 120 cells. Names have at most 16 characters. Forge
   itself writes to three of them: a bot's new card goes to the first `backlog` column, and a card
   whose bot starts goes to the first `in_progress` one.
4. **A column's `id` is its name as a slug unless given.** Renaming a column and keeping its `id`
   keeps its cards. An `id` that is one of the five words must have that `as`.
5. **A card whose column is gone shows in the first column with the same `as`** (for `review` with
   none left, the first `in_progress` one). A card from before the file counts as in the column whose
   `id` is its word, if there's one. Giving a column another `as` counts as taking it away,
   so a change to the file never puts a card in `ready`, starts one or releases one. The card isn't
   rewritten: put the column back and it returns.
6. **The file is guarded** as `channels.toml` is (spec §8.6): a change made any way but a commit or
   a Forge form waits for the person's yes. A bot can only propose one, and not in a run that read
   outside content (ADR 38).
7. **Automations** name a column by its `id`, and then name its project too. One of the five words
   means every column with that `as`, and fires when a card comes there from another `as`: moving
   from Customer to Declined isn't reaching Done again. `column = "ready"` works as it does now.
8. **`move_card` takes the ids of its run's board.** An unknown one is refused before anything is
   asked, with the board's columns named.
9. **The screen** shows as many columns as fit at 24 cells each (all five from 120, as now), and `‹`
   and `›` say there are more. Under a column's name stands what coming into it starts:
   `starts its bot`, or the bot of an automation that is on, `starts writer`.

Mockups: [docs/design/board-columns](../../../docs/design/board-columns/).

## Consequences

- `cards.column_key` stays and holds the `as`, so the rules, their queries and every stored card
  stay as they are. A migration adds a nullable column for the `id`.
- The protocol's version goes up: a board comes with its columns, a card with its column's `id`,
  and `board.list` counts cards by column instead of in five named fields.
- `is_guarded` gets `boards.toml`, and `check_change`, `arrives` and `finishes` get tests with two
  columns of one `as`. This is code that decides what bots may do: a test for every case it
  refuses, Onur's review, no auto-merge (AGENTS.md).
- A card in `ready` with no bot says `assign a bot to start it`, which is wrong where an automation
  starts one. With the column saying `starts writer`, the card says nothing.
- Spec §8.6, §9.1, §10.1, §17.2 and Appendix A change, and the glossary's Board and Ready.

## Order of work

1. This ADR and the spec.
2. `boards.toml`: loading, its refusals, the guard.
3. The store, the protocol and `move_card`, then automations.
4. The board screen.
5. Birddog's four boards. Until lead can propose a change to the file, Onur writes it in his editor.

## Settled

1. **Does Declined release the cards that wait for it?** Yes: one rule for all of `done`. No Birddog
   card waits for another.
2. **Should a column show the automation it starts?** Yes. It's the only new thing on the screen,
   and with columns of your own a name no longer tells you.
