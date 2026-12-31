# 65. A finished card asks "done?" once nobody works on it any more

Date: 2026-12-30 · Status: accepted (the operator, card #243). Changes when the ask of ADR 46 comes, and
what it's about.

## Context

Forge asked "Is it done?" the moment a card's own run ended, also when that same run had just asked another bot
for a review. Then two asks about one card waited for Onur, and the first couldn't be answered well.

Of the 179 such asks in dogfood until 2026-12-30, 99 came within a minute of a request for work on the same card.
Of those 99 only 23 got a yes; 51 got a no, and 23 were replaced. Card #206 asked "done?" while reviewer worked on
it, and its own report said "#206 stays open". Card #216 asked with the report of run #787, though the same bot
had worked on it since and three newer runs had ended.

## Decision

1. The ask comes once the card is *quiet*: its work has ended by itself, no run about it goes on, waits, is queued
   or was interrupted, whichever bot's, and no request for work on it waits for your answer.
2. That the card is due is written in the transaction that ends its work, in a table of its own. It stays until
   you answer, or the card is in Done. Forge asks in that same transaction if the card is quiet then; else it looks
   as each run ends, as you refuse a request, and every few seconds.
3. Work that starts there takes the ask away, and the card stays due.
4. The ask is about every run on the card since your last no: the last words of the newest one that completed,
   whichever bot's and with its name (only if none completed, of one that didn't), the files they edited, and a
   warning if any of them had read content from outside. It's asked in the name of the card's own bot. An ask that
   comes again, for whatever reason, is made the same way and also says why.
5. No bot can hold the ask back. A bot's move of the card takes the open ask away and leaves the card due; only
   your own move of a card that asks you, or Done, ends it.
6. A card in Done is never asked about. If you put it there while its work comes in, and then that doesn't, the
   card says so and a notification tells you.
7. A move to Done, whoever's, answers for what was done only if the card's branch has nothing that Forge hasn't
   brought in. Otherwise the runs before it still count: once the card is back in Ready, the next ask is about
   them too, however often it was in Done between. A yes to a card whose workflow ends as a pull request answers
   for all that was done, as Forge never learns that this is in. If another workflow that opens none runs on that
   card later, the next ask leaves out the runs before that yes, their files and their warning, though a yes to it
   merges the whole branch: you were shown them when you said yes to the pull request.
8. The upgrade ends the asks that are open, as each is about one run alone. Their cards are due, so each comes
   back once its card is quiet.

## Reason

- **A fact in the store and not an event to catch.** What comes between the end of the work and the ask can fail,
  be stopped, lapse, or be cut off with forged. With a fact there's no end that has to remember to ask, so none can
  forget it.
- **All runs since your last no, not only the last one.** A yes covers what's on the branch, whoever put it there.
  A clean review after a tainted run doesn't make that work clean.
- **An interrupted run counts as work.** It's in Waiting already, to be resumed or cancelled, and either leads on
  to the ask.

## Consequences

- A question to another bot on a card that asks you takes the ask away until it's answered. Before, it stayed.
  Such a yes can't be given while that bot works.
- A run that waits long, for your limit or for you, keeps the ask back as long. `forge card move` to Done works at
  any time.
- A yes that came to nothing doesn't count as your answer to what was done: the warnings before it stay.
- If you merge a card's branch by hand, Forge doesn't know it. The next ask on that card then names runs whose
  work you have already: it says too much rather than too little.
- A card whose own work has only failed or been stopped since your last no still asks nothing: nothing of it is
  finished. Since 2026-12-31 (card #249) another bot's run that completed after that no makes the card due too,
  as it's what came of your no: the lead's on a card without a bot, or a run that a message there asked for.
  Before you've said no, after a yes, and in Backlog it doesn't: it may be an answer about work nobody began.
