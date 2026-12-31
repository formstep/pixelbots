# Handoff: continuing Forge

This file is for whoever picks up Forge next, most likely Claude Code working in this repository
on Onur's Mac. It says where things stand, how to work here, and what needs Onur. Progress is
tracked in [PROGRESS.md](PROGRESS.md). Keep both files current and short: what git, an ADR or
`DOGFOOD-LOG.md` already records doesn't belong here.

## 1. What Forge is

A terminal app where a team of AI bots builds, tests, reviews, documents and repairs software,
controlled from a chat. A daemon (`forged`) on the Mac runs the bots and keeps everything in
SQLite; clients (`forge`: TUI and CLI) talk to it over a Unix socket. Bots, skills, routines
and workflows are files in a Git repository called a *factory*; projects, with their chat and
board, are in SQLite (ADR 46).

**Sources of truth, in order:**

1. [docs/spec.md](spec.md): the specification. If code and spec disagree, the spec wins unless
   Onur says otherwise; propose spec changes, don't make them silently.
2. [forge/knowledge/adr/](../forge/knowledge/adr/): decisions made after the spec. Each
   says whether it's accepted or proposed; a proposed one is built but waits for Onur.
3. [AGENTS.md](../AGENTS.md) and the skills in [forge/skills/](../forge/skills/): how
   code is written and reviewed here.
4. [docs/design/](design/): HTML mockups of the TUI's screens. The spec decides where they
   differ.

## 2. Pick up here (2026-12-30)

**Branches.** Work goes on in `dogfood-run`, checked out in `.dogfood/forge`: each card's branch
`forge/card-N` is merged there once its work is reviewed. `main` on Onur's Mac follows it, at commits on
which the whole `scripts/check.sh` passed ([AGENTS.md](../AGENTS.md), "Before a merge into main"). GitHub's
`main` is 9d880efa; pushing stays Onur's to ask for each time. How the bots' Forge is run is below, from
"A new build for the dogfood" on.

The branches below are from before that, on Onur's Mac only, and each entry says how things stood on its day:

- `draft/m6`: work went on here then, in the worktree `.claude/worktrees/m4` (named before the branch
  moved). It started again from `main` on 2026-12-22, bots' search and edit tools included, and held
  the review and cleanup of the whole codebase, which went into `main` on 2026-12-23 by Onur's yes
  ("Needs you" in PROGRESS.md has its open questions). What watching the bots found went in the same
  day by another (725a6083, then 53645172 with cards #88 and #91), two changes to the code that
  limits bots with it (1bf6c851, d200058e). `draft/m7` will conflict with it. Since 4db8966e, which
  `main` has on Onur's Mac, it holds the Forge extension (ADR 37) and fixes to unlinking a project,
  both waiting for Onur's yes; most of it is code that limits bots.
- `feat/reader-acts`: **bots click and type on the sites you switch on in the Forge extension** (ADR
  43, 2026-12-24), from `main` at 9d880efa, in the worktree `.claude/worktrees/reader-acts`. It
  waits for Onur's yes ("Needs you" in PROGRESS.md) and changes the code that limits bots.
  `scripts/try_reader.py` and its `--steer` try the extension in a throwaway Chrome.
- `feat/bots-change-you-ask`: **read-only Forge, built for the board** (ADR 38; in `main` on
  Onur's Mac since 2026-12-23, by his yes to merging it; its worktree is
  `.claude/worktrees/autonomy`). Bots move and edit cards (`move_card`, `edit_card`,
  protocol 19); one prompt sits at the foot of every screen, the chat's own included, and `⇧tab`
  hides it; the board's `<`/`>`, `a`, `e`, `@` and `/new-card`, `/move`, `/assign` are gone. It
  holds `feat/tui-polish` (the footer and the mouse), `design/read-only-forge` (ADR 38,
  `PRODUCT.md`, the mockups) and `feat/page-prompt`, so those three need no merge of their own.
  It changes the code that limits bots; "Needs you" in PROGRESS.md has the points Onur hasn't
  answered one by one. A factory made before it has none of the three rules in lead's
  `bot.toml`: without `move_card` and `edit_card` each move or edit asks, and without `ready_card`
  a move that starts work is refused, not asked (both driven with the fake `claude`). This
  factory's own lead (`forge/bots/lead/bot.toml`) has none of them and wasn't changed.
- `feat/board-columns`: **each board's own columns** (ADR 39, accepted 2026-12-24; protocol 20),
  in the worktree `.claude/worktrees/working-once`. The project names them (ADR 46), `move_card` and
  routines go by their ids, the board screen shows as many as fit. With it: the arrows go on
  navigating when Waiting opens, `#7` in a chat is a link whichever linked project's board has the
  card, and the bar beside the prompt is gone. It changes the code that limits bots, so it waits for
  Onur's yes to `main` ("Needs you" in PROGRESS.md). A bot can't propose other columns yet:
  `docs/design/board-columns/AskColumns.html` draws how it would.
- `feat/forge-folder`: this factory's folder is `forge/`, no longer `forge-dev/` (ADR 36; its id
  stays). In `main` since 2026-12-23, and the dogfood follows it.
