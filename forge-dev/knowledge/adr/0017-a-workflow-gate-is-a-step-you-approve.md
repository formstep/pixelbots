# 17. A workflow gate is a step you approve

Date: 2026-12-19 · Status: proposed (M5); fills in what spec §9.3 leaves open, so Onur's to
accept or change

## Context

Spec §9.3 step 3: "designer makes an HTML mock; you or reviewer approve it (gate)". M5's line
in §21 names "gates" among the engine's parts, §3 lists "a workflow gate" as a waiting item,
§7.2 gives workflow runs a `waiting_gate` status, and Appendix A has an `approvals` kind `gate`
and an `approvals.workflow_run_id`. Nothing says how a workflow file asks for one, who may
answer it, or what an answer does.

## Decision

- **A system step.** `kind = "system"`, `action = "approve"`: when the run reaches it, forged
  asks you in Waiting and the run waits, `waiting_gate`. Nothing else in the file: the ask says
  the workflow, the run, the step, the card it works on and the commit its branch is at, in
  Forge's words; no step's output, which a bot wrote, is put in it.
- **Only your answer passes it.** `once` passes the step and the run goes on; `deny` fails it,
  and the run pauses for you (it has one attempt). Resuming the run asks again; nothing passes
  a gate by itself. A run that waits at a gate can't be paused or resumed, only cancelled,
  which closes the ask; an answer to an ask whose run is over, or whose step isn't the one
  waiting, is refused. `run`, `mac` and `team` answers are refused: a gate is one OK, kept by
  no rule. Bots answer nothing: Waiting is answered over your socket, never by a bot's tools.
- **It lasts.** The ask is written with the step's attempt, in one transaction, and names its
  workflow run (migration 34, `approvals.workflow_run_id`), so a forged that stops and starts
  again finds the run waiting and the ask still open.

## Consequences

- "Or reviewer approve it" isn't built: a bot's approval would be a bot's word passing a step
  that a person was asked for. Onur says if and how.
- "If the card needs design" isn't built either: a workflow either has the gate or doesn't.
- A gate holds the run's worktree and its card in progress for as long as it waits.
