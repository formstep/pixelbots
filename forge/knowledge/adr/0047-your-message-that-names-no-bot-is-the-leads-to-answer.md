# 47. Your message that names no bot is the lead's to answer

Date: 2026-12-25 · Status: accepted (Onur, 2026-12-25, with ADR 46, point 6). Built with card #95.
Written by developer, checked and added by the operator.

## Context

Since 685fdf72 a message without a mention started nothing in a channel. Onur, 2026-12-24: "if I don't,
for example, tag anyone or don't tag all but just type, maybe the lead should take that question and
route it to correct bot", and later that the lead should be permanent, with a name ("like Travis"), "the
main bot that has like overview of everything". ADR 38 left open who gets a message that names no bot.

## Decision

- The lead is the bot `[chat] default_bot` names in `forge.toml`, or the bot `lead`. It is in every
  channel and can't be taken out.
- Your message in a channel that names no bot starts the channel's own `default_bot`, else the lead, at
  once and as `you_confirmed`.
- A name nobody has, a message only to you, `!` output, and what a bot or Forge wrote start nothing.
- A bot is also called by its name. An id comes first, and a name that could be two bots' calls nobody.

## Consequences

- Takes back that part of 685fdf72 and settles ADR 38's open point.
- Each such message costs a run. The other bots still only read it.
- Capitals count in a name now, so `@Override` in a message is a mention nobody has, and that message
  starts nothing.
- A factory with no lead works as before, and `forge doctor` says so.
- A channel's own `default_bot` goes when channels become projects (ADR 46): then it's always the lead.
