# 5. The board's columns are fixed, and a card names its project

Date: 2026-12-15 · Status: accepted (Claude, while building M2). ADR 39 replaces the fixed columns
(2026-12-24): a board may name its own. The rest stands.

## Context

Spec Appendix A lists `boards(id, project_id, name)` and `columns(id, board_id, name,
position, status_key)` tables, but §10.1 and §17.2 fix the columns for v1: backlog · ready ·
in progress · review · done. A card in Ready starts its bot (§10.1), and only you put a card
there (§9.3).

## Decision

- No `boards` or `columns` tables. A card's column is a field (`cards.column_key`), and a
  board is the cards of one project (`cards.project`; `NULL` is the factory's own board).
- Comments are their own table, `card_comments`, with the author and a trust label (§16.1).
  A card's activity is its events (`card.*` on subject `card:<n>`), not a table.
- The Ready rule is a pure function, `forge_core::board::check_change`, applied by the store
  in the one place cards are written: a bot may not put a card in Ready, nor change the
  title, description, assignee or blockers of a card waiting there.
- Who made a change is never a protocol param; forged knows it from the caller.

## Consequences

Custom columns would need a migration that adds the two tables and moves `column_key` into
them. lead's cards created in Ready from your request (§9.3) come with workflow
authorization in M5; until then only you put cards in Ready.
