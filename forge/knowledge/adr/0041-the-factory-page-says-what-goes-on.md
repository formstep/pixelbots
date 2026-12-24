# 41. The factory page says what goes on, not what there is

Date: 2026-12-24 · Status: accepted (Onur, 2026-12-24: "Should we change the look of this factory
page completely … The idea of the factory is to give humans overview of everything that is
happening without giving them too much information overload", and "Build it" to the drawing).

## Context

The factory page took the place of `runs` and of the automations' page (ADR 38), and listed all a
factory has: bots, routines, history, connections, usage. On most days most of those lines said
nothing: a bot that's idle, a routine that's on. What went wrong and what came of the night's work
stood in the details, one line at a time. A person had to know where to look, which is what an
overview is for.

A run's line said that it was `completed`, never what came of it. That stood in the chat.

## Decision

1. **The list answers questions, in the order you'd ask them:** `needs a look`, `now`, `next`,
   `done lately`, and `factory`, the way to all there is. A group with nothing in it isn't shown,
   so a quiet factory has a short page.
2. **Each line says why it's there:** why a run failed, what a bot is at and how long ago that was
   asked, whom a routine starts and when, what came of the work. An ask itself stays in Waiting, which the header
   counts; its run says `asks you`.
3. **What came of a run is its bot's own first sentence.** forged sends the beginning of the last
   thing the bot wrote with each listed run, and what the run was asked. Nothing is summed up by a
   model and nothing new is stored. A first sentence can say little ("Hi!" is passed over), and the
   whole reply stands beside it, to be read to its end there.
4. **What needs a look clears itself.** A failed run is there until its bot takes up the same work
   again (the same card, the same routine, or anything in the same channel) and for three days at
   most. A routine that switched itself off stands for the runs that made it. There is no key to
   dismiss a line: that would be one more thing to do, and to keep.
5. **`next` lists what's due:** nothing while all are paused, on a Mac that isn't the host, for a
   routine that's off, or today once the factory's budget is used. What only the moment itself
   settles (the routine's own budget, a project that isn't linked) holds it back then, and stands
   with the routine.
6. **All there is, is one key away.** `bots`, `routines`, `connections`, `runs` and `log` each open
   a page, and `esc` comes back to the line. Beside the line stands what the list is for, not what
   it's doing, which the page already says.
7. **The page changes under you, the pick doesn't.** A run or a routine you're on stays listed when
   it has no other reason to be, and so does a routine your key was for, with what came of it: the
   next key is for the same one. Once what's picked is gone, the pick goes to the line that opens
   the others of its kind.

## Consequences

- "Lately" is 24 hours, not today: after midnight a page about today would be empty when the
  night's work is what you open it for. At most eight lines there and of failed runs, twelve in
  `now`, those at work first, and five in `next`; the rest is in `runs` and in `routines`.
- A failed chat question clears when you ask that bot anything else in the same channel. That's
  wrong now and then, and the run stays in `done lately` and in `runs`.
- The page knows the newest 200 runs and all that haven't ended. A bot's own runs, and which work
  was tried again, are told from those.
- A `completed` run can say that it couldn't do its job. Its own words say so; the glyph doesn't.
- `RunSummary` has `routine`, `asked` and `said`, and `RunDetail` has `said`, each left out by an
  older forged; the page then says less, and nothing breaks. The protocol's version is the same.
