# 62. The lead reports changed work in quiet batches

Status: accepted for card #153. Configuration, durable batching/start accounting and transactional
capture of finished work, failures and new asks are built. Report-run integration and end-to-end
safety scenarios are not yet built.

## Context

A card's conversation stays on the card. Forge's factual notices and asks do not explain what
changed for you across projects. The earlier projects design said the lead would write unasked
only when a project ended; the later decision asks for progress reports too, without another stream
of work logs or a second ask.

## Decision

Follow [the projects design](../../../docs/design/projects.md#what-a-projects-chat-tells-you-unasked):

- A human-authorized transition of the last open card to Done produces a project wrap-up, never
  for the main project. Ready, In progress and Review are open; Backlog alone is not a completion.
- Finished cards, failures and changes that need your answer can produce a factory-chat report,
  across all projects, including small main-project cards. No elapsed-time reports.
- Use fixed 30-second batches from the first change. A project wrap-up replaces that card's pending
  factory update, not unrelated updates. Each card update is consumed once, including silent or
  failed reports. A later project completion can summarize the project, not repeat an already
  consumed individual update. Reopened work can produce a new update.
- `[chat] reports` defaults to true; `reports = false` disables them. `reports_per_day` defaults to
  eight starts per factory per UTC day; zero permits none. Project wrap-ups take precedence in
  change order. Count starts once, at the first slot claim. Ineligible changes are consumed, not
  deferred to the next day or until the setting changes.
- Pending batches survive a crash before their run starts. Started reports are never retried.
  Limits, login failures and exhausted budgets produce no notice and no Waiting item. No lead
  means no report; it does not relax the rule that a factory without a lead cannot load.
- Reuse mode `roll_call`, without a user `@all` trigger: read-only tools, no permission asks, one
  last message or `[nothing to add]`, no streaming and no mention routing. Use the ordinary line,
  not the lead's reserved place. Existing permissions, taint, redaction and isolated-copy rules
  remain in force. Other bots' words are fenced as data, never part of the report's instructions.
- A picture may be referenced only when Forge already exposes it safely to that audience. Local
  paths and bot-provided URLs are not safe references. Otherwise omit the picture and acknowledge
  that Forge cannot show it here. No attachments, protocol changes or new file access are added.

The report is a few plain sentences, not a copy of the card log, Forge's line or the ask next to it.
It says what remains unfinished or unchecked. Names, commands and file names are for finding the
work only when needed.

## Consequences

The daemon needs durable batching and consumed-update bookkeeping, not a model that polls the
board. The daily count bounds report runs, not output messages or model turns. A silent or failed
report can lose an update, deliberately: avoiding duplicate and stale reports is more important than
retrying optional prose. The factual state and asks remain available independently.

No new client screen or wire message is needed. Review and refusal tests still gate all changes to
run startup, permissions and trust; this decision authorizes no merge or publication.