- `docs/relay-and-ios-spec`: **the iPhone app and Forge Relay** (ADR 42, accepted 2026-12-24): both
  specs, the design and its 73 mockups, and two bots, `ios-designer` and `ios-developer`. In `main`
  by Onur's yes of that day. What's built and what comes next is in PROGRESS.md, "Forge on the
  iPhone". The factory that serves this folder asks to trust the changed bots.
- `cleanup/*`: the branches that work was done on, all in `main`; their worktrees are gone.
- `draft/m7`: M7 so far (a Sentry error opens an incident), in `.claude/worktrees/m7`. It merges
  `draft/m6` now and then (last at 3ff1316) and keeps M7's entries in its own copies of this file
  and PROGRESS.md: in a conflict on them, take `draft/m6`'s and add M7's entries back. Its
  ADR 32 is still in `forge-dev/`: a merge with `forge/` puts it there and asks you to confirm.
- In `main` already, kept until Onur says to delete them: `draft/m4-3`, `draft/m5`, `candidate/0.1`,
  `feat/bot-search-edit`, `feat/budgets-skip-cached`, `fix/inherited-descriptors`. And
  `feat/unshared-descriptors`, whose change is in as 28e129e.
- Set aside: `feat/update-form` (words for `/update` in the TUI, one work-in-progress commit).

