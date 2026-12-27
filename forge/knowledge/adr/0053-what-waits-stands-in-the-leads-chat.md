# 53. What waits for you stands in the lead's chat

Date: 2026-12-25 · Status: accepted (Onur, 2026-12-25). Not built. Adds to ADR 50 and 51.
ADR 58 changes points 1, 2 and 5.

## Context

Onur, 2026-12-25: "Should the waiting be inside Travis, so we don't need to have separate waiting, maybe
just a part of Travis and make it look like Travis is asking." Shown the shape below, with its limit,
Onur said yes.

## Decision

1. What waits stands at the end of the lead's chat: the first item open, the rest one line each. An item
   goes once it's answered. It isn't a message, so the chat doesn't fill with old asks.
2. The Waiting screen and its row in the sidebar go. `◆ 3 waiting` stays in the header of every page and
   opens the lead's chat.
3. An ask can still be answered where it arose: on its card or in its project.
4. The lead doesn't put an ask in his own words. Each item is Forge's: it names the bot that asks, and shows
   the exact command, change or plan. You can ask the lead about it, and his answer is only a message.
5. On the iPhone the amber diamond opens the lead's chat.

## Consequences

- One place to look, and one screen less in each app.
- Asks come at once and cost no tokens, also when the lead can't run.
- Why point 4: a retold ask could leave something out, and your yes would be to the summary.
- 2026-12-26, with card #197 (ADR 58): what waits is a place of its own, `◆ waiting`, with each ask whole and
  the oldest first. Points 3 and 4 hold: an ask is still answered where it arose too, and is always Forge's.
