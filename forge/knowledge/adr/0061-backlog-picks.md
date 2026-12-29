# 61. Let idle developers take independent cards

Enabled in the local dogfood factory. Other factories opt in separately.

## Why

A developer can be idle with an entire board of unblocked cards. Today the board
starts work in Ready, so someone has to decide which card to move there. Two bots
checking independently can choose the same work. Having the lead start a model
turn at every check would cost time even on an empty board.

## How to opt in

Use the existing routine host. Give each interchangeable bot a routine with the
same board and pool label. Use a dedicated label so older cards stay out until
someone deliberately offers them. For example, a trusted
`routines/take-rust.toml` could contain

```toml
[routine]
name = "take-rust"

[trigger]
on = "backlog"
project = "shop"
label = "auto-rust"

[action]
bot = "developer"
instruction = "Implement the card and run focused tests."

[guards]
daily_tokens = 200000
```

For a second existing developer, copy the file to `routines/take-rust-two.toml`,
change the routine name to `take-rust-two` and set `action.bot` to that bot's ID.
Each routine appears with card routines and has its own switch, history, daily
limit and failure breaker. Use `forge routine pause-all` to pause new picks.
Resume checks the current backlog. To start a specific card manually, use Ready.

## Two developers

Suppose #41 changes the API. Give it `auto-rust,area:api`. A client change
that needs #41 lists 41 in `blocked_by` (`--blocked-by 41` on creation).
While #41 is open, another `area:api` change also waits once #41 starts.
An unassigned `auto-rust,area:docs` card can go to the other developer.
If it mentions #41, the bot sees the owner and is instructed to ask about
the boundary before editing. A mention is context. Only the structured
dependency orders work. Peer answers are read-only and cannot release a hold.

## Rules and limits

- Only the designated Mac checks the queue. Each pass reads the board again
  under the store's writer. It commits ownership, the move to In progress,
  the run and the routine's record together. A restart cannot double-claim.
- Take only user-created, untainted Backlog cards with the matching label.
  Leave cards edited or moved by bots, previous attempts, human assignments,
  outstanding Done decisions and workflow cards for manual handling. A named
  developer keeps their assignment even when busy.
- Check all blockers, the routine switches, daily budgets, current runs and
  available slots. A run waiting for an answer reserves its developer and area.
  Independent work can use its released slot. No bot gets two picks at once.
- Start with urgent cards, then high, normal and low. Keep board order for
  ties. Prefer a developer who has gone longest without work. Before starting,
  move a flexible match to another qualified bot if that also fits a card
  with fewer candidates. Never displace a higher-priority card already chosen.
- Area labels are case-insensitive after the literal `area:` prefix. A shared
  area stays reserved in In progress and Review. Without declared areas,
  simultaneous work in the same folder is serialized. A project without files
  coordinates on its board. Projects sharing a linked folder share its areas.
  Labels express intended scope. Forge cannot infer all file or API conflicts.
- Give the worker the result of the board check at pickup, including the
  numbers of completed blockers. The lead's overview and other bots need
  not expose those fields. Ask peers about specific overlapping work.
- File work requires an isolated card copy. A pick uses `standing_policy`,
  including the existing restrictions on unattended work. Completion still
  asks for Done. Nobody automatically accepts a merge or changes deployment.
- Disabling a routine stops new picks. It leaves running work alone. The
  existing cancellation controls apply. Removing the routine restores manual
  selection without a database migration.
