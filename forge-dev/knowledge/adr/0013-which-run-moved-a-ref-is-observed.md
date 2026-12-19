# 13. Which run moved a ref is observed by forged, not read from trailers

Date: 2026-12-19 · Status: proposed (M5); changes the git safety net, so Onur's to accept

## Context

Automations skip events caused by their own bot and by the bots `skip_if_author` names, and a
run an event starts is a child of the run that caused it, so the depth cap (3, spec §9.1)
holds along a chain of runs. For card and run events forged knows the run. For commit and
pull-request events it didn't: M4 took a commit's `Forge-Run` trailer at first, but anyone
can write one, so a bot could start a chain as a new root, or make an automation skip a
human's commit (the M4 review; `aab55a1` took it out). Since then those events have no
cause, and a chain of them is bounded only because an automated run may not commit or push.
In M5 workflow steps commit, so that bound is gone.

Three ways to know which run did it:

- **Trailers or an identity Forge writes** (`Forge-Run`, a committer name). Anyone writes
  either: a bot can leave one off, or put another run's on, and so can a human.
- **Watching git's words.** The safety net already reads around each pipeline whose words may
  change the repository. A script, `make`, or a hook that commits isn't one; and a command
  whose words name an old commit (`branch x <sha>`, `reset`, a fast-forward to a fetched
  commit) makes no new commit but moves a ref, and who left a ref where it is is what an
  event's cause is.
- **Observing the refs around every command line** of a run with a repository, whatever its
  words.

## Decision

The third. forged lists the refs of the run's repository before each command line runs and
after it ends (one `for-each-ref` each, at the run's root, by the same git as the safety
net's), and keeps each ref, a branch, tag or remote-tracking one or the worktree's `HEAD`,
that the line left at another commit, as **moved by the run** (`run_moves`), in the same write
as the step's result. For a sandboxed run the listing after is taken once its processes are
stopped and what they planted is out, so nothing it started moves a ref later.

- **A commit event** (a branch at a commit) is caused by the run that moved that branch to
  that commit, if one did; **a pull-request event**, by the run that moved any ref to the
  pull request's head. The run the event starts is that run's child, one deeper; the
  own-bot skip and `skip_if_author` go by that run's bot. A ref moved to a commit that was
  there already counts: a commit made by someone else that a bot fast-forwards a watched
  branch onto is that bot's event, and `skip_if_author` skips it.
- **While a command line runs**, its moves aren't written yet. forged keeps in memory which
  runs have a command running, until its result is written; the engine reads that after
  listing the branches, and in the transaction that starts runs, an event no written move
  explains is caused by such a run whose project shares the event's repository (worktrees
  and folders of one repository share its refs), the deepest if several.
- **If they can't be known** (forged stops while a command runs, or the refs can't be read
  after it), the run is marked *unsettled*: on recovery after a crash for each run that was
  in a tool, else in the step's write. Until a look at its repository's branches, and one
  at its pull requests, that listed after the mark have each taken what moved, an event of
  that kind no written move explains is caused by the deepest unsettled run of the
  repository.

## Consequences

- A chain through commits and pull requests is capped as one through cards, for sandboxed
  runs; an automated run or workflow step that commits can't start a new root by how it
  commits.
- An unsandboxed run (an interactive one, or a bot with `sandbox = "never"`) can leave a
  process that moves a ref after the listing: that event is a new root. Interactive runs
  are roots anyway; a `sandbox = "never"` bot in a workflow is Onur's call.
- A human's commit made in the same repository while a bot's command runs (worktrees share
  refs) is taken for that run's: it counts toward the cap and is skipped as the bot's. That
  errs toward fewer automated runs, never more. So does a run in a copy of a project (an
  automated run's snapshot), which is taken by the project's repository.
- Each look with something new reads each linked project's repository (one `git rev-parse`).
- A push of a commit the run moved no ref to, to a remote no remote-tracking ref follows (a
  URL), isn't seen: a pull request whose head it changes has no cause.
- A bot that moves a ref outside a command (an MCP server's push) isn't seen: as in M4,
  MCP tools that write to GitHub are outside this bound.
- `Forge-Run`/`Forge-Bot` trailers, if Forge writes them later, are for people to read,
  never for deciding.
