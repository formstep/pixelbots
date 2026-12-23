# 25. A retro is an automation on a card coming into Done

Date: 2026-12-19 · Status: accepted for 0.x, may change (Onur, 2026-12-22, with `candidate/0.1`)

## Context

Spec §5.4 has retro-bot post in `#retro` "after a card reaches Done or a workflow finishes":
what went well, what slowed things down, and numbered proposals that open the matching form
once you accept one. §15.1 names a "retro detector" among the event log's consumers, and
§13.2's example template, `retro/`, holds retro-bot, its skill, its channel and an
`automations/` folder. Nothing says how a retro starts, where it answers, or what retro-bot
reads to look back on: a run an automation starts is told only a card's title and
description, and no bot tool reads a card's comments or the runs that worked on it.

## Decision

- **A retro is an automation, not a consumer of its own.** `on = "card"`,
  `events = ["moved"]`, `column = "done"`, `once_per = "card"`, `bot = "retro-bot"`. The
  automation matcher already does what a detector would: it keeps its place in the event log
  in the transaction that starts the run, counts a card once (`card:N`, so a card that leaves
  Done and comes back gets no second retro), never starts on its own bot's work, caps depth,
  and has the breaker, `daily_tokens`, the switch on your Mac, the automation host and the
  trust of §8.6. A retro is one more automation you can read, switch off or change.
- **An automation's runs may answer in a channel.** `[action] channel = "retro"` sends its
  bot's run, and what the automation tells (that it started, what held it back), to that
  channel instead of the bot's chat; §9.1 already has an automation "post in its channel".
  The run is told it answers there and given the channel's instructions, as a bot asked in
  it is, but not what was said there before; the automation's listing says the channel.
  Refused at load: a channel the factory doesn't have, one its bot isn't in, and a channel
  for a workflow, whose runs answer in `#all`. Taking that bot out of the channel
  (`/remove-bot`) is refused, naming the automation: the factory wouldn't load after it.
- **A card's automated run is given the card's story.** Besides its title and description:
  the runs that worked on it (the newest 20: the runs its Ready started and its workflow's
  steps), each as Forge says it (how it ended, after how long, its tokens, how many of its
  calls the rules allowed, asked you about or refused), and its comments (the newest 20,
  each cut to 1,000 characters), a bot's fenced as untrusted. A comment now keeps whether
  the run that wrote it had read untrusted content, as a card does, and such a comment
  taints the run that reads it, whichever run wrote it; a bot's comment from before Forge
  kept this counts as tainted, as its run is unknown. The story is the only way a run
  reads a card's comments; a bot @mentioned in one already reads it with its writer's taint.
  Every card automation gets this, not only a retro: a story is what a card moved anywhere
  has to say. It's read only when an automation is for the event.

## Left, and what needs Onur

- **Where the retro automation comes from.** The starter has retro-bot and `#retro` but no
  automation, so no retro starts in a factory today unless you write one. Proposed: adding
  retro-bot from the starter writes `automations/retro.toml` too, switched off at first as a
  template's are (ADR 21), since each card done would be a Claude run on your subscription.
  It's a guarded file Forge writes, so it's its own change.
- **A workflow finishing.** §9.1 lists "run or workflow finished" as a trigger, but only a
  bot's run finishing is one. That is M4's automations box, not a retro of its own.
- **Proposals and the forms they open.** `/new-skill` and `/edit-bot` don't exist yet;
  retro-bot lists no skills, so `propose_skill_change` isn't offered to it, and that tool
  proposes only a bot's own skills; what a numbered proposal is stored as, and what "invites
  the bots concerned to discuss" asks, are open. The retro box stays unchecked until a
  proposal opens a form.

## Consequences

- A retro is told what forged knows of the card, and nothing it couldn't be told before
  except comments, which you see on the card already.
- A card automation's request grows with the card's story; it stays bounded.
- What a retro says is only words in `#retro` until proposals come: it changes nothing.

## Alternatives considered

- *A retro detector of its own*, as §15.1 lists: a second consumer doing what the matcher
  does, with its own switch, budget and host rules to keep in step.
- *A tool for bots to read a card's story*: every bot could read every card's comments,
  which nothing asked for; giving the story with the event gives it only to the run started
  for that card.
