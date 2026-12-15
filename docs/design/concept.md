# Forge's concept, distilled

Two designers worked on this, one aiming at the fewest ideas a person must hold (A), the other
at how bots work together like a real product team (B). Each wrote a paper, then critiqued the
other's. This is where they ended up. Nothing in the spec has changed: every change below waits
for Onur's OK, and the ones that touch trust or permissions also need a test for every case
they refuse.

## The model in one sentence

**You talk in channels; work is a card; a card travels a route; each stop is one bot's run;
whatever needs you is in Waiting.**

Five nouns:

- **Card:** one piece of work. Everything about it is on the card: the brief, the route, the
  comments, the exchanges between bots, the runs and the PR. An incident is a card too
  (`INC-7`).
- **Channel:** a place to talk, with a purpose, members, a default bot and, for an inbox like
  `#support`, a tool limit. No work lives in a channel: it gets one live line per card made
  there.
- **Bot:** a teammate. Its chat is your one-to-one with it. A run it does on a card shows in
  its chat as one line that links to the card.
- **Run:** one bot doing one thing, once. You mostly see it as a status line on the card.
- **Waiting:** the one list of what needs you. Each item links to where it came from.

"Workflow run" stops being a word you need. A workflow is a card's **route**, the stops it
passes (`designer › you › developer › qa › reviewer › merge`). Each stop names a board column,
and forged moves the card on its own checks, never on a bot's word.

Three screens: **chat** to say what you want, the **board** to see where things are, and
**Waiting** to decide. Three places to talk:
- you and the team, in a channel;
- you and one bot, in its chat;
- bot and bot, on the card.

## How bots talk to each other

Three verbs, down from five:

1. **Question:** "Is the export button primary or secondary?" The developer asks the designer
   directly (`bot.ask`). The designer answers at once in a run that can't change anything, with
   no approval needed. The exchange shows on the card.
2. **Send-back:** at its stop, the qa bot finds names with commas split a column and sends the
   card back to the developer's stop with that reason. The card returns to *In progress*,
   marked "back from qa · attempt 2 of 3". This is the one new freedom, and what makes
   "developer talks to designer, and qa tests it when it's done" real without you approving
   every detail of work you already approved.
3. **Anything else goes to Waiting:** a bot that wants another bot to start new work, or that
   needs you (`@you`).

A handoff isn't a verb: when the developer's stop ends, forged starts qa's stop. Notes
(`bot.note`) go away: a bot leaves a comment on the card instead, which the next stop reads. A
lesson that should outlive the card becomes a skill proposal, which you review.

## The team

| Bot | Owns | Needs you for |
|---|---|---|
| product-owner | the brief and the cards; answers in `#all` | your answers; cards reach Ready only from a request you typed |
| designer | mocks (Files › designs) | the mock gate |
| developer | the branch and the code | permission asks; a stop that failed 3 times |
| qa | evidence that it works; forged checks the results | failures after 3 attempts |
| reviewer | the verdict on a diff, from a fresh context | nothing: its verdict feeds the merge rules |
| domain-expert | the glossary and ADRs | every new term (a proposal) |
| ops | incident records | connecting the error source |
| retro-bot | lessons | every proposal |

Two rules make them a team: no bot judges its own work (qa and reviewer start fresh, and forged
checks the results), and only you put work in motion.

## One feature, end to end

1. **`#all`.** You type "Customers want to export orders as CSV". product-owner interviews you
   and asks domain-expert "Orders or Purchases?"; that exchange shows as two inline lines.
2. **`#all`.** product-owner writes the brief and makes cards #61–#63 in *Ready*, under your
   request. Each card's line in `#all` keeps showing where it is.
3. **Board.** #62 starts its route; designer makes a mock.
4. **Waiting.** "Mock for #62": `y` approves it. A comment from you sends it back to designer.
5. **Card #62.** developer builds it and asks designer about the empty state; both lines show
   on the card. Nothing waits on you.
6. **Board.** forged moves #62 to *Review*; qa tests it and sends it back once; developer fixes
   it; qa passes; forged's own test check passes.
7. **Board.** reviewer reads the diff from a fresh context; forged opens the PR.
8. **Waiting.** "Merge #62": `y`, or auto-merge under §9.5. The card reaches *Done*, its line
   in `#all` says shipped, and retro-bot posts its proposals in `#retro`.

You acted four times: your request, the mock, the merge and the retro proposals.

## What keeps it safe

- §8 stays as it is. One authorization per run, never made by a bot (§7.5).
- **Send-back** reaches only the earlier stops the workflow file declares (`send_back =
  ["design"]` on the build stop), on the same card. It uses the same authorization, worktree
  and budget, and counts against the stop's 3 attempts; after that the card waits for you. The
  workflow file is trusted like any guarded file (§8.6). The reason it carries is bot text,
  fenced like card text.
- **Taint flows both ways on a question.** If either bot has read outside text, both runs are
  tainted after it. A tainted run may still ask questions, since the answering run can't change
  anything; designer and qa read web pages through Chrome in normal work, so this matters.
- **Three named ways into Ready:**
  - you;
  - product-owner, from a request you typed, in a run that read no outside text (otherwise its
    cards land in Backlog, saying why);
  - an automation you set up (an incident card, from ops' structured record, never a raw log).
- **Gates are yours.** A bot never passes a mock gate.
- **One depth rule:** outside a route, no chain of runs is deeper than 3.

## What to change, ranked by value per effort

1. **The card is the home.** Every route has a card, incidents included. The card's timeline is
   its only thread. The workflow's own channel, the channel kinds and message threads go
   (§5.5, §9.2, §9.5, Appendix A). Nearly free: most of it isn't built yet.
2. **Stops name columns, and forged moves cards.** The card shows who holds it. Retro is one
   automation on "card reached Done" (§5.4, §9.3 and §9.4 disagree today). Inside M5.
3. **One meaning per word, written into §3.** "Question" is bot to bot. The Waiting kind of that
   name becomes "answer needed", and "waiting" always means you (a provider's rate limit gets
   its own state, `throttled`). Waiting shows three groups: allow, decide, repair. Also write in
   what's already agreed: channel purpose, inbox channels with a tool limit, and `@you`.
4. **Write the bounds down** (§5.5, §7.5, §9.1, §16.1): taint both ways, tainted runs may ask,
   comments keep their trust label, the three ways into Ready, one depth rule. This is security
   code, so each refusal gets a test.
5. **Send-back, staged.** First as a Waiting item on the card, answered with one key. Then,
   once every refusal has a test, direct.

Also: add a designer bot to `forge-dev/bots`, which has none, so this story can be dogfooded.

## Decisions for Onur

- Accept the model and the ranked changes as the direction for M2's remaining items and M5.
- Send-back reaches only the earlier stops the workflow file declares, rather than any earlier
  stop. Both designers ended up on opposite sides of this; declared stops are narrower, and
  trusted with the file.
- Cut `bot.note` in favour of card comments.
- A bot never passes a gate. Today §9.3 lets reviewer pass the mock gate.
