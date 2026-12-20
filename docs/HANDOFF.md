# Handoff: continuing Forge

This file is for whoever picks up Forge next, most likely Claude Code working in this repository
on Onur's Mac. It says what exists, exactly where the last session stopped, how to work here,
and what needs Onur. Progress is tracked in [PROGRESS.md](PROGRESS.md); keep both files current
as you work.

## 1. What Forge is

A terminal app where a team of AI bots builds, tests, reviews, documents and repairs software,
controlled from a chat. A daemon (`forged`) on the Mac runs the bots and keeps everything in
SQLite; clients (`forge`: TUI and CLI) talk to it over a Unix socket. Bots, skills, channels,
automations and workflows are files in a Git repository called a *factory*.

**Sources of truth, in order:**

1. [docs/spec.md](spec.md): the specification (v2, final). Behavior is defined there. If code
   and spec disagree, the spec wins unless Onur says otherwise; propose spec changes, don't
   make them silently.
2. [forge-dev/knowledge/adr/](../forge-dev/knowledge/adr/): decisions made after the spec
   (0006 Claude Code runs the bots, 0007 bots browse with `forge browser`, 0008 secrets reach
   commands never bots, 0009 MCP connections are kept per server).
3. [AGENTS.md](../AGENTS.md) and the skills in [forge-dev/skills/](../forge-dev/skills/): how
   code is written and reviewed here.
4. [docs/design/](design/): HTML mockups of every TUI screen, and
   [design/concept.md](design/concept.md) (how cards, channels, runs and bots fit; awaiting
   Onur's decision, see PROGRESS "Needs you"). The spec decides behavior where they differ.

## 2. Pick up here (2026-12-19)

**Done:** M0, M0-verify, M1, M2 and M3 are ticked in PROGRESS.md. M3 was ticked once the
re-reads of its asks and secrets had no blockers (2e51db5 squashes `m3-fix`); what they left
is under "Follow-ups" in PROGRESS.md.

**In progress: M4 (automations and worktrees)**, on the branch `draft/m4-3`, in the worktree
`.claude/worktrees/m4`. Not merged. On it, besides the automations:

- GitHub: forged fetches a pull request's commits with the factory's token, which goes to git
  on file 3 through a credential helper of forged's own, never in the environment or the
  arguments; a project whose own config could send it elsewhere isn't given it (ADR 10).
- The sandbox keeps git's settings, hooks and other repositories out of a run's folder by name.
  What a command moves in whole, past the names, forged moves to a quarantine folder after it,
  before its own git or the next command runs, and what it can't read or move stops the folder
  (`platform/sandbox/planted.rs`, spec §8.6). Forge guarantees its own git (ADR 11, Onur's
  choice) by running it walled: a Seatbelt profile of its own lets it write only the run's
  folder and what git writes as it works in its repository, start only git and reach no
  network (`platform/sandbox/walled.rs`). Its git at a project's own path (fetches, trust
  checks, `worktree add`) isn't walled yet; ADR 11 lists each. For git you run in a run's folder
  the scan is best-effort; three ways past it are known and left for later.
  Forge removes a run's worktree itself, not by git: a folder at a time from `/`, none a
  link (`platform/beneath.rs`), with the data folder's real path found as forged starts, and
  only the project's own record of it. Four re-reads in a row found a way for the old
  removal to delete outside the sandbox; the M4 branch has each fixed and a test for it.

Next, in order:

1. **Onur merges M4** (`git merge --squash draft/m4-3` into `main`; never auto-merged: it
   changes the sandbox and the git safety net), and says where M4's leftovers go ("Needs you"
   in PROGRESS.md). `main` is merged in already. The review of the whole branch (four parts,
   2026-12-19) found six blockers, each fixed with a test that was shown to fail without the
   fix. Three re-reads of the fixes followed; the third found a blocker in one of them (a
   narrowed sandbox deny), now undone, and what they found is fixed the same way. What's left
   is under "The M4 review" in PROGRESS.md's follow-ups. The sandbox again refuses `touch .`
   and a `tar` with a `./` entry in a sandboxed run's folder (b4fa3e8 says why).
