# 50. The lead's chat takes the place of `#all`

Date: 2026-12-25 · Status: accepted (Onur, 2026-12-25). Built with card #127. Changes ADR 46, point 3.
ADR 58 changes point 1.

## Context

Onur asked on 2026-12-25: "do we really need all chat? Should we have like dedicated chat with Travis
only and let Travis decide if we need a channel?" Since ADR 47 the lead answers whatever names no bot, so
`#all` was already a chat with him under another name. His own chat stood beside it, with 6 messages in
it. Asked whether a chat with Travis should replace `#all`, Onur said: "Yes, I agree."

## Decision

1. The factory has one chat outside its projects: the lead's. It's the first tab, under his name (since
   ADR 54; it was first in the sidebar). `#all` and the lead's own chat become this one place.
2. What you write there is his to answer. `@developer` and `@all` still work there.
3. A prompt under a page that belongs to no project sends there.
4. A routine, a workflow or a notice with no card and no project writes in the main project.
5. Every factory has a lead. `forge factory init` makes one, and a factory without one is refused, with
   the line that names one.

## Consequences

- One place less to explain, and one rule less for where a message goes.
- "A factory with no lead works as before" (ADR 47) no longer holds.
- The messages of `#all` stay readable: they're the start of the lead's chat.
- The terminal has no board of every project's cards any more (ADR 54, since 2026-12-26).
- 2026-12-26, with card #197 (ADR 58): the chat is called the factory's, and the lead `lead`. The name Travis
  is gone. All its messages stay, and points 2 to 5 hold.