**Forge building Forge.** With Onur's OK (no token cap since 2026-12-19), forge-dev's bots run
in the real Claude Code on cards from forge-dev's board, in a Forge apart from Onur's: `.dogfood/`
in this repository (ADR 66; `~/git/forge-dogfood` until 2026-12-30). `forge dogfood` opens it and
`forge dogfood <command>` runs a command there; until Onur's installed `forge` has that command,
it's `.dogfood/bin/forge dogfood`. `forge/` in it is the checkout the bots' cards come into (branch
`dogfood-run`: `main`, what's been built since, and its own model line in `forge.toml`), and
`operator/` has the operator's scripts and `DOGFOOD-LOG.md`, newest last. Tell Onur before bots
start, and keep their TUI open in a tab of the Claude app's Terminal panel.

**Build storage.** Keep each checkout's target separate. Dev and test builds reuse
compiled dependencies with incremental compilation off. The operator copy of
[forge_storage.py](../scripts/forge_storage.py) is in `.dogfood/operator/`.
Run `python3 -I operator/forge_storage.py "$PWD"` from `.dogfood` to report size. With `--trim`, above 64 GiB of compiler caches or below 100 GiB
free, it clears the oldest unlocked operator caches idle for 48 hours, stopping
when both conditions clear. It counts live bot caches but never trims them.
If pressure remains, check active cards and report it before starting more builds.
Call it with `--backup NAME` before an install. It skips generated Cargo,
SwiftPM and Xcode output and verifies the live database snapshot. Never purge
existing backups as a build cleanup step.

**Per-bot models.** In chat, use `:model @reviewer codex gpt-6.3-astra` or
`:model @developer claude sonnet`. Use a bot id, not its display name.
`:model @reviewer` shows the effective choice and `:model @reviewer default`
returns to inheritance. Each bot has one optional local pin per factory.
It applies at start or resume only when the explicit factory provider matches.
Changing provider or restoring factory defaults leaves other-provider pins
inactive. Bot commands never start runs and never change another bot's choice.

The loop, per card:

1. Moving a card to Done starts the next card blocked by it at once, even beside a run working
   in the same checkout. Don't move one while another run works there.
2. Answer the bots' asks as Onur (`forge approval list`, `forge approval resolve N once`). Not
   these, which wait for Onur: anything touching the code that limits bots (§3, "Safety"), and
   any command that names `impeccable`.
3. A card about a screen goes as two: `designer` sketches (it never edits files; it works from
   the impeccable skill and `PRODUCT.md` and `DESIGN.md` at the root), `developer` builds,
   designer checks. A run that Ready starts isn't given what's written on its card, so put the sketch in the build card's
   text. The two ask each other questions without an ask; developer's `@designer` for the check
   waits in Waiting. On a card, write a bot's name without `@`: your mention starts it. On a card in
   progress or in review any comment starts the card's bot.
4. Judge the work by the clone's diff, not the bot's last words. Read it whole, break each
   check it adds and see a test fail, then run the gate: `scripts/check.sh` on the exact commit
   in the `.claude/worktrees/check` worktree.
5. Cherry-pick onto `draft/m6` with your own tests or fixes, merge `draft/m6` into
   `dogfood-run`, put a new release build in `bin/`, move the card to Done, log it.

**Is it ready? Yes, for Onur's daily use** (2026-12-22, at 3abee87). Onur's goal was to go on until
Forge is ready for production and to let a Fable agent decide. The judge set the bar at "0.x, ready
for Onur's daily use": built from source, forged as the login item, bots in the real Claude Code,
and the user guide's "Where it stands" saying what that is and isn't for. It said ready once Onur
had tried the installed Forge on their Mac; the first entry under "Needs you" in PROGRESS.md says
what they tried and what nobody has seen yet. That installed Forge runs a403bf8a, `main` with the
cleanup, since 2026-12-23, when Onur asked for it; never touch it unless they ask.

Now (2026-12-23): Onur asked to have the bots watched, with a status about every ten minutes, and
what's found fixed without asking first. #85, #82 (what came of `⏎` in Settings stands on its own
line), #88 (the same for `space` and `r` on Runs' routines tab) and #91 are built, checked and
Done; the bots run on Opus 5.6. In Backlog: #20 is Onur's; #89 is about cards a card's text names.
Ask 256 (designer's #78, an easier-to-read chat) was only marked seen: which of its six screens
become cards is Onur's to say.

The TUI's look is the operator's, not the bots': Onur asked for it on 2026-12-21, after OpenCode, and
it's on `draft/m6` from bb0d4ec on. `scripts/tui_pages.sh` draws every screen from the tests'
fixtures; DESIGN.md has the rules (one margin, solid lines, one lit bar). Designer has checked
all of it; its last two changes to the board's boxes are in.

A new build for the dogfood: merge the checked commit into `dogfood-run` in `.dogfood/forge`, back up
(above), then `forge dogfood install`. `.dogfood/bin/commit` says which commit runs. It's no login
item: after the Mac restarts, `forge dogfood` starts it.

Traps:

- Replacing `bin/forge`: copy to a new file and `mv` it over. `cp` onto the running binary gets
  the new one killed at start.
- Copy `home/` before a newer build: its migrations are one-way.
- The account's 5-hour limit pauses runs, and Forge resumes them by itself. `forge run resume`
  refuses a run waiting for the limit (card #76); `forge daemon restart` resumes it.
- One web page a bot reads marks what it writes after as untrusted, and that marks the next runs: a
  marked run can't use `ask_bot`, so bots stop asking each other. A memory it saved is told to later runs
  by its number alone. If one is worth keeping, read it whole (`forge memory list`, where
  Forge's own lines come first and the memory's text stands deeper, whatever it says) and tell its bot in the
  factory's chat, in your own words and with its number: a run that has read nothing from outside saves
  what you say unmarked and drops the marked one. `operator/vouch.py` did that by hand and no longer works,
  as `forge memory add` and `delete` are gone (card #281). A card such a run made
  is marked for good, its text replaced or not: make a new one from it before a bot starts on it.
- `forge factory reload` back to a config the store had announces nothing (card #75): reopen
  the TUI.

**Waiting for Onur:** everything is under "Needs you" in PROGRESS.md. First: merging M4, the
proposed ADRs (10, 13 to 26, 28 to 31, 33 to 35), each built behind its ADR but 28 to 31 and 35,
and the descriptor `forged` inherits.

## 3. How to work here

Read [AGENTS.md](../AGENTS.md) first; it's binding. In short:

1. **Before writing code**, read the spec sections the work touches and
   [forge-rust-style](../forge/skills/forge-rust-style/SKILL.md). Open the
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
   - If no test can catch a refusal, record it in PROGRESS Follow-ups with why.
   - If a toggle makes a wait hang, run a targeted test, not the whole suite.
   - Never remove or weaken a test for something Forge refuses.
5. **Commit locally** after each verified slice:
   - Use Conventional Commits, with a body that says why (`fix(forged): …`), and the co-author
     line your session's instructions give.
   - Stage explicit paths, never `.claude/worktrees/`.
   - Never push, force-push, amend or rewrite history unless Onur asks.
6. **Review before closing a milestone:**
   - Run the
     [thermo-nuclear-code-quality-review](../forge/skills/thermo-nuclear-code-quality-review/SKILL.md)
     skill on the milestone's commits (`git diff <milestone-start>..HEAD`), with four
     reviewers, one per part.
   - Fix what they block, then have the fixes re-read.
   - A milestone ticks only when every reviewer says no blockers.
7. **Then the [observer pass](trials/observer.md)**, from outside Forge: `scripts/observe.sh`
   (what the bots did, read-only), the logs, the [newcomer trial](trials/newcomer.md) on a release
   build (real Claude Code: ask Onur before each), and the TUI's shots beside `docs/design/`. It
   doesn't hold the milestone's tick; what it finds goes to PROGRESS.md's follow-ups.
8. **Update [PROGRESS.md](PROGRESS.md):** tick what's done with the commit, add follow-ups you
   found, move anything that needs Onur to *Needs you* with exactly what's needed, and take out
   what's fixed or answered.
9. **Keep docs true:** README's "what works", this file's section 2, the glossary
   ([forge/knowledge/GLOSSARY.md](../forge/knowledge/GLOSSARY.md)) for new terms, an ADR
   for any decision the spec doesn't already make.

A flaky test is a finding. Before calling it fixed, loop it under load: 4 at once, 20 rounds,
with the test binary from `target/debug/deps`.

### Safety while developing

- **Never touch the Forge Onur uses:**
  - Run development daemons with a temporary home:
    `export FORGE_HOME=$(mktemp -d) FORGE_NO_LAUNCHD=1`. Without `FORGE_NO_LAUNCHD=1`, `forge`
    installs a login item on macOS; don't, unless Onur asks.
  - Don't read or change `~/Library/Application Support/forge`,
    `~/Library/LaunchAgents/local.forge.forged.plist` or the Keychain entries under the service
    `forge`.
  - Never run `forge secret …` against Onur's daemon.
  - A daemon with a `FORGE_HOME` (or `--data-dir`) keeps secrets in files in that home and
    never uses the Keychain. Only the installed Forge, in its default home, does.
  - Stop the daemons you start (`forge daemon stop` with the same `FORGE_HOME`), and only
    those.
- **Don't spend Onur's Claude subscription without their OK** (forge-dev's bots have it, §2):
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

A step of `drive_tui.py` can be a mouse report (`"\x1b[<64;60;10M"` turns the wheel up at column 60).
Letting go of a drag runs `pbcopy`: put a stand-in first in `PATH`, or it's your clipboard.

## 4. Architecture

```text
crates/
  forge-proto/   protocol (PROTOCOL_VERSION in lib.rs): methods, wire codec, paths
  forge-core/    domain, no I/O: ids, config and its loading, the command parser, permissions,
                 the git classifier, trust, approvals, redaction, secrets, the browser's
                 commands, routines, workflows, templates, the starter bots, the glossary
  forge-store/   the Store actor, migrations, one module per table
  forge-llm/     the fake model behind the fake `claude`
  forge-mcp/     MCP client: stdio and Streamable HTTP, OAuth, supervisor, fake server
  forged/        daemon.rs and host.rs (one factory), runs/ (Claude Code sessions, the gate),
                 tools/, runner/, platform/ (sandbox, secrets, process), browser/, mcp/,
                 routines/, workflows/, worktrees.rs, github/, rpc/
  forge/         client.rs, cmd/ (the CLI), tui.rs and tui/ (app, keys, view/)
  forge-testkit/ factory fixtures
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
- **The mouse acts on what was drawn:** the views note where things stand as they draw
  (`tui/spots.rs`), and a click finds its target there. No click, wheel turn or drag answers an
  ask, runs a command, changes a setting or starts a bot; `view/drawn/pointer.rs` tries every spot
  on every screen.
- **What's asked over the page is `App::dialog`** (`tui/dialog.rs`): a warning, or the form of a
  command that lacks words (`tui/dialog/form.rs`). A new command gets its form by naming in
  `commands.rs` what it takes and what can be picked (`Args::Needs`, `offers`), and in
  `commands/says.rs` what the form says around that; a test runs every such command from its form.
- **Time and ids are injected** (`Clock`, `IdGen` in forge-core) in core logic.
- **What you OK is what the model reads:** an ask shows every field an OK covers
  (`McpServer::settings` names each field, so a new one doesn't compile until it's shown).

## 5. Known gaps and debt

- The database schema is a subset of spec Appendix A; tables are added with each milestone
  through new migrations (never edit an existing migration). Two branches that each add one
  renumber at the merge (M7's moved up when `draft/m6` took 37).
- `forge` and `forged` of different protocol versions refuse each other at hello: update both.
- Slash commands live in one table, `forge::tui::commands::COMMANDS`: the palette lists it and
  Enter runs from it. A new command goes there, and only once it works.
- Factory-file trust (spec §8.6) covers `forge.toml`, each `bots/*/bot.toml`, `policies/*.toml`,
  `routines/**`, `workflows/**` and `mcp/servers.toml`. (`channels.toml` and `boards.toml` are still
  guarded, though they decide nothing: one that's there can stop the factory.) A change applies by
  itself only when the file matches the factory's last commit; forms that write these files
  record what they write as trusted. Edits are noticed at the next load; there's no file watcher.
- Git: `forge-core/src/git/options.rs` is generated by `scripts/git_options.py`; regenerate it
  after a git upgrade and review the diff.
- Git, holes the cleanup of 2026-12-22 found and left, each small. The settings forced on git are
  made once per command line, from the configs Forge finds beforehand. So what isn't covered is:
  - a config changed, or a repository added, within that line;
  - a repository in the folder that only another branch lists: `git switch` to it starts its filters.
    No diff of the bot's own goes into one, but a script's `git diff` inside one starts its
    `diff.external`, which it didn't before the cleanup;
  - a repository whose `.git` is a link, a driver whose name isn't UTF-8, `[remote ""]` in a file an
    `includeIf` names, and a config git can read and Forge can't (ten includes deep), which is only
    logged.
- Git, other holes it left: a config's `man.viewer` still starts `emacsclient` or `kfmclient`; `git
  worktree remove` of a clean worktree on no branch loses the commits only its `HEAD` had (read, not
  tried); a run started while a restore is under way isn't seen; and `routines/movers.rs` looks
  for who moved a branch among its own factory's runs only.
- Git, what those settings keep a bot from without need:
  - a file an `includeIf` names for other folders counts as if its condition held, so a `push` or a
    `pull.twohead` in it can have a bare `git push`, or a pull and a rebase, refused here, and a
    remote only it sets something for shows in `git remote`;
  - a script's `git fetch --all` inside a submodule passes by a remote that only the submodule has
    and sets a `prune` or the like for;
  - `url.https:.insteadOf` turns `https` off (`url.https://.insteadOf` doesn't).
- Redaction hides each line of eight characters or more of a quoted `.env` value of several lines, so
  a sentence in one is hidden too, and after a quote that's never closed, whole lines up to the next.
- What the forced settings cost a command line, in ms: 9 in a plain repository (7 before the
  cleanup), 19 to 21 in this one, 27 with five submodules, 41 with thirty worktrees of those.
- Not read in that cleanup: `forged/src/browser/{cdp,tests}.rs`, forge-core `git/saved.rs`,
  `forge/src/tui/view/drawn/*`, and most scenario files but for what changed in them.
- The browser: Chrome may add features that dial out from every context. The idle test
  (`a_page_on_this_mac_taints_nothing_however_long_it_is_open`) is what notices. If it fails
  after a Chrome update, find the feature with a proxy probe and add it to `--disable-features`
  in `browser/chrome.rs`.
- One flaky test: `browser::tests::a_tainted_runs_browser_reaches_nothing_outside_this_mac` failed
  once under load with `net::ERR_ABORTED`, and not again in 2,350 tries.
- No source file past 1000 lines: `check.sh` refuses it. Split by topic when one grows.

## 6. Decisions that belong to Onur

Don't decide these; ask, and until answered build the spec's defaults behind a setting:

1. Auto-merge earned and limited (spec §9.5) vs. merge whenever all checks pass (§21.1).
2. Seatbelt sandbox for automated commands vs. no sandbox (§21.2).
3. forged merges and reverts (ops only reports) vs. the ops bot merging (§21.3).

Also ask before:

- pushing anywhere. The repo is github.com/formstep/forge, private, with only `main` (Onur's choice,
  2026-12-20); the drafts stay here. Onur wants GitHub Actions off and Formstep's way instead:
  `scripts/check.sh` by hand on the exact commit, which `ci.yml` only calls;
- spending on model APIs;
- adding a dependency with a non-permissive license;
- changing the spec's behavior.

## 7. The goal

Paste this in Claude Code, ideally in auto mode so turns run unattended, from this repo:

```text
/goal Build Forge 1.0 as specified in docs/spec.md, following docs/HANDOFF.md and AGENTS.md, until every item in docs/PROGRESS.md from M0-verify through GA is either ticked or listed under "Needs you" with exactly what Onur must provide. Tick an item only after showing in this session that `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` exit 0 with it in place, and, for the last item of a milestone, that the milestone's "usable when" scenario test passes and the thermo-nuclear-code-quality-review skill found no blockers in the milestone's changes. Commit locally after each ticked item; never push or rewrite history. Never remove or weaken a test for something Forge refuses. Develop with FORGE_HOME set to a temporary folder and FORGE_NO_LAUNCHD=1; never touch Onur's real Forge data, login item or Keychain entries, and never call a paid model API. Don't decide the three open questions in spec §21; build the spec's defaults behind a setting and list the question under "Needs you". When a milestone is done, print its section of docs/PROGRESS.md.
```

The goal ends when the checklist is done or everything left needs Onur. A new session starts at
§2. If a usage limit pauses it, resume with `claude --continue`.
