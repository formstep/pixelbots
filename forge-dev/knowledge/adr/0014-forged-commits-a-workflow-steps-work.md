# 14. forged commits a workflow step's work; the step's bot doesn't

Date: 2026-12-19 · Status: proposed (M5); changes the sandbox's reach and the git safety net,
so Onur's to accept

## Context

A workflow run that changes code works in a worktree on its own branch
(`forge/<workflow>-<n>`), made from the triggering commit, and ends as a pull request; its
steps share that worktree (spec §7.1, §9.2). Each step's bot runs sandboxed, as every
automated run does. A worktree's refs, objects and index are in your repository's `.git`,
and the sandbox keeps your repository, all of it, from a bot's commands (`37cfbb4`). So a
step's bot can't commit: `git commit` fails on `.git/worktrees/<id>/index.lock`.

Three ways for a step's work to become commits on the branch:

- **Let the bot's sandbox write the repository**: its objects, its own branch's ref and log,
  and its worktree's folder in `.git`. A bot's commands would then write into your
  repository, whose objects and refs your git reads, and the policy would have to tell its
  own branch from yours by path, packed refs and all.
- **A clone per workflow run** in Forge's data, with its own `.git` the sandbox already lets
  git write. That leaves the worktree the spec names, copies the objects (or borrows them
  with `alternates`; never hardlinks, since a hardlinked object file is your repository's
  file), and the branch reaches your repository only through GitHub.
- **forged commits.** The bot changes files; when its step ends, forged's own git, walled as
  it is when it saves a snapshot (ADR 11), commits what changed on the branch.

## Decision

The third.

- forged makes the run's worktree with its own git, hooks off:
  `worktree add -b forge/<workflow>-<n> <folder> <commit>`.
- A bot step's run works in it (`workspace = "branch"`), sandboxed. Its git reads work; a
  git command that would write the repository is refused at the gate, saying forged commits
  the step's work when it ends. The test of each refusal is in the gate's tests.
- When a bot step's run completes, forged commits everything in the worktree (`add -A`,
  `commit`) as the step's bot, with a message forged writes: the step, the workflow run, and
  `Forge-Run`/`Forge-Bot` trailers for people (never trusted, ADR 13). If nothing changed,
  there's no commit. The commit is written to the log as intended before it runs and as done
  after (§16.4); on restart, an intended commit is checked against the branch before it's
  made again. The branch's move is written to `run_moves` for the step's run, so an event
  of that commit is caused by it, and the depth cap holds along it.
- An attempt that fails is undone before the next one: forged saves what it left as a
  snapshot (`refs/forge/snapshots/`), then puts the worktree back at the branch's commit.
- `open_pr` pushes the branch to `origin` with forged's git, the factory's GitHub token
  handed over as for its fetches (through a pipe to a credential helper that gives it only to
  GitHub over https; never in an environment or an argument), then opens the pull request
  through GitHub's API.

## Consequences

- No bot command ever writes your repository; the sandbox stays as it is.
- Which run made a workflow commit is known by construction, not observed.
- A bot can't shape its commits: one per step, with forged's message. A step that needs git
  history (a rebase, an amend) can't be a bot step.
- The token goes to `git push` too, which the answer to ADR 10 (fetching only) didn't cover.

## Needs Onur

1. This decision over the other two.
2. The GitHub token for forged's `git push` of a workflow's branch, as for its fetches.
