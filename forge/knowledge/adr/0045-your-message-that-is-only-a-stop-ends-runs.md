# 45. Your message that's only a stop ends runs

Date: 2026-12-24 · Status: proposed. It waits for Onur's word. Written by developer (card #97),
checked and added by the operator.

## Context

On 2026-12-24, with bots flooding `#all`, Onur wrote "Stop guys", which did nothing, and then
`@all stop`, which started nine more runs. The runs that were meant went on: one of them changed
three files after it.

## Decision

A message of yours made only of `stop`, mentions of bots or `@all`, the words guys, all, everyone,
everybody, please, now and it, and punctuation cancels the queued, running and waiting runs it's
about in that channel. It starts none, and Forge says in one line what came of it.

- **Only you.** A bot's words, a comment on a card and what `!` printed stop nothing. Otherwise
  untrusted text could end work.
- **It only ends work.** It never starts, allows or changes anything, so a stop taken wrongly costs
  a run you can ask for again. A workflow goes on, and the line says how to cancel it.
- **A fixed list and no model.** A stop has to work at once, also at a usage limit, and the same way
  every time. A model could take "stop using unwrap" for a stop.

## Consequences

- Other wordings ("halt", "stop, the build is red") are ordinary messages. A new word is a change to
  the list and its tests.
- A routine that starts as a run ends, and lists `cancelled`, starts after a stop too, as it does
  after any cancel.
- The answer to the message comes once the runs have ended, after 10 seconds at most.
