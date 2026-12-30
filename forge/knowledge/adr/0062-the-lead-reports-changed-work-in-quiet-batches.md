# 62. The lead reports changed work in quiet batches

Status: accepted for card #153; built, independent review pending. Configuration, durable change
capture, scheduling and read-only report runs are implemented and tested with fake sessions only.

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
  consumed individual update. Pending facts do not consume a card update until a start or a
  deliberate skip; pruning a resolved or expired ask leaves a later completion eligible. Starting
  distinct card work (including Not yet, automatic follow-up, or a resumed workflow) advances
  its work generation and invalidates old prose before claim and before publication. Reopening
  Done advances it too, even without a bot. Resuming the same session or moving between ordinary
  workflow steps is not new work. New work can produce a distinct update. What the work came to is
  kept with its generation: a card reopened and closed by hand has none to tell, so the project's
  new wrap-up doesn't repeat the old one.
- A workflow run reports as a whole. A step's run is an attempt, which the workflow may retry, and is
  never a fact by itself. A workflow run on no card is told apart by its round, which resuming
  advances: a second failure is reported, and the first goes stale. A run you paused, or paused by
  your stop of its step or your no at its gate, is no failure; `workflow_runs::failed` is the one
  place that decides it. The report says the workflow run's status, why it's held up, and the last
  words of a bot that worked in this round or whose step passed, never an earlier round's fault. Of
  work from before the upgrade, only a workflow run that completed or failed, or that a failure
  paused, is an outcome.
- `[chat] reports` defaults to true; `reports = false` disables them. `reports_per_day` defaults to
  eight starts per factory per UTC day; zero permits none. Project wrap-ups take precedence in
  change order. Count starts once, at the first slot claim. Ineligible changes are consumed, not
  deferred to the next day or until the setting changes. Reports also share the factory's
  daily-token budget with routines (the same local-day token calculation). Check both before
  scheduling and again at the ordinary-slot claim; exhaustion silently consumes pending inputs.
  The day's last permitted start consumes the rest in its own transaction, since the next look may
  come after midnight.
- Pending batches survive a crash before their run starts. Started reports are never retried.
  Limits, login failures and exhausted budgets produce no notice and no Waiting item. No lead
  means no report; it does not relax the rule that a factory without a lead cannot load. Opt-outs
  and unavailable configurations consume inputs in the reload transaction too, not just on a
  scheduler tick. They revoke running report inputs, so re-enabling cannot revive old prose. The load
  that makes reports available again does the same, in the write that takes the new config: checking
  and reading the files takes a while, and what changes meanwhile isn't reported.
  Changing the lead's identity revokes pending and running inputs in the same reload transaction,
  even when both leads are valid and the previous lead is restored before the run finishes.
  Cold-start loading is distinct from an unavailable factory: valid pending batches still survive.
- Reuse mode `roll_call`, without a user `@all` trigger: read-only tools, no permission asks, one
  last message or `[nothing to add]`, no streaming and no mention routing. Use the ordinary line,
  not the lead's reserved place. Existing permissions, taint, redaction and isolated-copy rules
  remain in force. Source words and read-tool results are redacted and fenced as data, never part
  of the report's instructions; provenance is preserved. Redact each complete source before
  clipping its redacted text and then fencing it: clipping first can expose a known secret's
  prefix. Final replies and run/workflow errors share the 4,000-character excerpt bound. Card
  titles and descriptions are redacted together in full, without clipping, then fenced. Its read
  tools (not a user roll call's, which keep their workspace's redactor) use the factory-wide redactor too, including linked and formerly linked folders' `.env`
  values even though reports have no workspace. Tools receive that redactor before selecting a
  part of a kept file; fencing the resulting data preserves its original taint.
  The opening contains its batch's changed
  facts, not ordinary chat history or the general overview. The existing overview tool stays
  available, with its result fenced like every other read result.
- A picture may be referenced only when Forge already exposes it safely to that audience. Local
  paths and bot-provided URLs are not safe references. Otherwise omit the picture and acknowledge
  that Forge cannot show it here. Existing chat storage has no audience-safe picture item, so
  current reports have none to reference. The optional reply is discarded if it attempts a link,
  image markup or path; it is not converted into an attachment or made safe by model assertion.
  The reference policy rejects URI schemes with targets (including non-web schemes), path
  separators, link/image/HTML syntax, and hostname/filename-shaped dotted tokens. Ordinary signed
  decimals, percentages and currency values inside prose punctuation remain plain text, not
  references. Prose labels with a colon followed by whitespace are not URI targets.
  No attachments, protocol changes or new file access are added.

The report is a few plain sentences, not a copy of the card log, Forge's line or the ask next to it.
It says what remains unfinished or unchecked. Names, commands and file names are for finding the
work only when needed.

## Consequences

The daemon needs durable batching and consumed-update bookkeeping, not a model that polls the
board. One optional report runs per factory at a time, preserving wrap-up precedence across slot
contention and restarts. At slot claim, an earlier queued factory batch yields to any now-due
wrap-up without spending a start. Its run is cancelled in the same transaction as detaching the
batch, so a crash cannot recover it as an ordinary roll call. Unrelated factory facts retain their
original batch and deadline, subject to the same budgets. Before its first claim, stale card rounds and ended asks are removed while
unrelated items remain. Before posting, every remaining fact must still hold; otherwise the report
stays silent and is not retried. The daily count bounds report runs, not output messages or model
turns. A silent or failed report can lose an update, deliberately: avoiding duplicate and stale
reports is more important than
retrying optional prose. The factual state and asks remain available independently.

No new client screen or wire message is needed. Review and refusal tests still gate all changes to
run startup, permissions and trust; this decision authorizes no merge or publication.
