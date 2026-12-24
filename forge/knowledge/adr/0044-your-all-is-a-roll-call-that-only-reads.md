# 44. Your @all is a roll call that only reads

Date: 2026-12-24 · Status: proposed. The goal is Onur's, in the words below; this text and the
choices under "Decision" wait for Onur's word. Written by developer (card #94), checked and added
by the operator.

## Context

On 2026-12-24 Onur wrote `@all how is it going?` in `#all`. In two minutes 64 messages landed
there: 36 from bots, 27 from Forge and Onur's own. Among them were 13 requests between bots, 7
permission asks and 2 mentions of Onur. 18 runs spoke: nine that the message started, and nine
from requests between bots that were accepted.

Onur asked for this to change: "My goal is to make channels feel like Slack, and only the bot that
has anything to say that is impactful should type. So I don't get spammed and not buried in noise."

`@all` started an ordinary run for every bot. Each posted every line it said, raised its own asks
and could ask other bots for work.

## Decision

- **A mode of its own.** Your `@all` in a channel starts one run for each bot, with the mode
  `roll_call` and the authorization `you_confirmed`. A bot you also mention by itself gets its
  ordinary run and no roll call.
- **It only reads.** It has the tools of an answer-only run without `ask_bot`, and is never a
  card's own run.
- **It never puts anything in front of you.** What would ask is refused. A budget, a usage limit or
  a stop of forged ends it as failed. Mentions in it are text.
- **It says one thing or nothing.** Only the last reply is posted, and `[nothing to add]` never is.
- **It's told what Forge knows of its bot's work,** since it can't look that up.
- **One line when it's quiet.** Forge says that nobody had anything to add, or names those that
  couldn't answer. It says nothing of a roll call you stopped: what you stop had no chance to speak.

Weighed and not chosen:

- **Cap the number of bots.** It's quieter, but the bot left out may be the one with news.
- **Prompts alone.** A prompt can ask a bot to be brief, but can't stop asks, requests or streamed
  text.
- **One bot answers for all.** It would speak of work it doesn't know, and be wrong where it matters.

## Consequences

- A roll call can't do work. `@all fix your own flaky tests` now gets answers and no work: mention
  the bots that should do it.
- Every bot in the channel still runs, and uses tokens, to say nothing. Choosing which bots to wake
  is left for later.
- A bot whose rules ask before it reads answers from what it's told alone.
- Code that asks for a run's mode has to decide for this one too.
- A Forge from before this can't read a `roll_call` run in its database, so going back to one needs
  the copy of the data made before the update, not only the old program.
