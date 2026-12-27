# 23. A bot's setup starts only when you start it

Date: 2026-12-19 · Status: accepted for 0.x, may change (Onur, 2026-12-22, with `candidate/0.1`).
Onur chose, on 2026-12-19, that a setup spans its runs until the bot says it's done
(`finish_setup`).

2026-12-27: no longer in force, with card #132. Setups ran in chats with single bots, and both are gone
(ADR 51, points 1 and 6). A `[setup]` in a `bot.toml` is ignored, and Forge says so. What follows is how
it was.

## Context

Spec §6.3: when a bot is added, it runs its setup skill once (`[setup] skill` in `bot.toml`,
§4.2). Bots set up one after another so you are asked one question at a time, and you can
postpone any of them (`/setup <bot>` later). §7.5 lists setup routines under the `system`
authorization: forged itself starts them, and a bot never can. §13.1: after first launch
adds bots, they run their setup routines one at a time.

The spec doesn't say what "added" is (a bot can arrive through first launch, a template, a
pull, or a `bot.toml` written by hand), whether a setup starts by itself, when one is over
so the next can begin, how the bot asks you, or where "once" is kept.

## Decision

- **Nothing starts a setup by itself.** Adding bots (first launch, `/install`, `forge
  factory init --bots`), reloading and pulling never start a run. A bot whose `bot.toml`
  has `[setup]` and that was added through Forge on this Mac is recorded as **waiting for
  its setup**; one that arrived some other way isn't, and `/setup <bot>` sets it up anyway.
  As with a template's automations (ADR 21), a bot that arrives on its own starts nothing.
- **You start each one.** `/setup <bot>` (and `forge setup <bot>`) asks forged to start the
  bot's setup run: authorization `system`, in the bot's chat, reading that chat as a run you
  start there would, and told to read its setup skill (`read_skill`, as it reads any of its
  skills; the skill must be one of its `context.skills`) and interview you. It is
  interactive, so it has the same sandbox, permissions and budgets as a run you start in
  chat: `system` grants nothing more. A bot's session can't ask for it. After bots are
  added, Forge says which have a setup waiting and how to start the first.
- **How it asks you.** As every bot does in chat: it asks in its reply, one question at a
  time, and your answer in its chat is your message to it, which starts its next run with
  the conversation so far. No new kind of wait.
- **It's open until the bot says it's done.** A started setup stays open across the runs
  your answers start in the bot's chat. Each of them is told again that its setup is open
  and which skill it follows, and is offered `finish_setup`, which the bot calls once it has
  learned what the skill asks. A run is part of the setup only if it's in the bot's own
  chat, interactive, and started by the setup or by your message there (`system` or
  `you_confirmed`), on no card and for no automation: automations, questions from other
  bots, workflow steps, a card's work and runs in other channels are never told the setup
  or offered the tool, and `finish_setup` from any
  of them, or once the setup isn't open, changes nothing and says so. A setup run that
  fails or is cancelled leaves the setup open, and its chat says how to go on: answer,
  `/setup <bot>` to start it again, or `/setup <bot> later`.
- **One at a time.** forged refuses to start a setup while another bot's is open, and a
  bot's own while its run hasn't ended (running, waiting for your answer, suspended or
  interrupted: resume, cancel or discard it, as any run). When a setup is over, Forge says
  in that chat which setup is next (`/setup <bot>`): the end of one only offers the next,
  and never starts it.
- **Postponing.** `/setup <bot> later` (`forge setup <bot> later`) puts an open setup off:
  it waits again, and `/setup` names it.
- **Once.** A setup is done when the bot says so. `/setup` lists them all; `/setup <bot>`
  runs a bot's setup again at any time. What's waiting, open and done is kept per Mac, in
  forged's store: the setup interviews you, and what it decides (a glossary, automations,
  memories) reaches the team through the factory as usual. A bot that left the factory
  isn't listed or offered, and holds no setup open: the next start puts its setup off.

## Alternatives considered

- **Done once its first run completes**, with no new tool: the next setup was offered while
  you were still being interviewed, and your answers started plain chat runs that weren't
  told the setup. Onur chose the open setup instead.
- **A setup run that waits for your answer** (a new kind of wait): a run would hold its
  session across your answers, however long you take, where a run per answer reads the
  chat and costs nothing while you think.

## Consequences

- No run starts that you didn't start: adding many bots costs nothing until you set each up.
- A setup you leave open blocks the next until you answer, put it off, or the bot finishes;
  `/setup` and the refusal say which and how.
- A teammate who pulls a bot isn't interviewed by it unless they ask.
- The starter bots carry no `[setup]` yet: domain-expert's needs its proposals (§5.4), qa's a
  way to propose automations, ops's an MCP rule the starter doesn't have. Each gets one with
  the box that makes it possible.
