# Handoff: continuing Forge

This file is for whoever picks up Forge next, most likely Claude Code working in this repository
on Onur's Mac. It says what exists, how to work here, what to build next and what needs Onur.
Progress is tracked in [PROGRESS.md](PROGRESS.md); keep both files current as you work.

## 1. What Forge is

A terminal app where a team of AI bots builds, tests, reviews, documents and repairs software,
controlled from a chat. A daemon (`forged`) on the Mac runs the bots and keeps everything in
SQLite; clients (`forge`: TUI and CLI) talk to it over a Unix socket. Bots, skills, channels,
automations and workflows are files in a Git repository called a *factory*.

**Sources of truth, in order:**

1. [docs/spec.md](spec.md): the specification (v2, final). Behavior is defined there. If code
   and spec disagree, the spec wins unless Onur says otherwise; propose spec changes, don't
   make them silently.
2. [forge-dev/knowledge/adr/](../forge-dev/knowledge/adr/): decisions made after the spec.
3. [AGENTS.md](../AGENTS.md) and the skills in [forge-dev/skills/](../forge-dev/skills/): how
   code is written and reviewed here.
4. [docs/design/](design/): HTML mockups of every TUI screen (open them in a browser). They
   show the intended look; the spec decides behavior where they differ.

The spec, a decision log (*Spec decisions*) and the original v1.0 spec also live in the
claude.ai project "tbot". The repo copy of the spec is the one to keep up to date.

## 2. Where things stand (2026-12-15)

**M1 (bots that change code safely) is done** (Onur accepted the git safety net with two listed
gaps on 2026-12-15; reviews 8 and 9 closed it). **Dogfooding has begun**: Forge's own bots work
on Forge in `/Users/onur/git/forge-dogfood` (a release build in `bin/`, its own `home/`, a clone
in `forge/` where the bots work; `source env.sh` first; see its README and DOGFOOD-LOG.md). Their
commits are reviewed and cherry-picked here; anything on the spec §22.2 list waits for Onur.
Bots there run in real Claude Code on Onur's subscription, capped by forge-dev's budgets. A
newcomer trial runs there too (`newcomer/`, its own home; LOG.md): someone new to software
factories asks for a bakery website; its findings were fixed or are in PROGRESS.md. Streamed
replies carry a reply number, so clients never match replies by their text.
**M2 (workspace)** is under way: the board is on main, and so are custom channels (`/new-channel`
writes `channels.toml`; a bot reads only the channels it's in) and the slash command palette
(`/`, from the one command table in `tui/commands.rs`).
Bots run in Claude Code (below) with Forge's tools: files, and commands through the runner and
the permission engine (team rules, personal grants, run grants, factory policies, `never`
wins). An ask holds the bot's call open until you answer (once, this run, always here, always
for the team, deny; the command editable), the git safety net refuses what a snapshot can't
undo and keeps what a git command lost, command output is redacted, runs have budgets,
factory files apply only when trusted, your `!` shell can be shared with bots, and the runs
screen has a log. Seven reviews of M1 ran (PROGRESS.md). Snapshots now come from the
repository's state (`forged/src/git/state.rs`): every local ref, stash entry and branch
reflog is recorded before a git write, and what it lost is kept after; the corpus scenario
`scenarios/backstop.rs` replays every earlier reviewer's command. The seventh review found
losses older than that design: shallow fetches are refused, and two gaps Onur accepted are
ignored tests in `scenarios/review7.rs`. The TUI
was polished to match the design canvas; `scripts/tui_shots.sh` takes screenshots to compare.
Its layout follows the terminal's size (60×20 and up; `tui/panes.rs`), the sidebar's edge drags
with the mouse (`tui/mouse.rs`; `/mouse` gives the mouse back), and one completion list above
the composer completes `/` commands and their arguments, `@` mentions and `!` shell lines
(`tui/completion.rs`, `tui/shell/complete.rs`: read-only, on this Mac, never sent to forged).
The milestone's scenario is `m1_bots_change_code_safely`. 579 tests pass on macOS (2 ignored
for review 7, plus the live Claude Code test).

**M0 (daemon and chat)** is everything on the spec's M0 list:

- `forged`: one process, many factories, socket at `~/Library/Application Support/forge/forged.sock`
  (0600, peer UID check, protocol version handshake), single-instance lock, SQLite per factory
  with migrations and backups, event log with replay-then-live subscriptions, config snapshots,
  run journal (steps started/finished/unknown), crash recovery (running runs become
  *interrupted*, unfinished steps *unknown*), clean shutdown suspends runs and they resume by
  themselves, `/doctor` checks.