2. M5 (workflows and build-feature), on `draft/m5`, which starts from `draft/m4-3` (stacked:
   a change Onur asks for in M4 is made on `draft/m4-3` and merged forward; once M4 is
   squashed into `main`, `main` is merged into `draft/m5`). Built there so far (2026-12-19):
   workflow files, the engine that goes on from stored attempts (a killed forged resumes at
   its step), a worktree and branch per workflow run, forged committing each step's work (ADR
   14), `tests` checks in the sandbox, and `workflow.*` (start, list, runs, get_run, pause,
   resume, cancel), the worktree made by the engine's first look (so a card's transaction can
   start a run), a card in Ready starting its workflow, `forge workflow`, and lead's
   cards in Ready (ADR 15, proposed; no bot has its rule until Onur accepts), automations
   that start a workflow (ADR 16, proposed; none on `pull_request` may start one whose check
   would run a pull request's code), and the board's workflows in the TUI (`space` pauses a
   card's workflow run, `/workflow` names a card's), and gates (ADR 17, proposed: a step
   `action = "approve"` that only your answer in Waiting passes), and the wording check (ADR 18,
   proposed: `glossary_lint` reads the factory glossary's `Avoid` column against the branch's
   diff), and a bot's brief as a proposal you accept (ADR 19, proposed: `propose_brief`, by
   its own rule, which no bot has yet; accepting makes `knowledge/briefs/<name>.md`). The
   build-feature workflow runs from a card in Ready to its `pr` step with the fake model.
   PROGRESS.md's M5 entry says what each is tested by and what's left; what the spec leaves
   open is under "Needs you". What's left of M5 waits on Onur: pushing (ADR 14) for `open_pr`,
   `merge` and `revert`, and with it `wait_checks` and the watch; giving lead its
   `ready_card` and `propose_brief` rules (ADR 15, ADR 19); and the designer gate (ADR 17).
3. M6 (first launch, setup, templates, retro), on `draft/m6`, which starts from `draft/m5`
   (stacked the same way). Started 2026-12-19 with templates, as ADR 21 (proposed) says: what a
   template may hold, `template.toml` and `forge.lock` (`forge_core::template`), and a factory
   that loads its installed templates from `templates/<name>/`, their automations off on every
   Mac until switched on; forged reading a template's commit (fetched from `https://`, or
   read in place on this Mac by a walled git), and `template.preview`/`template.install`/
   `template.list`, `forge template preview|install|list` and the TUI's `/install` form with
   `p`, which narrows a bot's permissions before it's installed and nothing else
   (`forge_core::config::narrowed`), and updating one (ADR 26, proposed: `template.update` and
   `forge template update`, file by file, never merging lines; the TUI has no `/update` yet).
   First launch (ADR 22,
   proposed): the `starter` template as files in forge-core, `starter.suggest` (reads your
   project only with your yes, bounded: `forge_core::launch`) and `starter.add`, and the TUI's
   form in `#all` while a factory has no bots (`/starter` opens it again). Setup routines
   (ADR 23), domain-expert's proposals (ADR 24) and retros as automations on a card coming
   into Done (ADR 25) followed; PROGRESS.md's M6 entry says what's left of each.

**Forge building Forge (2026-12-19).** With Onur's OK (no token cap), the forge-dev bots run
in the real Claude Code on cards from PROGRESS.md's follow-ups, in a Forge apart from his:
`/Users/onur/git/forge-dogfood` (`env.sh` sets its home, `bin/` holds its build, `forge/` is
the clone they work in, on the branch `dogfood-run`). Every bot commit is read, gated in the
clone, then cherry-picked onto `draft/m6`; the author line is Onur's, as the clone's git says.
What Onur should know:

