# 16. An automation starts a workflow from what its trigger gives

Date: 2026-12-19 · Status: proposed (M5); fills in what spec §9.1 leaves open, so Onur's to
accept or change

## Context

Spec §9.1: an automation "starts a bot or a workflow on a trigger", with `workflow =
"heal-incident"` in place of `bot`. It says no more about a workflow action: §9.1's guards
speak of a bot ("skip events caused by its own bot"), its example gives `instruction` beside
`bot`, and a workflow names what it starts from (`input`: a card, an incident, a commit, a
pull request, or nothing; Appendix B), which a trigger may or may not give. §9.4 has an
automation start `heal-incident` from a Sentry issue.

## Decision

- **What it starts from.** A workflow action names a workflow whose input its trigger gives:
  a card from `on = "card"`, a commit from `commit` or `pull_request` (its newest commit), a
  pull request from `pull_request`, an incident from `error_source`, and nothing from any
  trigger. Any other pair is refused when the file loads, naming both, so it fails where you
  wrote it rather than at 2am. A run started by hand (`forge automation run`, or `forge
  workflow start`) has no pull request or incident to give: a workflow that starts from one
  doesn't start, and says why. Forge opens no incidents yet (M7), so an incident's workflow
  starts from nothing yet.
- **No pull request runs its code in a check.** A run's branch starts at its event's commit,
  and a pull request's may be anyone's: a fork's, on a public repository. A `tests` or
  `regression_proof` check runs commands on it with no ask, in a sandbox that reads files
  anywhere on this Mac but Forge's data and reaches the network (§8.6), so an automation on
  `pull_request` that starts a workflow with one is refused when the file loads. Bot steps
  may run: their commands are ruled and asked about, and a pull request's text taints them.
  A glossary lint reads the diff and runs nothing. A pull request's commits are fetched as
  objects under no ref (`refs/pull/N/head` with no destination), so no `commit` trigger,
  which watches `refs/heads/`, sees them.
- **No `instruction`.** The workflow's file says what each step does (§9.2); an
  `instruction` beside `workflow` is refused rather than silently unused.
- **What its steps are told.** Each bot step is told what happened, in Forge's words ("card #3
  was made"), and what others wrote of it, fenced as theirs, as an automation's bot is; it's
  tainted as that bot would be. A workflow that starts from the card is given the card as a
  card's workflow is, not twice. What it was told is stored with the run; a step whose run's
  telling can't be read pauses the run rather than go on told less.
- **Its own work doesn't start it.** §9.1's "its own bot" becomes, for a workflow, its own
  workflow runs: an event a step of a workflow run it started caused (a commit forged makes of
  a step's work, a card a step makes, a step's run ending) doesn't start it again. Which
  automation started a workflow run is written down with it (migration 33), and the event's
  run leads to it. `skip_if_author` still names bots.
- **Its chain.** The workflow run is in the chain of the run that caused the event, one
  deeper, so §9.1's depth cap holds across it; its authorization is `standing_policy`.
- **Where it tells.** A workflow has no bot chat: what it starts, and why it didn't, is said
  in `#all`, where its runs tell too. One that can't start (a card that can't be worked, a
  workflow that works in a branch with no project) is written down as `refused`, said once a
  day, as every other reason an automation holds back.
- **Its guards.** `daily_tokens` counts what its workflow runs' steps used. Its circuit
  breaker counts failed runs; a workflow run doesn't fail, it pauses for you (§9.2), so
  nothing trips it: what counts as a workflow's failure is Onur's to say.

## Consequences

- A team rule that always allows a command (`cargo test`) lets a bot step run a pull
  request's code without asking, as it already does for an automation's bot on
  `pull_request`. The refusal above covers what forged runs itself, not what you allowed.

- A workflow automation on `on = "card"` starts from any card made, a bot's too: a bot's
  card in Backlog can start a workflow run without your request. §9.1 allows it (the
  automation is a file you trust), but it's the one way a bot's card starts work beside
  ADR 15's, and Onur should see the two together.
- What a workflow run started from is in its inputs as Forge's words, not as data: a later
  system step that needs the pull request (`wait_checks`, `merge`) reads its number, which is
  stored; an incident has nothing to store until M7.
