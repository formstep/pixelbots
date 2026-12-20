# 29. Bots keep the board; you read it, search it and archive

Date: 2026-12-20 · Status: proposed; Onur's to accept

## Context

On the same voice call as ADR 28 Onur asked whether a person needs to move cards and mark them
done at all: the bots should own the board, you ask a bot (product-owner) for a change, and
what stays yours is keeping the board readable. He also asked for a way to keep Done from
growing without end, with a key that archives a card by hand.

This turns around what the spec says now:

- §10.1: "moving it on is yours"; a bot makes cards in Backlog only, and "can't move, assign or
  edit a card".
- §7.5: a card in Ready starts a run under *your* confirmation, "moving the card is it", and
  bots can never create an authorization. §9.3: "only you can move a card to Ready, so bots
  can't start workflows for each other". The exception it names is product-owner's cards made
  from your own request.
- The database has no archived state, and Done shows every card.

So "you can't move cards" alone would leave nothing able to start most work, and "bots may move
cards to Ready" alone would let bots start each other without you.

## Decision

- **Bots may move and edit cards on their run's board, except into Ready.** Forge already moves
  a card to In progress when its run starts. A bot that finishes a card moves it to Review or
  Done; the card's activity says which bot and which run did it.
- **Starting work stays yours, and gets one key.** A card shows `⏎ start`; pressing it is the
  confirmation that moving to Ready is today. A bot's request to start a card waits in
  **◆ waiting**, as a bot's `@bot` does.
- **The keys that move, assign and edit leave the board's footer** and show with its details on
  (`v`), so a mistake by a bot can still be put right. Commands (`/move`, `/assign`) stay.
- **Archive:** a key on a card in Done takes it off the board. An archived card is kept, is
  found by search and can be brought back. Done shows the newest 10 and says how many more
  there are.

## Consequences

- A bot that moves a card into Done may start other work: a card blocked by it starts, under
  the confirmation you gave when you put that one in Ready, and so does a retro (ADR 25). This
  is the part to think about before accepting.
- It needs `forge-proto` calls (archive, a bot's move), a store migration and a change to what
  bots may do (spec §22.2). Bots don't build those parts; they need Onur's review.
- Spec §7.5, §9.3, §10.1 and §17.2 change.

## To settle

1. May a bot move a card to **Done**, or only to Review, with Done being yours (*recommended*
   until the bots have a record, since Done starts what waits for the card)?
2. Do cards in Done also archive themselves after a time? The call's voice assistant suggested
   7 days; Onur didn't answer. *Recommended:* no, the newest-10 fold is enough to start with.
3. The archive key. `a` adds a card and `e` edits one. *Recommended:* `d`, which the spec's key
   table has as "delete (confirms)" and which the board doesn't use.
