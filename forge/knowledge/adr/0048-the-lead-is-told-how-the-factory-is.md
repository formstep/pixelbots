# 48. The lead is told how the factory is, and nothing of it is kept

Date: 2026-12-25 · Status: proposed. Built with card #112, after Onur asked that the lead have "context of
everything that is happening in the factory". Written by developer, checked and added by the operator.

## Context

The lead answers what names no bot (ADR 47), but no bot could see the board, the runs, Waiting or the
routines, so it answered "how is it going?" from `git log`. A run that has read untrusted content can't ask
other bots, so showing the lead everything would let one bad card stop it.

## Decision

- Forge makes an overview from the store and the config each time, with no model. The lead's runs open with a
  short one that begins with what changed since its last run, and `factory_overview` gives it whole or in part.
- It's for the lead alone, whatever a bot's rules say.
- Words written after reading outside content are left out: number, kind and state stay. Other words of bots
  are fenced, and secrets are taken out.
- A failed run needs a look by ADR 41's rule.
- Forge tells the lead how to use it, after the lead's own instructions.

## Consequences

It can't go stale, and nothing runs on a timer. Reading it never taints the lead, which has to open a tainted
item itself to know its words. Each of the lead's runs starts with a page more to read. ADR 41's rule is in two
places, the TUI and forged, held together by shared test cases.
