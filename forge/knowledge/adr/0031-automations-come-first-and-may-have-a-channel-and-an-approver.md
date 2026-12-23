# 31. Automations come first, and may have a channel and an approver

Date: 2026-12-20 · Status: proposed; Onur's to accept

## Context

Onur asked in the chat whether the header should show automations in place of runs, with runs a
part of the automations page. On the voice call he added: runs and logs are noise to him day to
day; a channel should have automations connected to it, such as a retro every day or week where
bots look back at past sessions, or a support channel that each new email goes into with the
right bots tagged; and an automation should be able to ask for approval, from a named person or
a named bot, and stay simple.

Four different things are in that, and they cost very different amounts.

## Decision

1. **The header says `chat · board · files · automations · settings`.** The automations screen
   opens on its list, `tab` goes to runs, and the log shows with details on. `/runs` opens runs
   as before. Runs stay a list of their own, because most of them aren't an automation's: they
   come from chat and from cards. Client code only.
2. **A channel shows the automations that answer in it**, with when each runs next and how its
   last run ended. This builds on `[action] channel` in ADR 25, which is proposed too.
3. **An automation may wait for your OK:** `needs_ok = true` puts its run in **◆ waiting**
   with what it's about to do, and starts it when you say yes. One switch, no chains.
4. **Not now: a bot as the one who approves.** Spec §7.5 says every run has one authorization
   and bots can never create one, and §16.1 keeps text from outside from widening what a bot
   may do. An email is text from outside; if a bot could approve what another bot does about
   it, a well-written email could get both. A bot can still be *asked* for its opinion, which
   you see on the ask. Approval by another person needs the shared daemon (2.0).

## Consequences

- **The retro on a schedule** works with the schedule trigger and ADR 25's channel, but such a
  run has nothing to look back on: ADR 25 gives a retro one card's story. It would need a
  summary of the runs since the last retro, which only Forge can give.
- **Email into a channel** is the mail connection the spec puts in 1.1 (§2, §11). The channel
  part above is made so that mail can be one more trigger. *Recommended:* leave it in 1.1.
- `needs_ok` changes who may start a run (spec §7.5, §22.2), so Onur reviews it, with a test
  for each way it must refuse.
- Spec §9.1, §10.4 and §17.2 change.