- Bot commits on `draft/m6`: 53f36a3, 878fc2d, 9d0d279, 38c3897, 244d740, ca9e31d, d8f451d,
  870c12c, ee98f55, 36eda02, c8e1542, c282a67, e6765da, 066d69b, a980412, 8279014, 959ecfb,
  f92e9b4, ddf3d5a, ca1b8b3 (committed by the operator: its card had lost its text), f364591
  (its review fixes), ff9c1a5 (its scenario raced the automations' first look: e39b534),
  be33502, 4e706f5, 1a45a2b (ADR 27's first card), d2b56fd, 0f43346, 19af458 (board tests moved
  out of a file past 1000 lines), 3a3b1c4, 9f314dd, 666ec15, 9cc978c, e830096 (ADR 27's last
  card and its fix), 847ddb3, 0413d2a (card #47: what's cut at 24 rows says so, or is listed),
  f3e28ff (card #48: the user guide), d76ba26 (the operator's correction to it; its body wrongly says
  that a bot with no `ready_card` rule asks: it's refused, and the guide says it right), 64e1a45
  (card #51: the chat and the approval card, sketched and checked by
  designer; the reviewer bot didn't review it, the operator read it whole), 57f31de (the operator's
  test for it: an ask is never drawn as markup), af268b1 and 4667ba0 (card #54: the rest of Markdown
  in the chat, sketched by designer, and what reviewer found in it), 10104e3 and 1aa43ab (the operator's
  tests for it: a line set in on purpose is no heading, and a table ends a stray comment), 943ce1d
  (card #49: the sidebar keeps the open chat in view), 548c092 (the operator's test for it: a
  sidebar too low for the counts still draws the open chat), a20dabe (card
  #50: Settings and Files reach every row at 80×24) ca79e8e (the operator's: the last file by
  folder hides no row) and 4b7fb2e (the operator's tests for card #50), 5f3886c (card #55: scrolling
  up loads a chat's older messages) and e533759 (the operator's
  tests for it), 064b985 (card #56: a letter with thousands of marks is measured in time with its
  length) and 9b47880 (its time limit), b43b061 (card #57: a test's wait that runs out lists what
  came instead; the card stays open), 2a753c2 (card #58: a shell lists interrupted runs and starts a
  workflow on its card's project) and 3943025 (the operator's test for it), edb2ca5 (card #59: an
  empty group of files says so on its heading's row), cbdd9fa (card #60: a run stopped before its
  session said anything starts it afresh), 7be04d3 and 285a60c (card #65: `/new-channel`
  shows an example to copy), 4939e00 and 7b28798 (card #63: a call to Chrome has a time limit),
  573d072 and 8dcdb7b (card #70: the Runs screen always shows its details; the second is
  designer's three fixes to the first) and 3f895a4 (the operator's split of `drawn.rs`, which
  they took past 1000 lines).
  The bots run the `draft/m6` line plus the unmerged
  `feat/bot-search-edit` tools. forge-dev's reviewer reviews a developer's commit when the
  developer asks (one re-review per card); the operator approves those asks. In a card
  comment the operator writes a bot's name without `@`: a mention from you starts that bot at once
  (spec §6.2), beside whatever runs in the same checkout.
- forge-dev has a `designer` (Onur, 2026-12-20): it decides how the TUI's screens look and work,
  with the impeccable skill and `PRODUCT.md` and `DESIGN.md` at the root. It never edits files
  (`write = "never"`): it sketches, `developer` builds, it checks. A card about a screen goes as
  two: the sketch to designer, then the build to developer, blocked by the first. A card's run
  isn't given the card's comments, so the operator puts the sketch in the build card's text. The
  two ask each other questions and leave notes with no ask; developer's `@designer` for the check
  waits in Waiting. Impeccable is in whole, with its launcher, which downloads a program into
  `~/.impeccable` and runs it: an ask for a command that names `impeccable` is only Onur's to
  allow, never the operator's. Deny it, and the run goes on without.
- The dogfood forged predates schema 36 (`card_comments.tainted`), a one-way migration: copy
  its `home` (the database) before putting a newer build in `bin/`, and build it from 18887af
  or later, whose migration 36 counts a bot's older comments as tainted. A copy of its
  database migrated cleanly with that build.
- The TUI in Onur's Terminal tab is the client from before the merge of the confirm line.
- Cards for him: #19 (the redactor blanks `GIT_CONFIG_KEY_n` values in a bot's commands, so
  two scenarios fail in every bot's run; the bots now report "the two #19 failures" without
  naming them, so the clone's gate, run without that environment, is the only real check) and
  #20 (a completed run's card: green or muted), both in Backlog.
- Secrets code changed on `draft/m6` (spec §22.2, for Onur's review, never auto-merged):
  5be082f and 05eed4e (`forge-core/src/redact.rs`): a `.env` value a bot writes can no longer
  uncover or confirm a kept secret. 05eed4e also changes three asserts in `forged/src/log.rs`
  and `forged/src/mcp/tests.rs`: a kept bearer token now shows as `[redacted]`, not `Bearer
  [redacted]`. A `.env` value can still probe another `.env` value; that's in PROGRESS.md under
  Needs you.
- After a kill, forged can resume a run's Claude Code session while the `claude` the killed
  forged started is still going: the chaos soak saw two fake `claude`s save one session at
  once (a follow-up in PROGRESS.md). Any fix lands in `sessions.rs` or `runs/claude.rs`, code
  that decides what bots may do: Onur's.
- Same root, wider: a SIGKILL leaves every command forged started going, and the next forged
  doesn't reap stale process groups as spec §14.1 says (not built). A cut command writes on
  after forged marked it unknown, and a cut-off check runs again beside its first run
  (`workflow_chaos.rs` shows both; a Needs-you entry asks whether I build the reaper in
  `runner.rs` and `platform/process.rs`).
- Approval 40 was denied: a developer's report quoted `` `@developer @qa` `` and Forge asked to
  start qa (a Needs-you entry in PROGRESS.md: a mention in backticks).
- gate84 once failed `remote::talking::a_server_that_asks_without_end_is_hung_up_on`
  (forge-mcp); it passed on every run since.
- Who moves a finished card to Done on forge-dev: so far the operator, after the review and the
  gate; moving it starts the next card blocked by it.

**Also waiting, apart from M4:** `feat/bot-search-edit` (worktree `.claude/worktrees/bot-tools`,
off `main`) gives bots `search_files` and `edit_file` (ADR 12), the first two of the dogfooding
gaps in PROGRESS.md's follow-ups. It's for Onur to accept and merge: it changes what bots may
do. A trial merge with `draft/m4-3` (2026-12-18) conflicts only
in `Cargo.lock` and `crates/forged/Cargo.toml`, where each adds a dependency, beside what M4
already conflicts in with `main` (`runner.rs`, `runner/tests.rs`, PROGRESS.md); `runs/agent.rs`,
`tools/command.rs`, `tools/questions.rs` and `workspace.rs` merge cleanly. Both add ADRs (M4
has 10 and 11, this 12).

**Waiting for Onur** (PROGRESS.md "Needs you"): merging M4 and where what it leaves goes; ADR 13
(M5's first slice: which run moved a ref, observed by forged); ADR 14 (forged, not the step's
bot, commits a workflow step's work, and the token for its push); ADR 15 (lead's
cards in Ready), ADR 16 (an automation that starts a workflow), ADR 17 (gates), ADR 18 (the
wording check), ADR 19 (a bot's brief as a proposal) and ADR 20 (the regression proof); ADR 21
(installing a template, M6), ADR 22 (first launch), ADR 23 (setups), ADR 24 (a bot's glossary
term or decision as a proposal), ADR 25 (retros), ADR 26 (updating a template) and ADR 34 (a
lock, so no program inherits a connection Forge is accepting); six
things M5's workflows need that the spec doesn't say (the avoid list, `regression_proof`'s
test, gates, which workflow a card starts, pushing, a workflow run in the TUI); two
Forge homes on one Mac both counting as its automation host; a planted rebase's `exec` lines;
a kept secret that is a program's name (§16.2); and the earlier ones listed there.

## 3. How to work here

Read [AGENTS.md](../AGENTS.md) first; it's binding. In short:

1. **Before writing code**, read the spec sections the work touches and
   [forge-rust-style](../forge-dev/skills/forge-rust-style/SKILL.md). Open the
   pragmatic-rust-guidelines and rust-best-practices references that matter for the change.
2. **Work in vertical slices.** For each slice:
   1. Write or extend the test that shows the behavior. Scenario tests drive the real daemon
      through `forge::Client`; its bots run in the fake `claude`, whose model turns the test
      scripts.
   2. Make it pass.
   3. Simplify.
3. **Check every slice:**
   ```sh
   export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH
   export FORGE_HOME=$(mktemp -d) FORGE_NO_LAUNCHD=1   # the browser tests start Chrome
   cargo fmt --all --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   ```
   `bash scripts/check.sh` runs these and the rest (file size, the oldest Rust, cargo-deny), sets the
   two variables itself, and is what a commit for `main` has to pass.
   Never test in a worktree under `/tmp` or `/private/tmp`: Forge starts no program from a
   temporary folder, so tests with a stand-in `git` run the real one, which asks github.com with
   a made-up token. After moving a worktree, `cargo clean`: built tests keep its old path.
   The workspace takes several minutes. Run it in the background, and don't edit crates while
   it builds.
4. **Toggle every refusal:**
   - Break the check, show the test that covers it fails, restore it.
   - If no test can catch a refusal, record it in PROGRESS Follow-ups with why. For example,
     headless Chrome already denies downloads in a created context, so Forge's own deny stays
     as belt and braces.
   - If a toggle makes a wait hang (the browser gate's `settled()`), run a targeted test, not
     the whole suite.
   - Never remove or weaken a test for something Forge refuses.
5. **Commit locally** after each verified slice:
   - Use Conventional Commits, with a body that says why (`fix(forged): …`), and the co-author
     line your session's instructions give.
   - Stage explicit paths, never `.claude/worktrees/`.
   - Never push, force-push, amend or rewrite history unless Onur asks.
6. **Review before closing a milestone:**
   - Run the
     [thermo-nuclear-code-quality-review](../forge-dev/skills/thermo-nuclear-code-quality-review/SKILL.md)
     skill on the milestone's commits (`git diff <milestone-start>..HEAD`), with four
     reviewers, one per part.
   - Fix what they block, then have the fixes re-read.
   - A milestone ticks only when every reviewer says no blockers.
7. **Then the [observer pass](trials/observer.md)**, from outside Forge:
   - `forge-dogfood/observe.sh` (what the bots did, read-only);
   - the logs;
   - the [newcomer trial](trials/newcomer.md) on a release build;
   - the TUI's shots beside `docs/design/`.

   The observer pass doesn't hold the milestone's tick; what it finds goes to PROGRESS.md's
   follow-ups. Only its newcomer trial runs real Claude Code, approved 2026-12-15 within the
   shared cap of 3M tokens a day.
8. **Update [PROGRESS.md](PROGRESS.md):**
   - tick what's done, with the commit;
   - add follow-ups you found;
   - move anything that needs Onur to *Needs you*, with exactly what's needed.
9. **Keep docs true:**
   - README's "what works";
   - this file's section 2;
   - the glossary ([forge-dev/knowledge/GLOSSARY.md](../forge-dev/knowledge/GLOSSARY.md)) for
     new terms;
   - an ADR for any decision the spec doesn't already make.

A flaky test is a finding. Before calling it fixed, loop it under load: 4 at once, 20 rounds,
with the test binary from `target/debug/deps`. The tainted-browser test, for example, went
from 6 failures in 80 (a tunnel kept open) to 8 in 80 (Chrome's icon fetch), and then passed
80 of 80 once both were fixed.

### Safety while developing

- **Never touch the Forge Onur uses:**
  - Run development daemons with a temporary home:
    `export FORGE_HOME=$(mktemp -d) FORGE_NO_LAUNCHD=1`. Without `FORGE_NO_LAUNCHD=1`, `forge`
    installs a login item on macOS; don't, unless Onur asks.
  - Don't read or change `~/Library/Application Support/forge`,
    `~/Library/LaunchAgents/local.forge.forged.plist` or the Keychain entries under the service
    `forge`.
  - Never run `forge secret …` against his daemon.
  - A daemon with a `FORGE_HOME` (or `--data-dir`) keeps secrets in files in that home and
    never uses the Keychain. Only the installed Forge, in its default home, does.
  - Stop the daemons you start (`forge daemon stop` with the same `FORGE_HOME`), and only
    those.
- **Don't spend Onur's Claude subscription without his OK:**
  - Develop with the fake `claude`: `export FORGE_CLAUDE=$PWD/target/debug/forge-fake-claude`
    after `cargo build --bins` (`FORGE_FAKE_DELAY_MS` sets its speed).
  - Tests with the real Claude Code are opt-in: `FORGE_LIVE_CLAUDE=1 cargo test -- --ignored
    live_`.
  - Never call a paid model API, and never use `claude --chrome` for bots.
- **Tests must not write to Onur's folders or open a real browser.** The one exception: the
  browser tests start the installed headless Chrome with throwaway profiles.
- **`/Users/onur/git/formstep`** may be read, never changed.
- **The code that limits bots** changes only with a test for every case it refuses, and is
  never auto-merged. Never delete or weaken a deny test to make something pass (spec §22.2).
  That code is:
  - `forge-core`'s permissions, command parser and git classifier;
  - the command runner;
  - how sessions start and what their tokens reach (`forged/src/{server,sessions,bridge}.rs`,
    `runs/claude.rs`);
  - `forged/src/platform*`;
  - trust and secrets;
  - the browser gate (`forged/src/browser/proxy.rs`);
  - `forge-proto`.
- **Keep private things private:** Onur's email, and what `claude auth status` prints. Never
  commit secrets.

### Testing the TUI

Render tests use ratatui's `TestBackend` (see `crates/forge/src/tui/view/`). For end-to-end
checks against a real daemon, `scripts/drive_tui.py` runs `forge` in a pseudo-terminal, types
keys and prints the screen (`pip install pyte`):

```sh
python3 scripts/drive_tui.py target/debug/forge "@developer hi" "\r" "\r" "wait:3" "show:after reply"
```

To compare the TUI with the design canvas (`docs/design/`), `scripts/tui_shots.sh <folder>`
runs a scripted bot through a throwaway daemon. It saves each screen as HTML, and as PNG when
Google Chrome is installed (set `PYTHON` to an interpreter with pyte).

## 4. Architecture map

```text
crates/
  forge-proto/   protocol (version 12): methods (methods.rs, methods/tests.rs refuse unknown
                 fields), wire codec, paths, MCP and secrets types (mcp.rs)
  forge-core/    ids, config (config.rs + config/{schema,load,load/mcp,guarded}.rs), command
                 parser, permission engine (permissions.rs: commands, files, board, MCP tools),
                 git classifier (git.rs + git/), trust decisions, approvals and asks
                 (approval.rs), budgets, redaction (redact.rs), text you'd see (text.rs:
                 hides, unseen), where a credential may go (address.rs: keeps_secrets, on
                 `url`), browser commands and page URLs (browser.rs), secret names and grants
                 (secret.rs), run states, authorization, mentions, digests
  forge-store/   Store actor, migrations, one module per table (runs, steps, approvals,
                 run_grants, the board's tables, MCP tools and trust in mcp.rs, …)
  forge-llm/     chat types, the fake model, serving it to the fake `claude`
  forge-mcp/     MCP client on rmcp: connection.rs (stdio and Streamable HTTP; refuses a
                 credential to an address that isn't https or loopback), child.rs (a local
                 server's process group), supervisor.rs (instances, restarts with backoff,
                 the stop fence), tool.rs (tools and their hashes), auth.rs (OAuth:
                 registration, PKCE, refresh), fake.rs + fake/ (the fake server, stdio and
                 HTTP, with OAuth)
  forged/        daemon.rs (registry, drain, background work), host.rs (one factory),
                 runs.rs + runs/{agent,agent/{gate,mcp,board,questions},claude,session,
                 journal,budgets,replies,trust,opening}.rs, tools.rs + tools/{files,command,
                 command/{browser,given},mcp,questions}.rs, runner.rs, permits.rs, asks.rs,
                 redaction.rs, browser.rs + browser/{chrome,cdp,page,proxy,proxy/tests,tests}.rs
                 (a headless Chrome per run; proxy.rs is the gate: the page context's proxy
                 notes and refuses, Chrome's own refuses everything), mcp.rs + mcp/{kept,
                 sign_ins,trust,tests}.rs (transport, `/connect`, trust asks), rpc.rs + rpc/,
                 platform/{secrets,login_env,…}.rs (the Keychain or a files store), server.rs,
                 sessions.rs, bridge.rs, trust.rs, git.rs, workspace.rs, local.rs, board.rs
  forge/         client.rs, text.rs (clean: escape stripping), asks.rs, cmd/ (CLI: mcp,
                 approvals, admin, …), tui.rs + tui/ (app, keys, board, waiting, secrets,
                 composer, completion, panes, mouse, view/…)
  forge-testkit/ factory fixtures
forge-dev/       the factory whose bots develop Forge (spec §22): bots, skills, glossary, ADRs
docs/            spec.md, HANDOFF.md, PROGRESS.md, design/, trials/
```

Patterns to keep:

- **State changes go through `FactoryHost::write`**: one transaction, events appended in it,
  subscribers woken after commit. Subscribers read the log, never the broadcast, so nothing is
  lost or reordered.
- **A tool's result and the taint it brings commit together**, and whatever a run must do now
  that it's tainted (its browser gate closes) happens right after that commit.
- **Store rows become protocol types only in `forged/src/rpc.rs`** (and its submodules).
- **The TUI is state + effects:** `tui/app.rs` and `tui/keys.rs` are pure (messages in,
  effects out) and unit-tested; `tui.rs` performs effects and owns the terminal and socket.
- **Time and ids are injected** (`Clock`, `IdGen` in forge-core) in core logic.
- **What you OK is what the model reads:** an ask shows every field an OK covers
  (`McpServer::settings` names each field, so a new one doesn't compile until it's shown).

## 5. Known gaps and debt

- The database schema is a subset of spec Appendix A; tables are added with each milestone
  through new migrations (never edit an existing migration).
- The protocol is version 12; `forge` and `forged` of different builds refuse each other at
  hello, so update both.
- Slash commands live in one table, `forge::tui::commands::COMMANDS`: the palette lists it and
  Enter runs from it. A new command goes there, and only once it works.
- **Factory-file trust (spec §8.6)**:
  - It covers `forge.toml`, each `bots/*/bot.toml`, `policies/*.toml`, `automations/**`,
    `workflows/**`, `mcp/servers.toml` and `channels.toml`.
  - A change applies by itself only when the file matches the factory's last commit.
  - Forms that write these files record what they write as trusted (`factory_files::trust`).
  - Edits are noticed at the next load; there's no file watcher yet.
- The `!` shell sets the TUI aside and runs your command on your own terminal under
  `script(1)`, like `:!` in vim.
- An `always` answer keeps the program plus up to two subcommand words, or the exact command
  when there's no subcommand word. A factory policy `ask` can't be lifted by any grant.
- Git: `forge-core/src/git/options.rs` is generated by `scripts/git_options.py`; regenerate it
  after a git upgrade and review the diff.
- MCP (both in Follow-ups):
  - a running server instance isn't matched to an edited or removed entry until a connect, a
    disconnect or a restart;
  - per-run instances started outside a run aren't stopped by a run's end.
- The browser: Chrome may add features that dial out from every context. The idle test
  (`a_page_on_this_mac_taints_nothing_however_long_it_is_open`) is what notices. If it fails
  after a Chrome update, find the feature with a proxy probe and add it to `--disable-features`
  in `browser/chrome.rs`; the two so far are `PreconnectToSearch` and `AimEnabled`.
- PROGRESS.md's Follow-ups section is long. Read it before starting a milestone: some items
  belong to it.

## 6. Decisions that belong to Onur

Don't decide these; ask, and until answered build the spec's defaults behind a setting:

1. Auto-merge earned and limited (spec §9.5) vs. merge whenever all checks pass (§21.1).
2. Seatbelt sandbox for automated commands vs. no sandbox (§21.2).
3. forged merges and reverts (ops only reports) vs. the ops bot merging (§21.3).

Also ask before:

- pushing anywhere. The repo is github.com/formstep/forge, private, with only `main` (Onur's choice,
  2026-12-20); the drafts stay here. He wants GitHub Actions off and Formstep's way instead:
  `scripts/check.sh` by hand on the exact commit, which `ci.yml` only calls. `main` went up twice
  on his yes, last as 495f76c;
- spending on model APIs;
- adding a dependency with a non-permissive license;
- changing the spec's behavior.

Everything else waiting on him is under "Needs you" in PROGRESS.md, among it:

- the browser's behaviour;
- secrets being stricter than the spec;
- `forge-core` depending on `url`;
- the concept doc.

## 7. The goal

Paste this in Claude Code, ideally in auto mode so turns run unattended, from this repo:

```text
/goal Build Forge 1.0 as specified in docs/spec.md, following docs/HANDOFF.md and AGENTS.md, until every item in docs/PROGRESS.md from M0-verify through GA is either ticked or listed under "Needs you" with exactly what Onur must provide. Tick an item only after showing in this session that `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` exit 0 with it in place, and, for the last item of a milestone, that the milestone's "usable when" scenario test passes and the thermo-nuclear-code-quality-review skill found no blockers in the milestone's changes. Commit locally after each ticked item; never push or rewrite history. Never remove or weaken a test for something Forge refuses. Develop with FORGE_HOME set to a temporary folder and FORGE_NO_LAUNCHD=1; never touch Onur's real Forge data, login item or Keychain entries, and never call a paid model API. Don't decide the three open questions in spec §21; build the spec's defaults behind a setting and list the question under "Needs you". When a milestone is done, print its section of docs/PROGRESS.md.
```

The goal ends when the checklist is done or everything left needs Onur. A new session starts at
§2 "Pick up here": finish M3's review first, then go on to M4. If a usage limit pauses it,
resume with `claude --continue`. To work one milestone at a time instead, replace "from
M0-verify through GA" with one milestone name.
