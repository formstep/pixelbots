# Forge

A team of AI bots that builds, tests, reviews and repairs software, controlled from your
terminal. Bots are defined by files in a Git repository (a *factory*); a daemon on your Mac runs
them, remembers everything, and survives crashes and restarts.

Status: milestones **M0 to M3** are done, and most of **M4 to M6** (automations, workflows,
first launch, setups, templates) is built and tested on this branch. Parts of it rest on
decisions not yet accepted (proposed ADRs), so their boxes in [PROGRESS.md](docs/PROGRESS.md)
stay open. See [the spec](docs/spec.md) §19.

## What works today

- `forged`, the daemon: one per Mac, many factories, SQLite with an event log, crash recovery
  (a run killed mid-reply resumes with `/resume`), started by launchd at login on macOS.
- The TUI (`forge`): channels and bot chats, replies streamed live to every open window, a
  board of cards (a card moved into Ready starts its bot), Waiting for everything that needs
  you, runs and their log, Files, a command palette (`/`) and your own `!` shell.
- Bots run in Claude Code on your own Claude subscription, with Forge's tools only, and change
  code in your checkout. Each command is parsed and checked part by part; a bot asks before
  what its rules don't allow (once, this run, this Mac, the team, or deny), and `never` wins.
  Destructive git commands are snapshotted first (`forge git restore`), and a bot's edit to the
  factory's files waits for you.
- Bots keep memories, leave each other notes and ask each other questions; a skill change, a
  glossary term or a decision a bot proposes is a diff you accept or reject. What a run read
  from outside marks it, and a marked run can't widen its permissions.
- MCP servers, local or remote with OAuth, their tools asked about like commands;
  `forge browser`, a headless Chrome per run; secrets kept in the Keychain and given only to
  the commands granted them.
- Automations on a commit, a pull request, a card or a schedule: once per event, one catch-up
  after sleep, switched off after repeated failures, commands sandboxed, asks shown as macOS
  notifications. A project connects to its GitHub repository for pull requests and checks.
- Workflows: a card in Ready can run one on a branch in a worktree of its own, with bot steps,
  test checks, gates you approve and a wording check; a killed daemon goes on at the same step.
- The first launch suggests bots for your project; a bot with a setup interviews you when you
  start it (`forge setup`); `/install <url>` previews a template in full and installs it
  uncommitted, its automations off.

Not yet: opening or merging pull requests (workflows stop before it), incidents and auto-merge
(M7, M8), a signed release with `forge upgrade`/`rollback`, and stopping the commands a killed
forged left running. See [AGENTS.md](AGENTS.md) to work on Forge.

## Try it

```sh
cargo build --release
export PATH="$PWD/target/release:$PATH"
claude                                    # once: log in to Claude Code
forge factory init ~/factories/acme       # optionally --model sonnet
cd ~/code/shop                            # your project's folder
forge project link shop .                 # bots work in this checkout
forge                                     # the TUI: pick your bots, then talk in #all
```

The first time it opens, Forge suggests bots for your project, reading its folder if you say
so; or pass `--bots all` to `factory init`.

Then read [the user guide](docs/guide/README.md): bots, asks, the board and automations,
connections, and what to do when something goes wrong.

No Claude Code? Before `forge factory init`, run
`export FORGE_NO_LAUNCHD=1 FORGE_CLAUDE=$PWD/target/release/forge-fake-claude` from the
repository: forged then starts in the background instead of as a login item, and its bots
answer without calling a model.

## Commands

| | |
|---|---|
| `forge` | the TUI |
| `forge status` | the daemon and its factories |
| `forge doctor` | what to fix in your setup |
| `forge me [handle]` | your handle, for bots to mention you |
| `forge say [-c channel] <text>` | post once, print the replies |
| `forge watch` | every event as it happens |
| `forge channel create` | make a channel |
| `forge runs` | recent runs |
| `forge run show/resume/cancel/discard <n>` | one run and its journal |
| `forge card list/show/create/edit/move/comment/search/boards` | the board's cards |
| `forge approval list/show/resolve/text/edit` | what waits on you |
| `forge memory list/search/add/edit/delete` | a bot's memories |
| `forge git snapshots/restore` | snapshots before bots' destructive git commands |
| `forge project list/link` | where your projects' checkouts are |
| `forge factory init/register/validate/reload/list` | factories |
| `forge secret set/list/delete` | secrets for bots' commands, kept in the Keychain |
| `forge mcp servers/tools/test/connect/disconnect` | MCP servers and their tools |
| `forge github connect/disconnect` | a project's repository on GitHub |
| `forge automation list/show/on/off/run/pause-all/resume-all` | automations on this Mac |
| `forge workflow list/runs/show/start/pause/resume/cancel` | workflows and their runs |
| `forge template preview/install/list/update` | templates |
| `forge setup [bot] [later]` | bots' setups |
| `forge daemon start/stop/restart/install/uninstall` | the daemon |

## Repository

`crates/` holds the Rust workspace, `docs/spec.md` the spec, and `forge-dev/` the factory whose
bots develop Forge itself, with the skills every change is written and reviewed against.
