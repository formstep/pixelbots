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

## 2. Where things stand (2026-12-14)

**M0 (daemon and chat) is built.** Everything on the spec's M0 list exists:

- `forged`: one process, many factories, socket at `~/Library/Application Support/forge/forged.sock`
  (0600, peer UID check, protocol version handshake), single-instance lock, SQLite per factory
  with migrations and backups, event log with replay-then-live subscriptions, config snapshots,
  run journal (steps started/finished/unknown), crash recovery (running runs become
  *interrupted*, unfinished steps *unknown*), clean shutdown suspends runs and they resume by
  themselves, `/doctor` checks.
- Model providers: an OpenAI-compatible streaming adapter configured for xAI (`model = "grok"`
  resolves to `grok-latest`), key from the Keychain (`forge secret set xai`) or
  `XAI_API_KEY`; a fake provider for tests and trying Forge without a key.
- `forge` TUI: header with screens and the waiting count, sidebar with channels and bot chats
  (one-line avatar and status), streamed replies in every open window, a confirm line before an
  @mention starts a bot (the daemon's `channel.preview` says who and which model), runs screen
  with resume/discard, `/doctor`, reconnects when forged restarts.
- `forge` CLI: `status`, `doctor`, `say`, `watch`, `runs`, `run show/resume/cancel/discard`,
  `factory init/register/validate/reload/list`, `secret set/list/delete`,
  `daemon start/stop/restart/install/uninstall`. On macOS, the first `forge` command installs
  forged as a launchd LaunchAgent (`local.forge.forged`, KeepAlive, at login).
- 82 tests, including `crates/forged/tests/survives_kill.rs`: two clients stream the same
  reply, `kill -9` mid-reply, the run comes back interrupted with its step unknown, resume
  completes it. Clippy is clean at `-D warnings` with the pedantic set.

**Verified only partly:** built and tested on Linux in a cloud workspace; on the Mac, the
build (including Keychain and launchd code) compiled, but tests weren't seen passing there, the
real xAI API was never called, and launchd restarting forged after `kill -9` wasn't watched.
These are the first items in PROGRESS.md.

## 3. How to work here

Read [AGENTS.md](../AGENTS.md) first; it's binding. In short:

1. **Before writing code**, read the spec sections the work touches and
   [forge-rust-style](../forge-dev/skills/forge-rust-style/SKILL.md). Open the
   pragmatic-rust-guidelines and rust-best-practices references that matter for the change.
2. **Work in vertical slices.** For each slice: write or extend the test that shows the
   behavior (scenario tests drive the real daemon through `forge::Client`, with the fake
   provider scripting model turns), make it pass, then simplify.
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
  Keychain entries under the service `forge`.
- **No paid model calls without Onur's OK.** Use the fake provider (`provider = "fake"`,
  `FORGE_FAKE_DELAY_MS` sets its speed). Live xAI checks are opt-in.
- **The code that limits bots** (`forge-core` permissions and command parser,
  `forged/src/platform*`, trust, secrets, `forge-proto`) changes only with a test for every
  case it refuses; never delete or weaken a deny test to make something pass (spec §22.2).
- Stop daemons you start (`forge daemon stop` with the same `FORGE_HOME`).

### Testing the TUI

Render tests use ratatui's `TestBackend` (see `crates/forge/src/tui/view.rs`). For end-to-end
checks against a real daemon, `scripts/drive_tui.py` runs `forge` in a pseudo-terminal, types
keys and prints the screen (`pip install pyte`):

```sh
python3 scripts/drive_tui.py target/debug/forge "@developer hi" "\r" "\r" "wait:3" "show:after reply"
```

## 4. Architecture map

```text
crates/
  forge-proto/   protocol: methods (methods.rs), wire codec (wire.rs), paths (paths.rs)
  forge-core/    ids, config (config.rs + config/{schema,load,duration}.rs), command parser
                 (command.rs), permission engine (permissions.rs), run states (run.rs),
                 authorization (authz.rs), mentions (chat.rs)
  forge-store/   Store actor (lib.rs), migrations.rs, one module per table: events, channels,
                 messages, runs, steps, counters, snapshots
  forge-llm/     Provider trait (lib.rs), OpenAI-compatible adapter (openai.rs), SSE (sse.rs),
                 fake provider (fake.rs)
  forge-mcp/     placeholder for M3
  forged/        main.rs, lib.rs (run), daemon.rs (registry, drain), host.rs (one factory: store,
                 config, live runs, event wake-ups), runs.rs (driving a run), context.rs (what a
                 model turn sees), providers.rs, server.rs (socket, hello, subscriptions),
                 rpc.rs + rpc/{daemon,factory,chat,runs,secrets}.rs, platform/{lock,secrets}.rs,
                 starter.rs (the `factory init` team), trust.rs (factory-file trust, checked
                 before every load), git.rs (forced git settings, snapshots, what HEAD holds)
  forge/         lib: client.rs, text.rs (escape stripping). bin: main.rs, launch.rs (launchd /
                 background start), cmd/ (CLI), render.rs (CLI output), tui.rs + tui/{app,keys,
                 view,theme}.rs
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

Where M1 starts: tool calling in `forge-llm` (the adapter streams text only today), then the
agent loop in `forged/src/runs.rs` (a run is one model turn today), then tools under a new
`forged/src/tools/` module, with permission checks from `forge-core::permissions` and asks
stored as approvals (new tables per spec Appendix A).

## 5. Known gaps and debt

- The database schema is a subset of spec Appendix A; tables are added with each milestone
  through new migrations (never edit an existing migration).
- Messages have a visibility (`all` or `humans`), used so far only by `!` shell output. Your
  shell output is stored with trust `external` (spec §16.1 counts logs as external), so once
  taint lands a run reacting to it is tainted.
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
- Avatars beside messages are one line; the spec asks for three-line avatars (§17.4).
- A permission ask answered "always for the team" leaves a pending proposal and a run grant;
  the proposal reaches `bot.toml` only once M2 builds the proposals screen. Until then other
  runs keep asking.
- An `always` answer keeps the program plus up to two subcommand words (`npx playwright test
  …`), or the exact command when there's no subcommand word (`rm -rf target`). A factory policy
  `ask` can't be lifted by any grant, so those asks offer only once or deny.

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
