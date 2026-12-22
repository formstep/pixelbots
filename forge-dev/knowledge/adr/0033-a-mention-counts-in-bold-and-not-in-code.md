# 33. A mention counts in bold, and not in code

Date: 2026-12-20 · Status: accepted for 0.x, may change (Onur, 2026-12-22, with `candidate/0.1`)

## Context

A mention counts at the start of a message, after a space or after `(` (spec §6.2, for `#62` too).
Markdown isn't considered, and forge-dev's bots ran into both sides of that in one message on
2026-12-20 (designer's sketch for card #53):

- Its sample text, in a code block, said `read by @qa`. That put a request for work by qa in
  Waiting (ask 137). Nobody had asked qa for anything.
- Its question to Onur began `**@you, one decision before developer builds this`. The character
  before `@` is a `*`, so the mention didn't count, and the question never reached Waiting. Nothing
  said so.

The second is the worse one: a bot believes it asked, and the person never hears of it. The chat
draws bold now, so bots have more reason to write it.

## Decision

- **In code, nothing is a mention or a card's number:** not between backticks, and not in a
  fenced code block.
- **Marks for bold, italics and strikethrough don't hide one:** `@` and `#` count after `*`, `_`
  or `~` too, when those stand where a mention could start. `**@you, …**` asks you;
  `a**@qa` is text, as `a@qa` is.
- **One rule for all:** what you type, what a bot writes and what comes from outside are read the
  same way, and the chat's card links follow it, as they do today.

Who may start what doesn't change: a bot's mention still only puts an ask in Waiting.

## Consequences

- `mentions` and `card_spans` in `forge-core/src/chat.rs` change, with a test for each form above.
  A backtick that doesn't close opens no code, so it can't hide a mention after it.
- A message you type with `@bot` in backticks asks nobody. It would show no confirm line, so you
  see that before you send it.
- Spec §6.2 says where a mention counts, in "Naming a card"; both sentences change with it.

Until this is decided, forge-dev's cards tell the bots to write a mention plain, at a line's start.
