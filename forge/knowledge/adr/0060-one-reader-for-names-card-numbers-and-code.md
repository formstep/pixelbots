# 60. One reader for names, card numbers and code

Status: accepted by card #221

`forge-text`, a crate without dependencies or I/O, owns `code`, `mention_spans`,
`card_spans`, `before_a_run_number` and `EMPHASIS`. Both `forge-core` and the client
use it; neither depends on the other or acquires protocol/domain types through it.
Who a name calls remains their own responsibility. The duplicated readers and
comparison-only tests go; all rule and refusal cases stay. No message changes recipients.
