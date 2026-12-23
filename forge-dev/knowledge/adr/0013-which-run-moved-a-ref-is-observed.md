# 13. Which run moved a ref is observed by forged, not read from trailers

Date: 2026-12-19 · Status: accepted for 0.x, may change (Onur, 2026-12-22, with `candidate/0.1`)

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
net's), and keeps each ref, a branch or remote-tracking one or the worktree's `HEAD` (not a
tag: no event is a tag's), that the line left at another commit, as **moved by the run**
(`run_moves`), in the same write as the step's result. For a sandboxed run the listing after
is taken once its processes are stopped and what they planted is out, so nothing it started
moves a ref later; if what it planted can't be taken out, its moves aren't known.

A sandboxed line in a worktree Forge made (an automated run's snapshot) can't move your
repository's refs: they're in your checkout's `.git`, which the sandbox lets it read only.
Its refs aren't listed, and it isn't taken for a mover while its command runs: what moves
then is someone else's. (A crash in its command still marks it unsettled, since the store
doesn't know which runs were sandboxed; that errs toward fewer runs, until the next look.)

- **A commit event** (a branch at a commit) is caused by the run that moved that branch to
  that commit, if one did; **a pull-request event** that a new head makes (opened, updated),
  by the run that moved any ref to that head. A review, merge or close is the doing of who
  gave it, whoever moved the head: no run's. The run the event starts is that run's child,
  one deeper; the own-bot skip and `skip_if_author` go by that run's bot. A ref moved to a commit that was
  there already counts: a commit made by someone else that a bot fast-forwards a watched
  branch onto is that bot's event, and `skip_if_author` skips it.
- **While a command line runs**, its moves aren't written yet. forged keeps in memory which
  runs have a command running, until its result is written; the engine reads that after
  listing the branches and the pull requests, and in the transaction that starts runs, an event no written move
  explains is caused by such a run whose project shares the event's repository (worktrees
  and folders of one repository share its refs), the deepest if several.
- **If they can't be known** (forged stops while a command runs, the refs can't be read
  after it, or what it planted can't be taken out), the run is marked *unsettled*: on
  recovery after a crash for each run that was in `run_command`, else in the step's write.
  Until the first look of each kind (branches, pull requests) that began listing after the
  mark, an event of that kind no written move explains is caused by the deepest unsettled
  run of the repository. That look ends the mark for its kind, even if it saw nothing new,
  unless it couldn't read a project of that repository; a look reads all of a repository's
  refs if it reads any of its projects, and one it doesn't watch has nothing to tell.

## Consequences

- A chain through commits and pull requests is capped as one through cards, for sandboxed
  runs; an automated run or workflow step that commits can't start a new root by how it
  commits.
- An unsandboxed run (an interactive one, or a bot with `sandbox = "never"`) can leave a
  process that moves a ref after the listing: that event is a new root. Interactive runs
  are roots anyway; a `sandbox = "never"` bot in a workflow is Onur's call.
- A ref anyone moves in the repository while an unsandboxed command line runs (or one
  sandboxed in your checkout, `sandbox = "always"`) is recorded as that run's, not only
  suspected: a human's commit made then is skipped by the bot's own automations and counts
  toward the cap. That errs toward fewer automated runs, never more; whether it's
  acceptable is Onur's call. (`a_commit_while_your_bots_command_runs_is_taken_for_its`.)
- A ref left at a commit that was already somewhere counts: a bot that fetches or checks out
  a commit before a pull request is opened or updated to it is taken for that event's cause.
- Each look with something new reads each linked project's repository (one `git rev-parse`).
- A push of a commit the run moved no ref to, to a remote no remote-tracking ref follows (a
  URL), isn't seen: a pull request whose head it changes has no cause.
- A bot that moves a ref outside a command (an MCP server's push) isn't seen: as in M4,
  MCP tools that write to GitHub are outside this bound.
- `Forge-Run`/`Forge-Bot` trailers, if Forge writes them later, are for people to read,
  never for deciding.
