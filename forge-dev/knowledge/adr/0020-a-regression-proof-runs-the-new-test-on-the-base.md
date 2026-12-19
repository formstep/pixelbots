# 20. A regression proof runs the new test on the base and on the head

Date: 2026-12-19 · Status: proposed (M5); fills in what spec §16.3 and Appendix B leave open,
so Onur's to accept or change

## Context

Spec §16.3: "the new test must fail on the commit before the fix and pass after it". Appendix
B's heal-incident has `fix` (developer), then `regression` (qa, writes the test), then the
check `prove` (`run = "regression_proof"`, "forged runs the new test on the base and on the
fix", `needs = ["regression"]`, `on_fail = "retry:fix"`); M7's acceptance says "a PR whose new
test fails on the base and passes on the head". Nothing says which test is the new one, what
runs it, or what "fails" means. Since the test is written after the fix, the commit before the
fix has no new test: commands run on that commit alone prove nothing (a missing test file fails
for free, and a name filter that matches nothing passes).

## Decision

- **The commands are the team's.** The step names them, as a `tests` check does:
  `commands = ["cargo test --test regressions"]`. A step with none can't be checked (the run
  pauses and asks you); a command line is never taken from a bot's outputs.
- **The new test is what the steps the check needs committed.** forged commits each step's
  work (ADR 14) and keeps each passed attempt's commit and parent; the new test is every path
  those commits touched, over every passed attempt of each step in `needs` (after a
  `retry:fix`, the newest attempt alone may not hold the test file), of those the base and the
  head differ on (a file a later step deleted again is in neither). A check that needs no step
  has no new test to find: the run pauses and asks you.
- **Base and head.** The head is the commit the run's branch is at; the base is the commit the
  branch started from (`base_sha`), before every step's work.
- **Three runs, in the run's worktree, sandboxed as a `tests` check's commands are.**
  1. The base alone: the commands must pass. A base that fails without the new test would
     "prove" any test.
  2. The base with the new test's paths as they are on the head (and those the head deleted,
     deleted): the commands must fail, with an exit code that isn't zero.
  3. The head: the commands must pass.
- **It fails closed.** Passing on the base with the new test, failing on the head, or no new
  test at all fails the step (its `on_fail` says what's next); the text says which run said
  what, since the bot retrying is told it. A run that timed out, was stopped or couldn't start
  is no failure of the test: the step can't be checked, and the run pauses and asks you. So
  does a base that fails alone.
- **No ref moves.** The base runs put the worktree's files at the base without moving the
  branch (`git read-tree -u --reset`), so a forged stopped in between finds the branch at the
  head and runs the same attempt again; after the last run the worktree is put back to the
  head.

## Consequences

- A test in a file the fix also changed (Rust's `#[cfg(test)]` module in the same file, say)
  brings the fix with it onto the base, so it passes there and the proof fails: a false
  failure, never a false proof. The failure says so; a team that writes such tests puts the
  regression test in a file of its own.
- On the base with the new test, any exit code but zero counts as the test failing: a test
  that doesn't compile there (it calls what the fix added) "fails" there too. That is a
  proof the fix is needed, not that the test checks the bug; a team that wants the second
  writes the test against what the base has.
- The check runs the commands three times; a long suite triples its time. The team's
  `commands` should run the regression tests, not the whole suite.
- §9.5 counts this proof toward auto-merge (M8): a proof that can pass only when the test is
  new, fails without the fix and passes with it, is what that rule needs.