- Models (since M1, ADR 0006): bots run in Claude Code on Onur's Claude subscription. forged
  launches a headless `claude -p` session per run with Claude Code's own tools off and Forge's
  tools as its only MCP server (`forged mcp`, with a token per session); Forge has no agent
  loop or model API client. `forge.toml` may name a model (`sonnet`, `opus`). A fake `claude`
  (`forge-fake-claude`, `FORGE_CLAUDE`) runs the fake model for tests and trying Forge.
- `forge` TUI: header with screens and the waiting count, sidebar with channels and bot chats
  (a spark per bot that turns while it works, name and status), `esc` then arrows to move
  between screens and chats, streamed replies in every open window, a confirm line before an
  @mention starts a bot (the daemon's `channel.preview` says who and which model), runs screen
  with resume/discard, `/doctor`, reconnects when forged restarts.
- `forge` CLI: `status`, `doctor`, `say`, `watch`, `runs`, `run show/resume/cancel/discard`,
  `factory init/register/validate/reload/list`, `secret set/list/delete`,
  `daemon start/stop/restart/install/uninstall`. On macOS, the first `forge` command installs
  forged as a launchd LaunchAgent (`local.forge.forged`, KeepAlive, at login).
- `crates/forged/tests/survives_kill.rs`: two clients stream the same reply, `kill -9`
  mid-reply, the run comes back interrupted with its step unknown, resume completes it; a
  bot's session dies with a killed daemon. Clippy is clean at `-D warnings` with the pedantic
  set.

**Not yet seen:** launchd restarting forged after `kill -9` on the Mac ("Needs you" in
PROGRESS.md). The real Claude Code was checked with `haiku` (a call held 150 s); bots haven't
done real work in it yet.

## 3. How to work here

Read [AGENTS.md](../AGENTS.md) first; it's binding. In short:

1. **Before writing code**, read the spec sections the work touches and
   [forge-rust-style](../forge-dev/skills/forge-rust-style/SKILL.md). Open the
   pragmatic-rust-guidelines and rust-best-practices references that matter for the change.
2. **Work in vertical slices.** For each slice: write or extend the test that shows the
   behavior (scenario tests drive the real daemon through `forge::Client`; its bots run in the
   fake `claude`, whose model turns the test scripts), make it pass, then simplify.
3. **Check every slice:**
   ```sh
   cargo fmt --all
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   ```
4. **Commit locally** after each verified slice, in Conventional Commits with a body that says
   why (`feat(forged): run commands through the permission engine`). Never push, force-push or
   rewrite history unless Onur asks.
5. **Review before closing a milestone:** run the
   [thermo-nuclear-code-quality-review](../forge-dev/skills/thermo-nuclear-code-quality-review/SKILL.md)
   skill on the milestone's commits (`git diff <milestone-start>..HEAD`) and fix what it blocks.
6. **Update [PROGRESS.md](PROGRESS.md)**: tick what's done (with the commit), add follow-ups you
   found, move anything that needs Onur to *Needs you* with exactly what's needed.
7. **Keep docs true:** README's "what works", this file's section 2, the glossary for new
   terms, an ADR for any decision the spec doesn't already make.

### Safety while developing

- **Never touch the Forge Onur uses.** Run development daemons with a temporary home:
  `export FORGE_HOME=$(mktemp -d) FORGE_NO_LAUNCHD=1`. Without `FORGE_NO_LAUNCHD=1`, `forge`
  installs a login item on macOS; don't, unless Onur asks. Don't read or change
  `~/Library/Application Support/forge`, `~/Library/LaunchAgents/local.forge.forged.plist` or the
  Keychain entries under the service `forge`. A daemon with a `FORGE_HOME` (or `--data-dir`)
  keeps secrets in files in that home and never uses the Keychain; only the installed Forge,
  in its default home, does.
- **Don't spend Onur's Claude subscription without his OK.** Develop with the fake `claude`:
  `export FORGE_CLAUDE=$PWD/target/debug/forge-fake-claude` after `cargo build --bins`
  (`FORGE_FAKE_DELAY_MS` sets its speed). Tests with the real Claude Code are opt-in
  (`FORGE_LIVE_CLAUDE=1`, a few cents with `haiku`).
- **The code that limits bots** (`forge-core` permissions, command parser and git classifier,
  the command runner, how sessions start and what their tokens reach (`forged/src/{server,
  sessions,bridge}.rs`, `runs/claude.rs`), `forged/src/platform*`, trust, secrets,
  `forge-proto`) changes only with a test for every case it refuses; never delete or weaken a
  deny test to make something pass (spec §22.2).
- Stop daemons you start (`forge daemon stop` with the same `FORGE_HOME`).

### Testing the TUI

Render tests use ratatui's `TestBackend` (see `crates/forge/src/tui/view/`). For end-to-end
checks against a real daemon, `scripts/drive_tui.py` runs `forge` in a pseudo-terminal, types
keys and prints the screen (`pip install pyte`):

```sh
python3 scripts/drive_tui.py target/debug/forge "@developer hi" "\r" "\r" "wait:3" "show:after reply"
```

To compare the TUI with the design canvas (`docs/design/`), `scripts/tui_shots.sh <folder>`
runs a scripted bot through a throwaway daemon and saves each screen as HTML, and as PNG when
Google Chrome is installed (set `PYTHON` to an interpreter with pyte).

## 4. Architecture map

```text
crates/
  forge-proto/   protocol: methods (methods.rs), wire codec (wire.rs), paths (paths.rs)
  forge-core/    ids, config (config.rs + config/{schema,load,guarded,duration}.rs), command
                 parser (command.rs), permission engine (permissions.rs), the git classifier
                 (git.rs classify, git/: args.rs reading options, options.rs the generated
                 table, refusals.rs, destructive.rs, fetch.rs refspecs given and configured,
                 refname.rs ref names as the disk takes them), factory-file trust decisions
                 (trust.rs), approvals and their asks (approval.rs), budgets (budget.rs),
                 redaction (redact.rs), run states
                 (run.rs), authorization (authz.rs), mentions (chat.rs), digests (digest.rs)
  forge-store/   Store actor (lib.rs), migrations.rs, one module per table: events, channels,
                 messages, runs, steps, counters, snapshots, approvals, run_grants,
                 permission_decisions, factory_files, git_snapshots, file_changes,
                 run_messages
  forge-llm/     chat types and the Provider trait (lib.rs), the fake model (fake.rs) and
                 serving it over a socket to the fake `claude` (remote.rs)
  forge-mcp/     placeholder for M3
  forged/        main.rs, lib.rs (run), daemon.rs (registry, drain), host.rs (one factory: store,
                 config, live runs, event wake-ups), runs.rs + runs/{agent,budgets,journal}.rs
                 (a run and its permission gate), runs/claude.rs (launching and reading a
                 Claude Code session), runs/session.rs (driving a run through its session,
                 holding calls for asks), runs/replies.rs (numbering a run's replies),
                 sessions.rs (session tokens), bridge.rs (`forged
                 mcp`), bin/forge-fake-claude.rs, tools.rs + tools/{files,command}.rs,
                 runner.rs (running a command line), workspace.rs (paths checked on disk),
                 permits.rs (rules in force), asks.rs (permission asks in words), redaction.rs,
                 context.rs (what a session starts from), server.rs, rpc.rs +
                 rpc/{daemon,factory,chat,channels,runs,projects,git,secrets,approvals,
                 tools}.rs and
                 rpc/approvals/{permission,budget,trust}.rs, platform/{lock,secrets,login_env,
                 process,realpath}.rs, starter.rs, trust.rs (factory-file trust, checked before
                 every load), git.rs (forced git settings, what a fetch reads from your
                 config) and git/snapshot.rs (snapshots, restore), local.rs
                 (`local.toml`: projects, personal grants)
  forge/         lib: client.rs, text.rs (escape stripping), asks.rs (asks in words). bin:
                 main.rs, launch.rs, cmd/ (CLI), replies.rs (which reply a streamed piece or
                 stored message is, for both clients), render.rs, tui.rs + tui/{app,screens,channels,
                 composer,keys,keys/{asks,palette,nav,hints},commands,view,view/{palette,avatar},
                 theme,log,shell}.rs
  forge-testkit/ factory fixtures
forge-dev/       the factory whose bots will develop Forge (spec §22): bots, skills, glossary, ADRs
docs/            spec.md, HANDOFF.md, PROGRESS.md, design/
```

Patterns to keep:

- **State changes go through `FactoryHost::write`**: one transaction, events appended in it,
  subscribers woken after commit. Subscribers read the log, never the broadcast, so nothing is
  lost or reordered.
- **Store rows become protocol types only in `forged/src/rpc.rs`** (and its submodules).
- **The TUI is state + effects:** `tui/app.rs` and `tui/keys.rs` are pure (messages in,
  effects out) and unit-tested; `tui.rs` performs effects and owns the terminal and socket.
- **Time and ids are injected** (`Clock`, `IdGen` in forge-core) in core logic.

Where M2 starts: the board (new tables per spec Appendix A, `rpc/board.rs`, a Board screen in
the TUI), then the Waiting screen, which lists every pending approval (`approval.list` already
serves them, typed per kind: permission, budget, trust, proposal). Proposals accepted there are
the first Forge form that writes guarded factory files, so they must record what they write as
trusted (`factory_files::trust`, source `you`).

## 5. Known gaps and debt

- The database schema is a subset of spec Appendix A; tables are added with each milestone
  through new migrations (never edit an existing migration).
- Messages have a visibility (`all` or `humans`), used so far only by `!` shell output. Your
  shell output is stored with trust `external` (spec §16.1 counts logs as external), so once
  taint lands a run reacting to it is tainted. A run reads its channel only if its bot is a
  member (`Factory::is_member`); otherwise only the message that asked it. `channels.toml`
  isn't trust-guarded (under "Needs you" in PROGRESS).
- Slash commands live in one table, `forge::tui::commands::COMMANDS`: the palette lists it and
  Enter runs from it. A new command goes there, and only once it works.
- Run budgets add `budgets.tool_timeout` to `forge.toml` (default `"10m"`) and a `[budgets]`
  section to `bot.toml`; the spec's example `forge.toml` doesn't show them yet. Time spent
  running is saved when a drive ends, so a crash loses the time of the drive it stopped.
- Factory-file trust (spec §8.6) covers `forge.toml`, each `bots/*/bot.toml`, `policies/*.toml`,
  `automations/**`, `workflows/**` and `mcp/servers.toml`. The first load of a factory trusts
  what's there (so does the first load after upgrading); after that a change applies by itself
  only when the file matches the factory's last commit (HEAD, not the index), and a deletion
  only when the file came from a commit and HEAD dropped it. A factory that isn't a git repo
  (as `factory init` leaves it) asks about every change. The only Forge form that writes these
  files today is `factory init`, covered by the first load; M2's proposals screen must trust
  what it writes (`factory_files::trust`, source `you`). Edits are noticed at the next load
  (`forge factory reload`, a daemon start, answering a trust ask); there's no file watcher yet.
  Note that a command allowed to edit `bot.toml` in a factory checkout could also commit it,
  which the spec's rule lets through; the factory being a privilege boundary is what stops bots.
- The `!` shell sets the TUI aside and runs your command on your own terminal under
  `script(1)` (a PTY that keeps a copy), like `:!` in vim, rather than in a pane inside the TUI.
  Interactive programs work; ⏎ brings the TUI back.
- A permission ask answered "always for the team" leaves a pending proposal and a run grant;
  the proposal reaches `bot.toml` only once M2 builds the proposals screen. Until then other
  runs keep asking.
- An `always` answer keeps the program plus up to two subcommand words (`npx playwright test
  …`), or the exact command when there's no subcommand word (`rm -rf target`). A factory policy
  `ask` can't be lifted by any grant, so those asks offer only once or deny. An edited command
  can be allowed once or denied only (listed under "Needs you" in PROGRESS).
- The protocol is version 5 (a permission ask's `target` may be a card or a comment a bot would
  write); `forge` and `forged` of different builds refuse each other at hello, so update both.
- Git: `forge-core/src/git/` reads a command's options against a table of every option git
  lists for each command (`options.rs`, generated by `scripts/git_options.py`; regenerate it
  after a git upgrade and review the diff). The table says which options are refused, which
  name a file git opens (checked on disk in `forged/src/tools/command.rs`), and an option it
  doesn't know is asked about. Each refusal has a test in `git/tests.rs`, including every
  refused option of the table in every spelling.
- Factory trust: when a linked project can reach the factory's repository, the last commit
  isn't trusted by itself (`forged/src/trust.rs`, `Commits`).

## 6. Decisions that belong to Onur

Don't decide these; ask, and until answered build the spec's defaults behind a setting:

1. Auto-merge earned and limited (spec §9.5) vs. merge whenever all checks pass (§21.1).
2. Seatbelt sandbox for automated commands vs. no sandbox (§21.2).
3. forged merges and reverts (ops only reports) vs. the ops bot merging (§21.3).

Also ask before: pushing anywhere, creating a GitHub repo, spending on model APIs, adding a
dependency with a non-permissive license, changing the spec's behavior.

## 7. The goal

Paste this in Claude Code, ideally in auto mode so turns run unattended, from this repo:

```text
/goal Build Forge 1.0 as specified in docs/spec.md, following docs/HANDOFF.md and AGENTS.md, until every item in docs/PROGRESS.md from M0-verify through GA is either ticked or listed under "Needs you" with exactly what Onur must provide. Tick an item only after showing in this session that `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` exit 0 with it in place, and, for the last item of a milestone, that the milestone's "usable when" scenario test passes and the thermo-nuclear-code-quality-review skill found no blockers in the milestone's changes. Commit locally after each ticked item; never push or rewrite history. Never remove or weaken a test for something Forge refuses. Develop with FORGE_HOME set to a temporary folder and FORGE_NO_LAUNCHD=1; never touch Onur's real Forge data, login item or Keychain entries, and never call a paid model API. Don't decide the three open questions in spec §21; build the spec's defaults behind a setting and list the question under "Needs you". When a milestone is done, print its section of docs/PROGRESS.md.
```

The goal ends when the checklist is done or everything left needs Onur. If a usage limit
pauses it, resume the session with `claude --continue` and it picks up the goal again. To work
one milestone at a time instead, replace "from M0-verify through GA" with one milestone name.
