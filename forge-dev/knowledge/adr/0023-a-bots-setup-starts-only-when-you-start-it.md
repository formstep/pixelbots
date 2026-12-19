# 23. A bot's setup starts only when you start it

Date: 2026-12-19 · Status: proposed (M6); fills in what spec §6.3 leaves open, and adds a way
for forged to start a run, so Onur's to accept or change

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
- **How it asks you.** As every bot does in chat: it asks in its reply, and your answer in
  its chat is your message to it, which starts its next run with the conversation so far.
  No new tool and no new kind of wait.
- **One at a time.** forged refuses to start a setup while a setup run hasn't ended:
  running, waiting for your answer, suspended or interrupted (resume or discard it, as any
  run). When a setup run ends, Forge says in that chat which setup is next
  (`/setup <bot>`), so you finish the interview you're in and move on when you choose:
  the end of one only offers the next, and never starts it.
- **Once.** A setup counts as done once its run completes; one that failed or was cancelled
  is waiting again (offered, never restarted by itself). `/setup` lists them all;
  `/setup <bot>` runs a bot's setup again at any time. What's waiting and what's done is
  kept per Mac, in forged's store: the setup interviews you, and what it decides (a
  glossary, automations, memories) reaches the team through the factory as usual. A bot
  that left the factory isn't listed or offered.
- **Postponing** is not starting it: it stays waiting, and `/setup` names it.

## What this leaves open

Asking as chat does means **a setup is "done" once its first run completes**, which is
when the bot has asked its first question. The next setup is offered then, while you're
still being interviewed, and each of your answers starts a plain chat run that reads the
chat (the bot's questions and your answers) but not the instruction that started the
setup. The instruction asks the bot to say in each reply what it has learned, what's left,
and when it's done, so the chat carries the interview. If a setup should span its runs
until the bot says it's done, that needs a way for the bot to say so (a tool such as
`finish_setup`) or for its later runs in that chat to be told again; Onur's call.

## Consequences

- No run starts that you didn't start: adding many bots costs nothing until you set each up.
- A teammate who pulls a bot isn't interviewed by it unless they ask.
- The starter bots carry no `[setup]` yet: domain-expert's needs its proposals (§5.4), qa's a
  way to propose automations, ops's an MCP rule the starter doesn't have. Each gets one with
  the box that makes it possible.
