# Progress

The plan to Forge 1.0, from the release plan in [spec.md](spec.md) §19 and the acceptance
criteria in §20. Tick an item (`[x]`) with the commit that finished it. An item that can't be
finished without Onur moves to **Needs you** at the bottom, with exactly what is needed.
Each milestone ends with its *usable when* scenario, written as a test. What's fixed or
answered comes out of this file: git and the ADRs keep the story.

## M0: Daemon and chat

- [x] forged: socket, versioning, factories, store, event log and subscriptions, run journal,
  interrupt and resume, suspend on shutdown, config snapshots, `/doctor`
- [x] xAI streaming adapter with a Keychain key; fake provider (replaced by Claude Code, ADR 6)
- [x] TUI: `#all`, projects' chats and bot chats, streamed replies, mention confirm, runs screen,
  reconnect; CLI
- [x] Usable when: `kill -9` mid-reply → interrupted → `r` resumes; two clients stream the same
  reply (`crates/forged/tests/survives_kill.rs`)

## M0-verify: close the gaps

- [x] First commit of the M0 tree as it was handed over (deb2a6e)
- [x] `cargo test --workspace --locked` passes on macOS (6843302)
- [x] Two TUI windows stream the same reply (`scripts/two_windows.sh`, 3818752)
- [x] Typed run, bot, step, wait-reason, check and factory states in `forge-proto` (d5f5346)
- [x] `cargo deny check` and the MSRV check pass: rusqlite 0.41, Rust 1.89, jiff (ADR 3) (ddf61df)
- [x] Remove the empty `examples/` folder and `target/forge-import.tar.gz` (e0c60e9)

## M1: Bots that change code safely (spec §7.1, §7.3, §8, §6.5, §10.4, §16.2)

- [x] Tool calling in `forge-llm` (§12, §18) (855b61d; replaced by Claude Code, f32b60f)
- [x] Agent loop, each tool call a journaled step (§7.4, §16.4) (8c77637; now Claude Code's)
- [x] Bots run in Claude Code on your subscription (ADR 6): a headless session per run, Forge's
  tools its only MCP server, a token per session that reaches that run's tools only (f32b60f,
  1c1132b)
- [x] Projects, each with its board and its folder, a path per Mac in `local.toml` (§4.4, §14.4)
  (c2e242c; in the database since card #117, ADR 46: `scenarios/projects.rs`,
  `scenarios/shared_folder.rs`)
- [x] File tools with the stale-write and real-path checks (§7.1, §8.6) (8c77637)
- [x] Command runner: every segment checked, own process group, env allowlist, caps, SIGTERM
  then SIGKILL (§8.2, §14.1) (8afe4b7)
- [x] Permission rules: team rules, personal grants, run grants, policies, `never` wins (§8.3,
  §8.5) (5682c5d)
- [x] Permission asks with five answers, answered in place in the TUI (§8.4, §17.3) (88dd36d,
  834b224)
- [x] Git safety net: refused forms, hooks off, safe environment, snapshots from the
  repository's state, restore (§8.6) (f8abd0f, c2d444f, d75507a–36d7d18)
- [x] Redaction of command output and tool results (§16.2) (b743c1d)
- [x] Your `!` shell, hidden from bots unless shared (§6.5) (db571c4)
- [x] Runs screen tabs `runs · log` (§10.4) (4e64b8f)
- [x] Run budgets; `waiting: budget` asks to continue (§7.3) (a5132cc)
- [x] Factory-file trust (§8.6) (11903b2)
- [x] Usable when (§19): developer fixes a failing test in your checkout after one ask for
  `cargo test`; `cargo test && rm -rf x` is refused; a `bot.toml` edited by a command isn't
  applied until you confirm; a bot's `reset --hard` can be restored (393e37c,
  `m1_bots_change_code_safely`)
- [x] Dogfooding begins: forge-dev on a release build in `/Users/onur/git/forge-dogfood`
  (§22.3); card #1 (03d78ca)

Closed after nine thermo-nuclear reviews; what they suggested is under "Follow-ups".

## M2: Workspace (spec §10.1, §10.2, §5.3–5.5, §6.1–6.4, §16.1)

- [x] Board: boards, columns, cards, comments, activity; Ready starts the assigned bot; bots
  make cards and comment under `[permissions.board]` (e83520a..247e63a, 66f56c6..179e0f0,
  `scenarios/ready.rs`)
- [x] A board's own columns (ADR 39), the project's: moves, routines, the board screen
  (`scenarios/board_columns.rs`)
- [ ] A bot proposes other columns for you to accept (ADR 39,
  `docs/design/board-columns/AskColumns.html`)
- [x] Waiting screen and approvals of every kind; bot-written and external @mentions go there
  (91a5184, e821be8; `scenarios/requests.rs`, `scenarios/on_cards.rs`)
- [x] Memory: `save_memory`, full-text search, taint marks, Memory tab, 500 per bot
  (`scenarios/memories.rs`)
- [x] Notes (`leave_note`) and questions (`ask_bot`, answer-only runs, depth 3)
  (`scenarios/notes.rs`, `scenarios/questions.rs`)
- [x] Message visibility, the slash command palette (8641ecd..1da7fc8)
- [x] A project has a chat, its bots and what it's about (ADR 46; `scenarios/project_chats.rs`,
  `scenarios/project_list.rs`). It took the place of custom channels and their instructions, which
  [design/channels.md](design/channels.md) was about.
- [x] TUI navigation and look
- [x] TUI polish, responsive layout and completion (dd92a5f and after)
- [x] Files screen collections; artifacts (§10.2). It's the `knowledge` tab since card #170, below.
- [x] A project's files (ADR 55), 1: the store, the bots' four tools, what a run is told, `file.*`,
  `usage.summary` by project and `forge file list|show` (card #169; protocol 28, database 47;
  `scenarios/project_files.rs`)
- [x] A project's files, 2: the row on its page, their list and reading one, and `from projects · file 7`
  (card #171; [design/terminal-after-review-screens.md](design/terminal-after-review-screens.md); the
  TUI's `a_projects_files_as_drawn`)
- [x] The usage page without its token tables (card #182; protocol 29): `usage.summary` no longer tells the
  day's use apart, and `run.list` says the title of a run's card
- [x] What becomes of work that stopped at your Claude limit (card #183; protocol 30, database 48): a
  switch in Settings, and the reset kept over a restart (spec §7.2; `scenarios/after_limit.rs`, the
  TUI's `the_limit_switch_as_drawn`)
- [x] A project's files, 3: its routines and what it used on `about`, and `· wrote websites.md` under a bot's
  message, which opens the file (card #172; the TUI's `what_a_project_is_about_as_drawn` and
  `what_a_bot_wrote_as_drawn`)
- [x] The files tab is `knowledge` (ADR 55, point 1; card #170; protocol 31): the glossary, the main
  project's `PRODUCT.md` and `DESIGN.md`, the decisions and the specs. "Made by runs" and "Brought in" went
  with their code (`scenarios/knowledge.rs`, the TUI's `the_knowledge_tab_as_drawn`)
- [x] Settings has only what you set there (card #245; spec §17.2): the lists of projects, routines and files
  went, and the paragraphs over each part (the TUI's `the_settings_screens_as_drawn`)
- [x] `bots at once` in Settings: how many bots work at once on this Mac, 1 to 6, kept in `local.toml` and
  only yours to set (card #268; spec §14.1; protocol 37; `scenarios/at_once.rs`, the TUI's
  `how_many_bots_work_at_once`)
- [x] `knowledge` and `settings` are views of `factory`, which stands under `waiting` (ADR 68; card #269; spec
  §17.2; the TUI's `the_places_as_drawn` and `the_header_as_drawn`)
- [ ] A project's files, the rest: what you send
- [x] A bot keeps its face (card #204; protocol 32, database 49): forged picks a shape and a hue when it first
  sees a bot, and `bot.list` sends them (`scenarios/faces.rs`). Card #214 draws them on the iPhone.
- [x] Findings go through the lead, and a memory says which project it's from (ADR 52; card #135; database 54;
  spec §5.3, §5.5, §6.1): what a card's run leaves the lead is passed on in one short run once that run has
  ended (`scenarios/findings.rs`, `survives_kill/findings.rs`, `scenarios/memories.rs`)
- [x] A memory belongs to its project (ADR 67, step 1 of [design/memory.md](design/memory.md); card #279;
  database 56; spec §5.3): a run is given its project's and the general ones, and a bot saves a general one
  only when you told it so (`scenarios/memories_whose.rs`).
- [x] Bots replace, drop and look up their own memories (ADR 67, step 2; card #280; database 57; spec §5.3,
  §16.1): a marked one is told by its number, and what's gone is read for 30 days
  (`scenarios/memories_kept_up.rs`, `forged::tools::memory`)
- [x] A bot's memory page shows everything and changes nothing (ADR 67, step 3; card #281; protocol 39; spec
  §17.1, §17.2): by project, with why and what went lately, and `forge memory add`, `edit` and `delete` are
  gone (the TUI's `a_bots_memory_as_drawn`, `scenarios/memories.rs`). Cards #282 and #283 are the rest.
- [x] Faces in the terminal, where sparks were (card #199; spec §17.4): twelve shapes and twelve hues, looking
  left and right while their bot works or its own page loads (the TUI's `drawn::faces`)
- [x] Proposals: diff, accept, reject, edit; skill changes apply only when accepted
  (`scenarios/proposals.rs`, `scenarios/skill_changes.rs`)
- [x] Trust labels on content and tainted runs (§16.1) (`scenarios/tainted.rs`)
- [x] Usable when: you @qa from a card comment and press Enter; developer's @qa lands in
  Waiting; qa's skill change shows as a diff and applies only when you accept it
  (`on_cards::you_at_qa_on_a_card_and_developers_at_qa_waits_and_qas_skill_change_waits_for_you`,
  the TUI's `a_comment_that_mentions_a_bot_says_what_it_starts_before_it_is_sent`)

Closed by the thermo-nuclear review of 80603a1..244afff and its re-read; what it left is under
"Follow-ups".

## M3: MCP, the browser and secrets (spec §11, §16.2, ADR 7, ADR 8)

- [x] `forge-mcp` on rmcp: stdio and Streamable HTTP clients, supervisor, tool cache with
  schema hashes (`forge-mcp/tests/servers.rs`, `scenarios/mcp.rs`)
- [x] OAuth, kept per server; `/connect` (ADR 9) (`forge-mcp/tests/oauth.rs`,
  `scenarios/mcp_connect.rs`)
- [x] Trust for new servers and changed tools; MCP tools as permissions; per-run instances
  (`scenarios/mcp_trust.rs`, `scenarios/mcp_calls.rs`)
- [x] `forge browser`: a headless Chrome per run behind the gate's proxies; a page outside this
  Mac taints its run (ADR 7; `browser/tests.rs`, `scenarios/browser.rs`)
- [x] The Forge extension: sites that need a sign-in, read by Forge's own Chrome extension in a
  profile you set up, `forge browser read` for bots and `forge chrome-extension` for you (ADR 37;
  `reader/tests.rs`, `scenarios/reader.rs`, `scripts/try_reader.py`)
- [x] Bots click and type on the sites you switch on in the Forge extension: `forge browser chrome`
  for bots, `forge chrome-extension steer` for you (ADR 43; `reader/steps/tests.rs`,
  `scenarios/steering.rs`, `scripts/try_reader.py --steer`)
- [x] Secrets for bots' commands (ADR 8): granted to command rules, never to the bot; the
  Secrets page (2d3ac17, 7e1eb8d, `scenarios/secrets.rs`)
- [x] Usable when: qa screenshots a page at two widths with `forge browser` and reads them,
  with `forge browser eval` asking; a remote OAuth server survives a daemon restart; qa's
  `npm test` gets `STRIPE_TEST_KEY` while the run's model, chat and journal show only its name
  (2e51db5, `milestones::m3_qas_npm_test_gets_its_secret_while_only_its_name_shows`)

Closed after the thermo-nuclear review and its re-reads; what they left is under "Follow-ups".

## M4: Routines and worktrees (spec §9.1, §7.1, §8.6)

Merged into `main` on 2026-12-22, with M5 and M6 as far as they are, once Onur accepted
`candidate/0.1`.

- [ ] Routine files, all v1 triggers, guards, circuit breaker, kill switch, routine host,
  catch-up after sleep, local switches. Built and tested (`routine.rs`, the breaker, the
  switches, the host, catch-up, the depth cap, budgets); skipping a commit its own bot made is
  built on `draft/m5` (ADR 13). Left: `error_source` has no events until M7's Sentry source.
- [ ] Worktree manager (create, share per workflow run, remove, sweep orphans). Built: a
  snapshot per automated run, removed with it, swept after a week (`beneath.rs`); one per
  workflow run, and its sweep, on `draft/m5`.
- [x] Sandbox for automated commands (decision §21.2; on by default, `sandbox` in `bot.toml`;
  `platform/sandbox.rs`, `walled/tests.rs`)
- [x] Waiting asks with macOS notifications (`an_automated_run_reads_and_asks_for_the_rest`)
- [x] Native GitHub: PRs, required checks, merge pinned to a SHA (`github/tests.rs`). Nothing
  opens or merges a pull request yet: M5's build-feature does.
- [x] Usable when: review-on-commit posts once per commit, even after a restart; closing the
  lid across a scheduled time gives exactly one catch-up run; a daemon that isn't the host
  doesn't fire (`review_on_commit_posts_once_for_each_commit_even_after_a_restart`,
  `a_mac_that_slept_catches_up_once`,
  `a_mac_that_isnt_the_host_starts_nothing_nor_what_is_old_once_it_is`). Two Forge homes on
  one Mac both count as its host: see "Needs you".

## M5: Workflows and build-feature (spec §9.2, §9.3, Appendix B)

On `main`. Each part rests on an ADR accepted for 0.x, which may change.

- [x] Which run moved a ref (ADR 13): forged lists the refs around every command line that can
  move them (`run_moves`, migration 30); a commit or pull request event is caused by the run
  that moved it, and that bot's own routines skip it. Not yet tested: the cap reached
  through commits.
- [ ] Workflow engine: bot, check and system steps, attempts, gates, outputs, resume at a step.
  Built, each refusal toggled:
  - workflow files (`config::load::workflows`) and migration 31; the engine
    (`forged::workflows`, pure `Workflow::next`) goes on where a killed forged left it
    (`a_workflow_killed_in_step_3_resumes_at_step_3`); a worktree and a branch `forge/<id>-<n>`
    per run; forged commits each step's work (ADR 14, `workflow_commits.rs`);
  - checks: `tests` in the sandbox (`workflow_checks.rs`), `glossary_lint` (ADR 18,
    `wording_check.rs`), `regression_proof` (ADR 20, `regression_proofs.rs`);
    `permission_fixtures` pauses and asks;
  - system steps `open_pr`, `merge` and `revert` pause and ask: they push, which ADR 14 asks
    Onur for;
  - `workflow.*` and `forge workflow` (protocol 16, `workflow_control.rs`); a card in Ready
    starts its workflow (`card_workflows.rs`); lead's cards in Ready (ADR 15,
    `ready_cards.rs`; no bot has the rule until it's accepted); a routine starts a
    workflow (ADR 16, `routine_workflows.rs`; none on `pull_request` may start one whose
    check runs the pull request's code); the board's workflows in the TUI
    (`board/workflows.rs`); gates (ADR 17, `gates.rs`); a workflow run's worktree is swept a
    week after the run ends.
  - Not yet: a Workflows tab or screen (under "Needs you"); where a card goes as its workflow
    run opens a pull request or ends (§9.3 doesn't say; it stays put); an end-to-end test of
    a `pull_request` routine's workflow; anything tripping a workflow routine's circuit
    breaker; reviewer approving a gate, and "if the card needs design" (ADR 17).
- [ ] build-feature: lead's intake → spec in `knowledge/briefs/` → cards in Ready → worktree →
  developer, qa, reviewer, wording check → PR with your merge; designer gate
- [ ] Usable when: "Customers want CSV export" becomes a spec and 3 cards; Ready produces a PR
  with tests while your checkout stays untouched; killing the daemon in step 3 resumes at step 3
  - Shown short of the pull request with the fake model
    (`build_feature_goes_from_a_card_in_ready_to_its_pull_request`); the brief as a proposal is
    built (ADR 19, `propose_brief`, `brief_proposals.rs`). Left, each waiting on Onur: pushing
    (ADR 14), lead's `ready_card` and `propose_brief` rules (ADR 15, ADR 19), the designer gate.

## M6: First launch, setup, templates, retro (spec §13, §6.3, §5.4)

On `main`.

- [x] The first launch is a conversation with the lead (ADR 51, card #134): a new factory has the lead
  alone, Forge asks once whether it may read your code (`read_code`), either answer starts it, and it
  proposes the first bots (`forged::first_run`, `scenarios/first_run.rs`, `survives_kill/first_run.rs`).
  The form with bots to tick (ADR 22) is gone. `forge factory init --bots` stays, for scripts.
- [x] The first factory made in the TUI, with your code linked to it, and `/link-project`
  (`new_factory/tests.rs`, `calls/projects.rs`; a wrong folder is refused in words, 707fafa; the
  spec's words are under "Needs you")
- [x] domain-expert's glossary terms and ADRs as proposals, applied only when you accept them
  (ADR 24; `propose_glossary_term`, `propose_adr`, `knowledge_proposals.rs`)
- [x] Bots' setups (ADR 23): built, and gone again on 2026-12-27 with the chats they ran in (ADR 51,
  card #132). A `[setup]` in a `bot.toml` is ignored, and Forge says so (`scenarios/ignored_setup.rs`).
- [ ] Templates: `/install <url>` pinned to a commit, full preview, routines off, `forge.lock`
  - Built (ADR 21): what a template may hold and `forge.lock` (`forge_core::template`); a
    factory loads `templates/<name>/` with its routines off on every Mac until switched on
    (`scenarios/templates.rs`); forged reads a template's commit over `https://`, or walled on
    this Mac (`git/template.rs`); `template.preview|install|list` (`scenarios/installing.rs`),
    `forge template`, `/install` in the TUI (`tui::install`) with `p` to narrow a bot's
    permissions (`config::narrowing`); updating, file by file (ADR 26, `template.update`,
    `scenarios/updating.rs`).
  - Left: `/update` in the TUI (the CLI's only for now).
- [ ] retro-bot retros and proposals that open the right form
  - Built (ADR 25): a retro is a routine on a card coming into Done, answering in `#retro`
    and given the card's story (`routines/story.rs`, `scenarios/retros.rs`).
  - Left: the starter writing the retro routine (off at first), a finished workflow as a
    trigger, and proposals: `/new-skill` and `/edit-bot` don't exist, retro-bot has no skills
    to change, and what a numbered proposal is and what inviting the bots concerned asks are
    open (ADR 25, under "Needs you").
- [ ] Usable when: on a fresh repo, a new user goes from `forge` to a working team with a
  glossary in under 20 minutes; `/install` previews everything and lands uncommitted with
  routines off; a retro proposal opens the right form

## M7: heal-incident with your merge (spec §9.4)

Started on `draft/m7`, whose copy of this file says what's built.

- [ ] Sentry error source, incidents (INC-n), structured incident records
- [ ] Regression proof check; PR with a human merge; wait for deploy; watch; revert proposal
- [ ] Usable when: in a staging drill, a seeded error produces INC-n and a PR whose new test
  fails on the base and passes on the head; after the merge, an injected error spike produces a
  revert proposal within 5 minutes

## M8: Earned autonomy (spec §9.5)

- [ ] Auto-merge with every §9.5 rule (decision §21.1), auto-revert once per incident, power
  assertion during the watch, caps and kill switch
- [ ] Usable when: the drill auto-merges a qualifying fix, sends a fix touching a migration to
  you, and auto-reverts a bad deploy exactly once, fully audited

## GA: Hardening

- [ ] Chaos tests (kill at random step boundaries, no side effect twice) and migration tests
  from every released schema (§18)
  - Built (`draft/m6`): seeded `kill -9`s of forged on the tool path
    (`survives_kill.rs`'s `chaos::killed_at_seeded_points_no_call_runs_twice`) and the workflow
    path (`workflow_chaos::a_workflow_killed_at_seeded_points_does_each_step_once`,
    `a_check_a_kill_cut_off_runs_again_as_the_same_attempt`); ignored soaks (`chaos_soak`,
    `workflow_chaos_soak`) run hundreds more seeds.
  - Left: reaping a killed forged's commands (spec §14.1, under "Needs you");
    `a_killed_forgeds_check_command_is_stopped_when_forged_starts` (ignored) passes once it's
    built. Migration tests from every released schema: none is released yet. Once you say a build
    is Forge, its schema's number never changes, and a database it wrote becomes a test's fixture.
- [ ] Signed and notarized release; `forge upgrade` / `forge rollback` (§22.1)
  - Until then `scripts/install.sh` installs, upgrades and goes back, tried from `main`'s build
    (schema 27) to this one (37) and back (`docs/guide/installing.md`).
- [x] Daily database copies, seven kept, and a log that stays small (§14.4) (0fb4666,
  `a_factorys_database_is_copied_each_day_and_can_be_put_back`)
- [ ] Events kept 180 days (§15): nothing deletes them yet, and none is that old
- [x] Simpler pages (ADR 27, accepted 2026-12-19; spec §17.1, §17.2): every screen shows the
  work in words and `v` the details; what you approve and what went wrong never fold; a
  read-only Settings page (cards #38 to #44 and #46: 1a45a2b, d2b56fd, 0f43346, 3a3b1c4,
  9f314dd, 666ec15, 9cc978c, e830096, 847ddb3)
- [ ] Docs
  - The README says what `draft/m6` has (be33502). A user guide in `docs/guide/` (card #48),
    its examples checked (`crates/forge-core/tests/guide.rs`,
    `every_forge_command_in_the_guide_parses`), was followed end to end on 2026-12-20.
  - Left: whether these are the docs 1.0 needs (yours to say); a page for
    templates; the README again once M4 to M6 are merged; walking the TUI's keys, GitHub, MCP
    sign-ins, the login item, the browser and a snapshot's restore as the guide says.
- [ ] Every acceptance criterion in §20 checked, each with the test or demo that shows it
  - Met (read on `draft/m6`, 2026-12-19): 3 (`reports_every_problem_at_once`), 6
    (`an_ask_shows_in_place_with_its_five_answers`, `never_always_wins`), 7
    (`every_part_of_a_chain_must_be_allowed`, `refuses_shell_features`), 10 (M2), 11 (M3).
  - Partly, with what shows the met half:
    - 1: the plist is tested and a killed forged resumes (`survives_kill.rs`); nobody has watched
      launchd bring it back.
    - 2: first launch (`starting.rs`); bots have no setup any more (card #132).
    - 4: `@bot` then `⏎` (`a_mention_is_previewed_then_needs_a_second_enter`); a message without
      a mention reaching the lead contradicts your 2026-12-15 call (under "Needs you").
    - 5: every run has its authorization, and a mention in code asks nobody (ADR 33, card #136).
    - 8: a bot's file tools refuse the factory checkout (`refused_paths_change_nothing`) and its
      own changes go through proposals and trust; a command you allow in an interactive run
      isn't sandboxed, the accepted risk under "Needs you".
    - 9: a cut-off call is reported, not repeated
      (`a_call_cut_off_by_a_crash_is_reported_not_repeated`,
      `survives_kill::chaos::killed_at_seeded_points_no_call_runs_twice`), and `forge run show`
      names it (`show_names_each_step_whose_outcome_is_unknown`); the Runs screen's line
      (`an_unknown_outcome_is_shown_among_steps_that_dont_fit`) is drawn only from a run built by
      hand, and a command a kill cut goes on, as nothing reaps it.
    - 12: `review_on_commit_posts_once_for_each_commit_even_after_a_restart`,
      `a_mac_that_slept_catches_up_once`, `a_routine_that_keeps_failing_switches_itself_off`;
      two Forge homes on one Mac both count as its host, and nothing trips a workflow
      routine's breaker.
    - 13: build-feature reaches its `pr` step; pushing waits on ADR 14.
    - 15: a retro after Done (ADR 25); no finished-workflow trigger, no proposal forms.
    - 16: `nothing_kept_at_runtime_is_written_in_the_factorys_folder`,
      `a_clone_of_the_factory_runs_the_same_bots_and_skills`,
      `a_workflow_a_routine_starts_leaves_a_factory_in_its_project_as_committed`,
      `redaction.rs`, `secrets.rs`; a `.env` value a bot writes can probe another (under "Needs
      you").
    - 17: `every_mode_fits_80_by_24_and_draws_no_color_when_color_is_off` draws every screen,
      form, ask and the palette at 80×24, with color and under `NO_COLOR`;
      `at_80_by_24_no_screen_hides_something_without_saying_so` lists what 24 rows still hide
      unsaid; at 80 columns the footer drops keys (card #32).
    - 18: forge-dev's bots ship cards, each read and gated; nothing has gone through
      build-feature, and nothing can auto-merge yet.
  - Not met: 14 (M7, M8).

## Forge on the iPhone (ADR 42, [spec-relay.md](spec-relay.md), [spec-ios.md](spec-ios.md))

Not part of 1.0. Accepted by Onur on 2026-12-24. What each step holds and when it's usable is in the
specs' milestones. The order is Onur's of 2026-12-25: the real factory first. R is the relay and
Forge's side (`developer`), I the app (`ios-developer`, after `ios-designer`'s mockups).

- [x] R1: the relay alone, in `relay/`, with the cases both sides pass (deployed nowhere; `relay/**`
  in `forge/forge.toml`'s `never_paths` is Onur's to add, no bot may)
- [ ] I1: the three tabs on a made-up factory. Built (#144, #151); missing: a run on Onur's phone,
  which needs their team and the app's id in `apps/ios/Config/Local.xcconfig`
- [x] I2: a chat, on the made-up factory (#145). The fixtures for the words of asks, states, times
  and the factory page aren't written yet; they come before I3

To the real factory:

- [x] The riskiest part, tried on 2026-12-26: rustls, aws-lc-rs and UniFFI build for an iPhone and
  run in the simulator, called from Swift; `ring` isn't needed (spec-ios §17)
- [x] R2: `forge-phone`, the keys and TLS, and a fake phone (#205); `crates/forge-phone/**` and
  `apps/ios/phone/**` in `forge/forge.toml`'s `never_paths` are Onur's to add
- [ ] R3: pairing and reading: `forge phone pair`, `list`, `remove`
- [ ] R4: the hosted relay. Deployed on 2026-12-31 on Onur's own Cloudflare account, where the live
  tests pass through it (`FORGE_LIVE_RELAY`, `apps/ios/scripts/live.mjs`); missing: Onur's phone from
  another network
- [ ] I6 with R10: the Swift package, pairing, and the real factory, read only
- [ ] I7 with R5: writing to Travis, Stop, dismissing a mention, and the app lock. Built, forged's side
  (#287) and the app's (#209); missing: a try on Onur's phone, as "Usable when" says

Then:

- [x] I3: asks, on the made-up factory (#210): answered in the simulator, with a key in memory
- [ ] I9 with R9: signed answers, and the Mac's switch. forged's side (#292) and the app's (#212) are built:
  `test.sh live` answers a command and a question through the relay. Missing: a try on Onur's phone, where
  the key is in the Enclave and Face ID is real
- [x] R6: `ask_you`, a bot's question to you, on the Mac (#211): the tool, `question.answer`, the card and
  `forge approval answer`. `scripts/asks_you.py` plays a bot that asks
- [ ] I11 with R11: notifications
- [ ] I10: the rest of what's kept, Forget

Last:

- [ ] I5, then I8 with R8: pictures both ways
- [ ] I4: the rest of the other screens
- [ ] R7: Phones in the settings
- [ ] R12: hosting your own, moving to another relay, the 12 months
- [ ] I12: before others use it

## Nice to have, after 1.0

Ideas to come back to. Not part of 1.0, not designed, and nothing here is decided.

- **Community plugins and a marketplace** (Onur, 2026-12-16; to discuss). Someone makes a set
  for a domain or a kind of business, and downloading it sets up the workspace in Forge, ready
  to work.
  - *What a plugin could hold:* bots, channels, instructions, files, MCP servers and other
    integrations, and perhaps pages.
  - *A second kind* changes Forge itself: themes, settings, fun extras, and existing behavior.
  - *Start simple.* Perhaps only bots, channels and instructions, with no pages.
  - *Already planned:* templates (§13.2, M6) bundle bots, skills, channels, routines and MCP
    needs, installed with `/install` after a full preview, and the spec's v2 list has a template
    registry (§2). So the first version may be templates plus a place to find them.
  - *To settle:* whether a plugin and a template are one thing, whether pages belong in it, and
    how far a plugin by a stranger may change what Forge does, since it must never loosen
    what bots may do.
- **An insights page** (Onur, 2026-12-16): the tokens spent, and other metrics. The spec has a
  `usage.summary` call for it (§14) but no page. *To settle:* which numbers, and over what time
  (per bot, run, day).

## Follow-ups found along the way

- **The read-only board's code, from its review** (2026-12-23, `feat/bots-change-you-ask`; a
  strict maintainability read by a second agent, which found nothing wrong in what it does). Four
  findings are fixed on the branch: a move's ask lists what it starts without a third state, only
  `card.show` says who described a card, the store refuses a starting move to a column where
  nothing starts, and `at_work` is gone. Left, none changing behaviour:
  - `tools/board.rs` has two models side by side: `Write` and `checked` for create, ready and
    comment, `Would` and `changes::apply` for move and edit, with arms that can't happen.
  - "What you were shown has changed" is checked in three places (`changes.rs`, `tools/board.rs`,
    `runs/agent/gate.rs`) with three wordings; send the ready-card case through `drifted`.
  - `Against.starter` is optional because `needs_starter` guesses whether it's needed, and nothing
    checks the two agree.
  - Which fields define a card's work is listed in both `forge-core` (`approval/cards.rs`) and
    `forge-store` (`cards.rs`).
  - The chat draws `↓ newer messages` on the prompt's rule and the prompt asks the chat how wide
    that is: one of them should own the row.
  - `keys.rs` has five checks before its mode match, and `tab`'s place is spelled out where
    `⇧tab`'s is a `KeyMode` method; hints are found by their text.
  - Whose request a run is (`your_request`, `Requester`, `Cause`) sits among tool specs and card
    rules: a `request` module in each crate.
  - `view/ask/permission.rs` matches on the ask's target in five places.
  - Tests copy setup: `card` and `chain` in three scenario files, a run your message started in
    two unit-test modules.
  - Near the 1000-line limit: `view/ask/tests/fit.rs` (997), `keys/mode.rs` (971, of which about
    125 aren't tests).
  - An approval stored by a build of this branch from before 1ef1bafe, for a move that starts
    nothing, no longer reads, and one such row fails the whole list. Only throwaway test
    factories ran those builds.

- **Forge changing hands** (found 2026-12-22, making it ready for daily use):
  - `/update` in the TUI: its words are on `feat/update-form`, a work in progress; the CLI's
    `forge template update` does it today.
  - `forge status | head -1` ends with a "Broken pipe" panic: `println!` to a closed pipe.
  - `synchronous=NORMAL`: a power cut can cost the last few commits, never the database.
  - A factory added while forged runs gets its first daily copy within the hour.
  - A registered factory can't be taken away again: `forge factory` has no command for it, nor has
    the protocol (the spec's list of methods has none either), so one you no longer use stays in
    `forge status`. Found by Onur's install, with a factory from 2026-12-14.
  - A command that ends by itself may leave a process running, if that holds none of its output
    (`sh -c 'server > log &'`): nothing stops it later, and the spec doesn't say whether it should.
- `forge folder link` with a wrong folder prints the system's words, `No such file or directory (os
  error 2)`: they're forged's (`rpc/folders.rs`, and a folder that can't be read there too). The
  first launch says it in words, as it looks at the folder before it asks forged.
- Flaky once, cause unknown: `browser::a_clean_answer_leaves_the_askers_browser_open` (2026-12-20,
  card #57; then 1,078 passes) and forge-mcp's
  `remote::talking::a_server_that_asks_without_end_is_hung_up_on` (gate 84). Since b43b061 a wait
  that runs out lists the events that came instead, and since 4939e00 a call to Chrome ends at its
  time and names the call that got no reply: read those if either fails again. Also once: Chrome not
  starting within 30 s in `what_a_page_reached_is_in_the_result_that_could_carry_it` under gate 27's
  load (3 of 3 alone; the last browser "flake" was a real bug), and again on 2026-12-23 in
  `a_browser_belongs_to_its_run_and_ends_with_it`, as it started a second one (then 40 of 40, 36 of
  them six at once): `Browser.getVersion`, the first call, got no reply; its profile and pipe are
  its own, so the next step is what Chrome itself is doing by then (`sample <pid>`); and
  `browser::proxy::tests::only_a_socks5_connect_of_a_name_or_an_address_is_taken` waiting 5 s for a
  hang-up on `main`, most likely the accept race ADR 34's lock closes. And card #77:
  `sessions::a_session_token_reaches_its_own_tools_and_nothing_else` calls a tool just after
  `run.completed`, before forged drops the session, and gets one of two "session has ended" refusals
  worded differently (failed 3 in a row in run #110, then passed 3). Both refuse, so nothing gets
  through; the test should wait for the session to be gone, or the two be one.
- A proposal accepted and rejected at once (2026-12-19): writing a skill, a rule for the team or
  a brief checks again, under the factory-file lock, that the approval still waits
  (`factory_edit::pending`), so a reject that wins the lock leaves nothing written for an
  accept already past `approval.resolve`'s own check. The tests that accept and reject at once
  (`proposals.rs`, `brief_proposals.rs`) check that the file is as the winner says, but don't
  reliably hit that window: taken out, the check isn't missed by them. For a brief it's now
  tested deterministically (`factory_edit/tests.rs` calls `make_brief` on an answered
  approval); `rewrite_skill` and the team's rules have no such test yet.
- From the M3 re-reads (2026-12-18): a card for a line a secret runs across says why it can't
  run (`OnlyOnce`), and the server refuses `once`, but the TUI still shows the `once` key: give
  `Keep` a deny-only kind (proto, store, TUI); the resume note quotes a call's name and arguments
  as the journal has them, unredacted (only the bot reads it); serde's errors for a bad call quote
  values Debug-escaped, so a secret with `"` or `\` in them isn't cleared from what the bot is
  told; `asks::shown::line` clears a line it can't read only literally (it also shows rules),
  while `all` hides it whole; an unreadable asked line can't be denied (INTERNAL before the
  deny); `refusing_rule` clears the rule it names only literally; the test that a line of many
  settings is read at once is timed (3 s).
- From review 12 (the board): decide why a card can't start once, on the server, as a typed
  `CardInfo` field (the client works it out again in `forge/src/cards.rs`, and can't say "not
  linked"); the store could return a change's before and after instead of the caller reading
  `before`.
- From custom channels and the palette: `/` opens the palette in a chat only (the Board and
  Runs screens have their own keys). From its review (not blocking): `submit`'s `/` branch is
  reachable only around the palette (fold it in, with a test that a command is never posted);
  the ELOOP check copies `workspace.rs`'s; the new `channels.toml` gets the default mode, not
  the old file's.
- Not toggled, or not tested end to end (HANDOFF §3.4 asks for each to be said):
  - a comment's mentions: the write-side "only once written" check, a backstop behind the card
    check in the same transaction (M2);
  - a skill change: the write-side folder check, toggled only with the read's (M2);
  - lead's cards in Ready (ADR 15): the write-side checks are backstops, as after your answer
    the gate decides the call again and refuses first; a start that changed or can't happen
    between that decision and the write isn't tested, and 6895bb1's message, which says every
    refusal is toggled, overstates those two;
  - a routine's workflow (ADR 16): a step's run ending doesn't start it again, untested end
    to end;
  - a check's commands sharing the plant list (`Sandbox::keeping`) isn't toggled alone: each
    command's own list and the take-out after the last catch all but a plant landing between
    two commands, which no scenario can time;
  - the workflow chaos test: leaving a step open when its run completed after that look's
    commits were written guards a race inside one forged; turned off, the test still passes.
- Where the code is newer than the spec's words: migration 31 names things as the code does,
  not as Appendix A's line does (`workflow` for `workflow_id`, `config_snapshot` for
  `config_hash`, `card` and `project` columns, a worktree's path, branch and base commit for
  `worktree_id`, `budget_tokens` for `budget_json`, plus `round`, `channel` and `error`); a
  `tests` check's "configured test commands" (§9.3) are the step's `commands`, as the spec
  doesn't say where they live.
- Status glyphs and tones in one place: `glyphs` returns a glyph and a tone, `Theme` maps
  tones to styles, the bot-row glyphs move there too (M0-verify review).
- `FactorySummary` carries `state` and `problem`, one fact twice; fold the problem into the
  degraded state (M0-verify review).
- `forge doctor` checks: small `ok`/`warn`/`fail` constructors instead of `check(.., status, ..)`
  (M0-verify review).
- Reap stale command process groups at startup, matching pid and start time (spec §14.1). Not
  built, and it shows: after a SIGKILL every command forged started goes on (the chaos tests saw
  a cut `add.sh` write after its run was done), and a cut-off check runs again beside its first
  run (`workflow_chaos::a_killed_forgeds_check_command_is_stopped_when_forged_starts`, ignored
  until this is built). The fix is in `runner.rs` and `platform/process.rs`: Onur reviews it.
- Cost per run: a price table per provider and model to fill `cost_micros` (spec §7.6, §12).
- Blob store for large outputs, with a tool to page through them; today the model sees the
  first and last 16 KB and the rest of a long read or command output isn't kept (spec §7.4).
- Git reads and writes inside the project without the file permissions: the files git opens
  itself (`commit -F`, `apply`, `init <dir>`, a repository's folder) are checked on disk, but
  a checkout or a merge writes any tracked file (spec §8.6). Git run through a wrapper
  (`env git …`, `xargs git …`) gets the forced settings but not the refused-form check.
- The git option table (`forge-core/src/git/options.rs`) is generated from Homebrew's git
  2.56 by `scripts/git_options.py`; regenerate it when git is upgraded and review the diff.
  Not flagged as destructive yet: `branch -f`/`-M`/`-C`, `update-ref refs/heads/x`.
- Secrets a model writes into a command it asks to run are stored as written in the ask and
  the step (they're needed to run it); every place they're shown is redacted (spec §16.2).
- Redaction reads the `.env` files at the top of the project only; a nested `config/.env`
  isn't redacted unless its values match a known key shape (spec §16.2).
- The fake provider's echo quotes the whole transcript line, `you: …`, in its reply.
- From the M1 reviews, structure: `rpc/methods.rs` should be split; `asks::answered()` returns a
  tuple that wants a struct; one card model in the client instead of one per ask kind; a
  `KeyGate` type for the card's settle time; the file memory as an enum; the scenario helpers
  `read`, `trust_ask`, `FACTORY_RELOAD` and `APPROVAL_LIST` calls are repeated across files, and
  so are a few small helpers in forged.
- From the M1 reviews, types: wire answers should be typed per ask kind instead of
  `GrantScope` doubling as yes/no; `author_kind`, message trust and "bot" are strings on the
  wire; `MessageInfo.visibility` has a default; some wire structs lack
  `deny_unknown_fields` (`ProposalAsk`); `SegmentDecision`'s `rule`/`source`/`refused` should
  be one enum, so a refusal is logged with why; an approval's status, resolution and time
  should be one state enum; `FactoryFile.trusted`/`source` should be one `Option`; step and
  run-message fields that depend on the kind should be enums; budget durations are parsed
  again on every use; `SnapshotKind`, `DiskState`, `Capability` and `DecidedBy` hand-write
  what `str_enum!` does; `FilePerms::mode` and `is_toml` are duplicated.
- From the M1 reviews, behaviour: shell output and a command's output are cut to the cap
  before they're redacted, so a secret across the cut can show half; the transcript file
  isn't created `0600`; an unknown id falls back silently in a few places (`drivers()`,
  `host.rs`, `runs.rs`), where an error belongs; blocking file and git work runs on async
  tasks in places; `git.restore` and `shell.record` have refusals without tests; the trust
  card shows what changed but not the diff; `is_clean` doesn't honour
  `status.showUntrackedFiles`; a file ask shows the path the model wrote, not the real one;
  `prepare` sets a run running before it is; a suspended run shares its cancel token; the
  redactor is rebuilt for each step of a tool call; `is_credential_name` misses `*_PAT`,
  `*_DSN`, `DATABASE_URL` and `PASSPHRASE`; a guarded file that can't be read shows as
  deleted; on quit, in-flight calls are dropped and a failed `!` recording is reported only in
  the TUI; a policy file named `a.toml` and `a.TOML` overwrite each other; corrupt rows are
  `Sqlite` errors in some tables and `Corrupt` in others; `messages.rs` swallows a JSON error
  with `unwrap_or_default`; `sha2` in forge-core isn't in the dependency table.
- Redaction covers tool results, asks, notices and decision records. The model's own words
  (its replies, the arguments of its calls, step summaries) aren't redacted: it only sees
  redacted inputs, but could still repeat a secret you typed in chat (spec §16.2).
- After a kill, forged can resume a run's Claude Code session while the `claude` the killed
  forged started is still going (it ends once it sees its bridge gone): the chaos soak saw two
  fake `claude`s save one session at once. Real Claude Code appends to the session's transcript;
  whether a late write from the old process can spoil the resumed one isn't known. Keeping each
  session's `claude` pid and waiting for it to end before resuming would rule it out.
- Redaction's work is the number of values times the text, so a `.env` of thousands of values
  is slow. How a command line is shown (`command::shown`, `Redactor::across`) hides whole words
  by every value, found ones too, so a line holding a secret the bot didn't type (one you edited
  in at an ask) isn't covered by the guarantee that what's shown is the same whatever a bot
  guessed. A found value can still probe another (under "Needs you").
- A snapshot's ref is saved before the command runs but its row only when the step finishes;
  after a crash in between, the ref is in the repo but `forge git snapshots` doesn't list it.
- Done: factory-file trust (`trust::Commits::of`) treated the last commit as trusted again once the
  project that could reach the factory's repository was unlinked or linked to another folder (M1
  re-review). `local.toml` now keeps such a folder in `once_linked`, and commits stay asked about.
  Left: once a folder that was a worktree of the factory's repository is deleted, linked or not,
  Forge can't tell that it was one, and trusts the last commit again.
- From the M1 re-review, git classifier: a typed option table instead of strings with
  `=`/`?`/`@`/`!` marks; each command's policy in one place instead of across `refusals`,
  `files` and `destructive`; `fetch`/`pull`/`push` should check only the repository word,
  not every word; a command line is classified at decide time and again when it runs, once
  would do; `rev-list`, `blame`, `cherry-pick`, `revert`, `stash show|list` and `range-diff
  --output` are unknown and so asked about (borrow options via `ALSO`); a borrowed option
  takes the borrowing command's overrides; a value written without brackets in git's manual
  is read as a flag; `-NUM` is read as a short `N`; man lines the generator skips are
  skipped silently; the `":"` kind's doc is wrong; the `core.sshCommand` and `gpg.program`
  tests check the environment, not that the program doesn't run.
- From the M1 git fixes, not yet covered: old-style remotes (`.git/remotes/<name>`,
  `.git/branches/<name>`) still feed git's fetch refspecs and aren't read; a snapshot keeps
  HEAD and the worktree, not the index, so staged content changed before `reset --hard` is
  lost to `gc --prune=now`; `worktree prune` (and `gc` with `gc.worktreePruneExpire=now`)
  loses a removed worktree's detached commits; `--recurse-submodules` and `submodule update`
  fetch under each submodule's own config, which isn't read; a tag-wildcard snapshot passes
  one `-p` per tag and fails past ARG_MAX (about 25,000 tags), which refuses the fetch;
  push-side config (`remote.<name>.mirror`, `remote.<name>.push` with `+` or `:dst`) isn't
  checked; `gc.recentObjectsHook` and `core.alternateRefsCommand` name programs and aren't
  pinned. The configured-refspec check reads every remote's settings, so one odd remote
  refuses prunes in its repository, and `fetch --prune origin main` is refused though git
  doesn't prune by configured refspecs when refspecs are given.
- Refs a Mac's disk folds, still open: a ref that differs only in case from a packed one
  hides it, and `gc` then drops its commit; `git tag REL/v1` with `rel/v1` packed, or a plain
  `git fetch` that follows a remote's tag `REL/v1`, does it with no snapshot (tag names come
  from the remote, so the command line can't tell). A check around each git command could
  find a loose ref hiding a packed one and save it. Also: one ref whose object is missing now
  refuses every command that puts refs at risk; restore moves a branch checked out in another
  worktree too.
- From the final M1 review: the runner holds git rules and classifies each segment three or
  four times; classify once and move git's preparation into `forged/src/git.rs`, then split
  that file before it passes 1000 lines (`runner.rs` and `runs/session.rs` are near it too).
  Meaning travels in strings at boundaries (`Fetch.shown`, config as key/value pairs parsed
  twice, saved refs that `restore` tells apart by prefix); `opened()` special-cases `clone`
  and `submodule` on top of its kinds. `branch -f topic main` then `branch -D topic` deletes
  the reflog that kept the old tip; the snapshot keeps only the new one. In a pipeline,
  `remote add --tags … | fetch -f` can race Forge's config read, and the settings Forge
  disarms are read once per command line. Test helpers are duplicated between `held.rs` and
  `survives_kill.rs`, and the fake `claude`'s `FORGE_FAKE_*` switches keep growing.
- Claude Code sessions (ADR 0006): each held ask keeps an idle `claude` process, with no cap;
  many at once could be stopped and resumed instead (the fallback path exists). An answer handed to a held session that dies before taking it goes on in a new session
  (`Ended::Again`), untested because it's a race; an answer in the microseconds before `close()`
  asks the same budget question again. A session that dies while a call runs fails the run,
  where it could be interrupted and resumed. `forge run replay` and a replay of recorded runs
  through the fake `claude` aren't built yet (spec §18).
- From the fourth M1 review, sessions: answers reach a run two ways (the `Answers` states with
  `deliver`, and `go_on` with `Ended::Again`); one inbox per run (spec §14.1) and one function
  that gives results either as replies or in the resume note would replace both. `Held` and
  `Seen` want a `LiveSession`; `Agent` has about 20 public fields across three files.
  `server.rs` keeps a connection's state as `hello` and `session`; a `Peer` enum
  would make "a session calls only tools" explicit, and `send()`'s doc comment sits on
  `tools()`. `ANNOUNCED` falls through silently after 10 s. `wait_for_limit` starts runs from
  a detached timer. `forge-fake-claude` is a test fixture shipped as a daemon binary. The
  bridge kills its session's group only if `claude` leads it, so a wrapper script that
  doesn't `exec` leaves a session after forged dies. Usage from Claude Code's compaction and
  side calls isn't counted; reconcile with the `result` event. `sessions/<run>/` is never
  removed, and each run makes a project under `~/.claude/projects/`. A `kill -9` right after
  the `result` event can cut Claude Code's last transcript writes.
- From the seventh M1 review (the state backstop): every git write
  pays two `git log -g` reads of every branch's reflog: about 185–250 ms per write in a small
  repository against about 50 ms before, and 2.1 s with 3000 branches; read only reflogs that
  changed (their files' sizes and times) and cache the rest. `HEAD`'s reflog and other
  worktrees' `HEAD`s aren't watched (`update-ref --no-deref -d HEAD` drops detached work).
  `git_input` spawns its stdin writer, orphaned on a timeout; `after` drops a failed delete of
  the pending ref silently; bool modes (`write_commit(dated)`, `after(stopped)`) want enums; a
  snapshot's kind still comes from the command's words. Also open: a pending ref leaks if
  forged dies mid-command; tag reflogs aren't read; a moved annotated tag comes back
  lightweight; a tag of a tree isn't kept; concurrent runs in one repository may attribute
  each other's losses; a non-ASCII remote name in your config refuses every fetch. Accepted
  gaps (Onur, 2026-12-15): a commit only a reflog entry's old side keeps (`git log -g` shows
  the new side only; reading the reflog files would close it), and an older stash entry
  behind a broken newest one.
- The TUI against the design canvas (`scripts/tui_shots.sh`): what still differs needs data
  the daemon doesn't send: a command's exit code on its tool line (`tool.called` has only a
  status), the bot's model in a bot chat's title (`BotInfo`), the run's request and "what
  changed since" in the run detail (`RunDetail`), message context like `· to lead`,
  and verbs for tools besides run, read, write and delete.
- From the eighth M1 review (not blocking): `Pending::lost` holds the rename exemption inline
  (75 lines; extract `renamed`), and the backstop corpus checks renames with a copy of the
  production rule; `scenarios/review7.rs` copies three helpers, is named after a review
  round, has names that state the bug while asserting the fix, and two weak probes (an
  `eprintln!`, a check that passes when no snapshot exists); the `Listed` to `Saved::Ref`
  conversion is written three times; `snapshot()` has one caller left (fold it into
  `restore.rs`); a restore builds `{c}^2` twice and doesn't report a plain stash entry it
  skips. In the TUI: the composer's hint keys, `fit_hints` and the placeholder must agree on
  `@`, `/` and `!` with nothing linking them; `view/runs.rs` derives a hint and the keys from
  the same test twice; `wrap` and `wrap_styled` duplicate each other; `with_avatar` assumes a
  row's first span is its indent; three `place` functions mean different things. Still read
  by key or from prose after the fixes: the CLI's run events (`cmd/chat.rs`, could use
  `RunChanged`), a shell message's exit code (`view/chat.rs::shell`), a card's activity in
  words (display only, like the log).
- Streamed replies, left from reviews 10 and 11: with a daemon from before reply numbers a
  reply's late pieces show again; each piece cleans the whole reply so far again (a resumable
  `clean` would fix it); a piece's trailing whitespace shows only with the next piece;
  `session_ended()` in `runs/session.rs` has no test that fails without it; the rule for which
  events touch replies is checked in both `tui/app.rs` and `render.rs`.
- From the newcomer trials (`/Users/onur/git/forge-dogfood/newcomer/LOG.md`, `newcomer2/LOG.md`;
  real Claude Code): a command ask can be a one-liner a newcomer can't judge (only its reason
  helps), and the first `list_files` asks.
- From the M2 review (thermo-nuclear, four reviewers, of 80603a1..244afff). Its blockers and
  the structural findings it held as blockers are fixed (f5f5889..bd1d1e9). Left, as structure
  rather than behavior, each in code a later milestone changes anyway:
  - Approvals: answering one goes through a path per kind, and `ApprovalInfo` is built in two
    steps (the stored row, then its notice). Fold them when M3 adds MCP and secret asks.
  - `rpc/proposals` rewrites a skill with code that repeats `tools::skills`, and the RPC layer
    imports from the tools: one module that writes a skill file, used by both.
  - States kept as strings: a memory's `created_by`, a note's status, trust passed as `&str`.
    Typed in the store, with migrations.
  - `forge-proto/src/methods.rs` is 923 lines: split approvals out before it grows.
  - A question to another bot sits in the agent loop as a flag and `await_answer`. It could be
    a wait reason like an ask.
  - `channels.toml` is rewritten line by line. `toml_edit` would keep any file's layout, but it
    would also change which files Forge refuses to rewrite
    (`refuses_a_file_it_cant_change_line_by_line_and_leaves_it`), so that is a decision to make.
  - `StoredPermissionAsk` has 14 fields; group them as target, keep and decision.
  - Splits the reviewer suggested:
    - `config/load` into source, `forge.toml` and policies;
    - `permissions` into capability and action.
  - TUI:
    - The mouse finds a link by the style of the cell clicked; the chat's rows should say
      where their links are.
    - Selection and scrolling are written once per list (a `Picked<Id>` and one
      `rows::around`).
    - Editing a line of text is written five times (one `LineInput`).
    - `tui.rs` repeats its runtime setup and waits synchronously.
    - `App.current` and event kinds are strings.
    - Cleaning a bot's text is done in many places; it could happen once, as it's noted or
      loaded.
    - The completion list's memory is reset after every key in `App::key`, not by the
      composer as its text changes.
  - From the re-review:
    - `SkillChangeAsk.skill` is a `String` that builds a path; it should be a `Slug`.
    - `RunStartAsk.trust` is always `Bot`, and its `tainted` argument is overwritten by its
      caller.
    - `@dev_team` asks `dev`, while `#62_x` isn't a card.
    - `rpc/chat.rs` works out `mentioned` from `mentions()` rather than from `Asked`, and
      `chat` and `config` import each other (`Factory::asked` would end that).
    - Skill descriptions drop hidden characters where other text refuses them.
    - `NewChannelError` and `ChangeError` share a `Listed`, so they could be one error.
    - `Action` repeats `Capability::as_str`, and rules are still kept as `files` and `board`.
    - The proposal methods are still named `proposal.*` though they serve skill changes.
    - Two key names are written into prose ("once (1) or deny (n)") rather than taken from
      `answers()`.
    - An edited command's refusal of the answers that keep a rule isn't one of
      `answers()`' refusals.
    - No test pins that a comment whose run can't start leaves no comment.
    - `Outcome::writing` keeps a placeholder. `BoardWrite` copies fields of the run, and
      `apply` drops the asks without a word when the run is missing.
    - `Settle::Done` parses the call again, and `questions::summary` takes the answer back out
      of its own `<answer>` text.
    - `runs.rs` is 807 lines; `Planned` could be a module of its own.
    - `notes::leave` and `questions::checked` repeat the same recipient checks.
    - `card.created` doesn't carry `tainted`.
  - Nits: the reserved-handle rule lives in `rpc/me.rs`, plus small ones in each report.
- From the M3 review (not blocking):
  - A secret could be refused names Forge or the shell set: `PATH`, `HOME`, `USER`,
    `LOGNAME`, `LANG`, `TMPDIR`, as `CI` and `GIT_*` are.
  - What an MCP server writes to stderr is logged and told as it is; redact it first.
  - `forge-mcp`'s web sign-in page could listen for http on loopback only, with stdin closed.
  - The CDP connection's reader and writer tasks end when Chrome's pipe closes, not with
    the `Browser`: own them.
  - A first browser command other than `goto` starts Chrome only to say there's no page.
  - A line that runs Forge through `env forge …` or `xargs forge` isn't refused as running
    Forge (only a command named `forge` or `forged` is); it runs whatever `forge` the bot's
    `PATH` finds.
  - Downloads are denied for the page's browser context by name; headless Chrome already
    refuses them in a context it was asked to create, so no test fails without it. Keep it,
    and test it if a Chrome ever lets them through.
  - A refresh of an OAuth sign-in replaces what's kept only if something is; the Keychain
    has no replace-if-there, so it's a read then a write, and a disconnect between them could
    leave the refreshed token behind. `forge mcp disconnect` deletes again after the server
    has stopped, which closes it in practice; a Keychain item with an access group would
    close it for good.
- From the M3 re-review (2026-12-16, not blocking):
  - MCP: the fence is checked before the slot's lock, so a call racing a disconnect can send
    one request with the removed credential; check it again after `slot.lock().await`, or let
    the supervisor read the transport itself under the fence. `OAuthKept.signing_in` is a
    mode boolean (house rule: an enum or two types). The ask joins a local server's argv with
    spaces (`mcp::reach`, `kept::bound`), so `["sh","-c","a b"]` and `["sh","-c","a","b"]` look
    alike: show the TOML array. Running instances aren't matched to an edited or removed
    entry until a connect, disconnect or restart; nothing starts new instances after
    `stop_all` should refuse. Redaction relies on every `Store` being a clone of
    `daemon.cfg.secrets`: make that one constructor. Forge's own refusals (`Stopped`,
    `TimedOut`, not https) taint a run as "an error from the MCP server"; taint only for what
    the server said. The trust test's 500 ms sleep before its last check isn't needed.
  - Secrets: `learn_secrets` reads only names bots grant now, so a secret whose grant was
    removed isn't learned for redaction after a restart; `Given::values` gives a stored value
    under 8 characters set outside Forge (refuse it as `set` does); `prepare` could compute
    `Given` instead of leaving a placeholder.
  - Browser: `Policy.opened` silences refusals of the last allowed host for the rest of the run
    (clear it at the end of the next command); `decide_command` runs git-file and store checks
    on browser lines that need none.
  - TUI and CLI: `clean` keeps `\n`, so a server's error can print lines that look like
    Forge's; the Secrets paste branch belongs inside the `KeyMode` match; the "paste dropped"
    note goes to the chat log, unseen on other screens; the confirm question goes to stdout
    (use stderr) and its refusal without a terminal is untested; reply types that refuse
    unknown fields have no test; `McpToolAsked.arguments` can be worked out from `schema`.
- From secrets (M3): spec §16.2 lets you grant a secret on the Secrets page as well as in
  `bot.toml`; the page only says how to grant one in `bot.toml` so far. Granting there would
  be a change to the bot's `bot.toml` through `factory_edit`, as a team grant is.
- From the M4 sandbox fix: in `.git` a sandboxed command writes only what git writes as it
  works (`GITS_OWN` in `platform/sandbox.rs`). What it leaves out fails closed: `git bisect`
  (`BISECT_*` files), sparse checkout (`info/sparse-checkout`), submodules (`modules/`) and
  `git worktree add` (`worktrees/`). Add each only once it's known to name no setting, hook
  or other repository.
- From the M4 re-reads (2026-12-18), not fixed yet: your own config pointing into a project
  (`core.hooksPath=.husky/_`, an include) lets a sandboxed bot edit it; a file named `HEAD`
  anywhere in a run's folder is refused (fails closed), and so is any repository a command makes
  in it (`git init`, a clone, a test suite's fixture repos), which should be said where a bot is
  told it runs in the sandbox; a stale `packed-refs.new` a bot leaves makes your `git pack-refs`
  fail; the sandbox test of a hard link doesn't say which step was refused; a dev home that
  connected GitHub on a draft before f83ed61 may still hold `<factory>/github`.
- From the fourth M4 re-read (2026-12-18), not fixed: the before list is a text file split on
  newlines (a name with one can add a line); `Plants::before` scans on the async runtime; the
  quarantine folder is made with default permissions, not `create_private_dir`; `/git restore`
  (rpc/git.rs) runs git in the run's folder with no check first; a copy (`cp -c`) of a file
  with `uchg` keeps the flag, which stops the folder (only the bot's own).
- ADR 11 (Forge's own git runs walled; the plant scan is best-effort for yours), open: forged's
  git at a project's own path isn't walled; a `*_AUTOSTASH` a bot writes in `.git` makes a
  restore's checkout store that stash entry; after `brew upgrade git` walled git fails until
  forged restarts. The code-quality review's must-fixes: the git rules built twice
  (`Sandbox::keep_git`, `walled::keep_git`), the wall carried as text in the env (a caller that
  forgets it runs unwalled), four checks of what git reads as a repository (they differ only in
  characters APFS doesn't ignore: `.g\u200cit` is no `.git` to it or to git), and the plant scan
  on the async runtime. Known limits, each failing closed: a tracked file named `head` (any
  case) stops a restore partway, as it stops a sandboxed bot; a repository in the `reftable`
  format gets no snapshot or restore; a worktree whose folder something else deleted, or whose
  project is itself a linked worktree, leaves its record in `.git/worktrees`. Not tested: a
  project outside the temporary folders. Hardening left, each closing one of the three ways
  past the scan: bots' commands as a macOS user of their own, so forged stops every process of a
  run before it scans and when the run ends; refusing sandboxed runs where the folder holds a
  `HEAD` outside `.git`; moving out new links that lead outside the folder, dangling ones too.
- **A test's fake `git` refused, the real one runs** (`github::fetch` tests): a fake `git` in a
  folder under `target/` is refused when the checkout itself is in a temporary folder
  (`git::absolute_path`), and the tests then run the real `git`, which fetches from github.com
  with the test's made-up token, and fail. Found running the gate in a worktree under
  `/private/tmp`. The tests should refuse to go on when the fake isn't the `git` that runs.
- From the M4 review (2026-12-19, four reviewers on `draft/m4-3`), not fixed. Left, from before
  this branch: `(deny file-write-flags file-write-acl)` doesn't stop `setattrlist` setting an
  ACL (`ATTR_CMN_EXTENDED_SECURITY`) on a folder a command may write: a deny ACL there leaves
  the scan unable to read it (it stops the folder, failing closed) and the worktree unremovable,
  as `to_empty` fixes the mode, not ACLs. Clear ACLs where `to_empty` fixes the mode, and say so
  in `planted.rs`'s header, which claims no command can set one. By the same premise,
  `setattrlist` with `ATTR_CMN_FLAGS` likely sets `uchg` past `(deny file-write-flags …)` (not
  tried): an immutable planted file fails its removal and its move out (closed, but it stalls
  the clean-up); clear flags with the ACLs. Nits left from all four: a test of `beneath` claims
  a link's own mode is changed without following it, which only a race reaches; the long-log
  notifier test shows catching up in one look, not that only asks are read; the launchd,
  wall-network and long-log tests wait a fixed time.
  - *The ask still offers "always on this Mac"* to an automated run (it's refused when given):
    a `Keep` that leaves one answer out is a protocol change.
  - *Engine:* both daily budgets count only tokens spent, so many events at once start many runs
    (count what runs under way may still use); a `run_finished` routine on its own bot can
    never fire but loads; a look that ends during a drain may start runs; an automated run at
    depth 3 can't ask a question, which it isn't told.
    Code: `Look` is both a look's findings and the context for starting runs; event keys are
    strings parsed back for display, event kinds and fields read by string; the engine and the
    notifier each consume the log their own way.
  - *GitHub:* an answer over 8 MiB (pages of 100 pull requests with long bodies) fails every
    look of that repository for good; its looks run inside the routines' tick, and a rate
    limit's wait (`GithubError::Limited`) isn't kept to; a refused fetch (`http.postBuffer` in
    the project's config counts, as any `http.*`) still starts a run that fails, and five trip
    the breaker (holding the event needs a new outcome); two projects tied to one repository
    share its cursor, so the second sees no event; a reopen at the same commit has the opening's
    key; disconnecting keeps the cursor. Code: GitHub's HTTP client comes from `forge_mcp`;
    `events()` belongs beside `happened` in forge-core; states are strings; three shapes of one
    cursor; `GithubConfig::default()` can't look; `checks` reads only the first page (open,
    checks, merge are M5's, used only by tests now).
  - *Sandbox:* the drain after a line's last command may SIGKILL a process group whose id was
    reused (keep each leader unreaped until the drain ends); the scan runs twice per command;
    `Plants::before`/`Sandbox.made` take a mode boolean where `Workspace` has a kind;
    `walled::programs` runs `git --exec-path` unwalled on the async runtime once, and checks
    PATH folders, not git's real path; `Sandbox::plants()` makes a list silently when
    `keeping` wasn't called; `planted::quarantine` repeats `beneath`.
  - *TUI:* the switch state and a fired run's status are words in colour, no glyph; `/routines`'
    completion reloads only with the tab open;
    `forge::routines::{near, day}` repeat `view/text.rs`; the switch notes are written twice
    (`cmd/routines.rs`, `tui/calls.rs`); `keys/runs.rs` steps back by `step(2)`, true of
    three tabs only; `MIN_PROTOCOL_VERSION` went to 15 for additions alone.
- The plant scan reads the whole run folder after each pipeline, `node_modules` and `target`
  included: on a large worktree that is a cost per command, unmeasured. The quarantine folder
  in Forge's data is never emptied. A folder stopped for a plant is unlocked only by deleting the
  file Forge names; no command or TUI page says it yet. Seatbelt matched `.git` names in any case
  on this Mac even without the rules' own case classes, so the tests don't show those are needed.
- From the reviews of the Forge extension and of unlinking a project (not blocking):
  - A page that goes on to an address without content (status 204) takes 35 seconds to read.
  - `forge project link` to another folder isn't refused while a run waits: that run ends in the
    folder it began in, as the guide says of runs.

## Needs you

- **Phone Results and signed Done yes** (card #329, `forge/card-329`): backend and Swift wire/store support, no screens. Results lists only completed work in Done; a pending Done ask may preview its result pictures. A signed yes uses the existing Face ID and `forge phone answers` boundary; not-done stays card chat, as Onur chose on this card. New phone calls require an explicit factory and pictures arrive in bounded pieces. Review fixes bind acceptance to the revalidated signed arrival state, refresh phone Results/previews without `result.shown`, and test card-number overflow and the 200-result ceiling. `dogfood-run` is merged, including #304: formatting, workspace clippy and every Rust workspace test pass in three parts, including both descriptor tests. Re-review is requested; still waits for Onur's yes before `main`, with no installation or activation authorized. The operator, not Onur, allowed changing the obsolete Swift deny test for exactly `result.list` and `result.picture` on this branch only; every other refusal is unchanged. Commit `9dbaaca6` and its run report attributed that permission to Onur incorrectly. Onur has not approved the deny-test change.

- **The Mac app and all that came with it, into `main`** (2026-12-31; on `operator/mac-app` and
  `dogfood-run`). Most of it is code that limits bots or lets a phone in, so it goes in by your yes, and into
  the bots' Forge after that:
  - The Mac app (ADR 69): it answers asks, lets phones in, sets secrets, connects to a Forge on another Mac,
    makes a factory and installs a template. The bots' `show_result` tool feeds its Results.
  - From the iPhone: sending with the app lock (#209), answering with Face ID (#210, #212, #292), Forge's
    side of both (#287). Which asks a phone may answer is in spec-relay §6.
  - What bots may do: #131, #249, #256, #259, #278, #285, #288, #290, #291 and #293.
- **The relay on Cloudflare.** Nothing outside this Mac's network works before it: the steps, what they cost
  and how to take each back are in [guide/phone.md](guide/phone.md). The Forge that runs has to be the new
  build too.
- **Card #255 stays on its branch until #296, #297 and #298 are in.** Onur approved the removal
  and the eight small leftovers on 2026-12-31; the event log was let go too. The inventory and
  answer are in [tui-to-mac.md](tui-to-mac.md). Older completed entries below and above describe
  the client that existed then; deleted drawings can be read at commit `5316268a`.

- **Automatic backlog picks** ([ADR 61](../forge/knowledge/adr/0061-backlog-picks.md)).
  Local implementation only. Review the standing policy before installation and
  choose the first project, participating bots and label before offering work.
- **For the iPhone app** ([ios-setup.md](ios-setup.md) has the whole list): the app's id, under a
  domain you own, before the app shows your real factory (I6), and the Apple Developer Program,
  before notifications (I11). Joining can take days, and until then the app must be installed again
  every 7 days. Before I6, your login to Cloudflare for the first deploy of the relay (R4).
- **Bots click and type on the sites you switch on in the Forge extension** (what you asked for on
  2026-12-24, with your answer "Act without asking"; ADR 43, from `feat/reader-acts`). Built and
  tried in a throwaway Chrome, not merged. It loosens code that limits bots: a run that has read
  untrusted content opens pages, clicks and types without asking on a site you switched on. Yours:
  - **The merge, then the install.** After it, run `forge chrome-extension install` and click the
    reload button of "Forge Reader" on `chrome://extensions` in the bots' Chrome; it's called
    "Forge" from then on, as you chose on 2026-12-24. Until then the old one goes on reading. No
    site is switched on until you do it.
  - **The spec's words**, a proposal. §11, after "…a tainted run asks before it opens one": "In a
    Chrome profile you set up for bots, the Forge extension reads pages of the sites you list there
    (`forge browser read`), and bots click and type on the ones you switch on (`forge browser
    chrome`)." §16.1, after "…it can't send anything outside (email, comments on other repos)
    without asking": "except on a site you switched on in the Forge extension, where you gave that
    permission beforehand".
- **A card from outside goes into Ready by your yes, for your review** (your "Allow it" of
  2026-12-24; ADR 15, "Changed on 2026-12-24"; from `feat/ready-by-your-yes`). lead moves a find
  into Ready when you ask, and Forge asks you each time, also with `ready_card = "always"`. A run
  that read something from outside still makes no card in Ready and lets no waiting card start.
  It loosens code that limits bots, and changes two scenarios that held the old refusal. Yours to
  say: the spec's words (§6.2, §7.1, §8.1, §10.1, §16.1), which are a proposal.
  - **A message about a card runs on that card's project**, where it ran on the default one: a bot
    changes only the board of its run, so "move it" under any other board was refused. The line
    that confirms the run says so: `starts lead in shop`.
  - **The ask names the routines a move into Ready sets off.** It said "starts nothing: no bot is
    assigned to it" of a card that `draft-prospects` then gave to `writer`. So does an ask to move
    a card elsewhere, and both count what Forge's own move to In progress sets off. An ask to make
    a card in Ready still says nothing of them.
  - **Your routines still start on what a run that read something from outside does to a card**:
    makes it, assigns it, or moves it to a column that isn't Ready, with no ask where the bot's rule
    allows that. It was so before; §16.1 said such a run "can't start other bots", and now says this.
    The other way is that a change by such a run sets off none, or asks: say if you want it.

- **Automations are called routines** (ADR 40, your "rename automation to routines" of 2026-12-24; on
  `feat/factory-page`, not in `main`). It renames guarded paths, so it's yours to read before you
  merge it: `forge-core/src/{config/guarded.rs, config/load/routines.rs, template.rs}`,
  `forged/src/rpc/trial.rs`, migration 39 in `forge-store/src/migrations/steps.rs`, and `forge-proto`,
  now protocol 21. A factory from before is refused until its folder is moved, its two tables are
  renamed and `schema_version` is 3; Forge names each. Forge's own (`forge/forge.toml`) is changed
  here, so the daemon that serves it has to be of this build once this is in `main`.

- **The factory page, in the place of Runs** (ADR 38, point 3, your "I still see "runs" as page." of
  2026-12-24; on `feat/factory-page`, not in `main`), laid out by what goes on since your "Build it"
  of that day (ADR 41): what needs a look, now, next, done lately, and the way to all there is, with
  what's picked in full beside it. It reads one new call, `usage.summary`, which a bot's session is
  refused, and `run.list` says what a run was asked and what its bot last said: `forge-proto`'s
  `RunSummary` and `RunDetail` have new fields for that, so read `e1c2fb66` before you merge it,
  and `b7a79a33`: `run.list` also gives the older runs that haven't ended.
  Yours to say, as the drawing had them otherwise: `done lately` is the last 24 hours, not today, as
  a page about today is empty after midnight; `runs` is a line beside `log`, or older runs couldn't
  be reached; a failed run leaves `needs a look` when its bot tries the same work again, or after
  three days; a message from the page says `from factory`, and `run #152` if that's picked, but no
  bot's or routine's name; `p` pauses every routine
  there, and only `/routines resume-all` ends that.

- **Each board's own columns** (ADR 39, your "Accept it" of 2026-12-24; on `feat/board-columns`,
  not in `main`). It changes the code that limits bots, so read these before you merge it:
  `forge-core/src/{board/columns.rs, approval/cards.rs, config/{boards,guarded}.rs, routine.rs}`,
  `forged/src/tools/board/changes.rs`, `forged/src/runs/agent/board.rs` and `forge-proto`. What a
  bot may do still goes by what a column acts as, never by its name: a move into any column that
  acts as Ready is starting work, and `scenarios/board_columns.rs` has the refusals with own names.
  Yours to decide:
  - **On a narrower terminal the five columns show four, not three**, from 96 to 119 cells: as many
    as fit at 24 cells, as the ADR says of any board.
  - **An ask to make a card still says "Backlog" or "in Ready"** on a board that calls them
    something else; an ask to move one says the board's name.
  - **A bot can't propose a change to `boards.toml` yet**, so you, or a Claude Code session of
    yours, write it.

- **A server whose program isn't found says so** (your "Do this task here" and "Merge it" of
  2026-12-24; from `fix/mcp-command-path`). Birddog's `reader` never started and nothing said so:
  `node` is only on the PATH that `~/.zshrc` sets, which Forge doesn't read. Now `forge mcp test`
  names the program, the folders searched and what to do; `#all` says when the tools of a server
  you OK'd can't be listed; and a bot that may use a server and is offered none of its tools is told
  so, in Forge's words only. What starts is what started before. Decided by you with the merge:
  Forge goes on leaving `~/.zshrc` unread (`platform/login_env.rs`), since reading it could change
  which `git`, `node` or `claude` bots' commands get. Yours to say: the spec's words (§8.2, §11),
  which are a proposal.

- **Read-only Forge, built for the board** (ADR 38, your words of 2026-12-23; from
  `feat/bots-change-you-ask`, in your local `main` since the same day by your "Yes. Merge and
  try."; the points below you haven't answered one by one, so say what to change). You write "move it to
  ready" under the board, lead asks, you say yes, the card moves and its bot starts: driven in the
  real TUI with the fake `claude`. Bots have `move_card` and `edit_card`; the prompt is at the foot
  of every screen and `⇧tab` hides it; the board's `<`/`>`, `a`, `e`, `@`, `/new-card`, `/move` and
  `/assign` are gone (`c`, `⏎`, `o`, `p`, `v`, `^c` and `/workflow` stay, and `forge card` in a
  shell does all of it). It changes the code that limits bots: each of its refusals has a test,
  and five of them, switched off one at a time, each failed one. Yours to decide:
  - **The starter lead's rules**: `move_card` and `edit_card` always, `ready_card = "ask"`. A
    factory made before has none of them: each move or edit asks, and a move that starts work is
    refused, not asked, until lead's `bot.toml` has `ready_card`. forge-dev's own lead has none,
    and wasn't changed: say whether it gets the starter's line.
  - **A bot starts work only in a run your own typed message started.** Unasked, a move into
    Ready, or into Done when that releases a waiting card, is refused. ADR 38's first open point.
  - **What a kept answer lets through** (found by the agent that built it, reading its own code;
    not driven): with `ready_card` kept as always, a clean run of lead
    moves a card a tainted run wrote into Ready on your message without asking; while it asks,
    the ask warns. Lead moves a card to Done unasked when nothing waits for it. A tainted run's
    change of labels, priority or assignee doesn't taint the card (title and description do).
  - **The spec's words** (§9.3, §10.1, §17) are proposals in their own commits, and ADR 38's text
    waits for your yes.
  - **Small ones**: Waiting and a bot's Memory have no prompt; in the chat the prompt runs under
    the sidebar; a message from a page still ends in a line like `from board · #61`, which the
    prompt no longer shows; padding is one blank row over and under the text from 38 rows up.

- **Forge is ready, for your daily use** (your goal of 2026-12-22). The judge you asked for, a Fable
  agent, measured it against "0.x, ready for Onur's daily use": built from source, forged as your
  login item, bots in the real Claude Code. **Its last word, the same day: ready**, at 3abee87.
  Version 1.0 as the spec has it (M7, M8, a signed release) is far off.

  What it went by, besides the checks, is your install on your Mac, first of 456053e and then of
  3abee87: the login item; launchd bringing forged back after `kill -9`; stop and start; a secret
  set in the Keychain, read by the next build, and deleted; the upgrade; `--back` and forward again;
  one real run, whose command was given the secret and whose bot saw `[redacted]`; the notification
  of its ask, which macOS showed for a few seconds. A factory from 2026-12-14 was degraded, as its
  `forge.toml` predates Claude Code: you repaired it by hand, and d798fd8 and d18cfcd say how.

  Seen later the same day, when your Mac restarted: forged started by itself as you logged in, under
  launchd, a minute before the first terminal opened, and `forge doctor` found all of it well. You
  didn't say whether macOS asked about the Keychain at the upgrade: if it did, `FORGE_SIGN_AS` stops
  that.

  You then said yes to merging that into your local `main`: it's at 51c551c, the code you installed,
  with every check passed on that commit. The short README came after it, and you had `main` pushed
  to GitHub.

  On 2026-12-22 you said yes to accepting `candidate/0.1` as Forge, its changes to the code that
  limits bots included, and to merging it into your local `main`; before that, to merging
  `feat/budgets-skip-cached` (budgets don't count what a run reads again from the cache) and
  `fix/inherited-descriptors` (forged closes what it's handed when it starts). So **what's below "for
  your review" or "accept, or say what to change" and is built no longer waits**: ADRs 10, 12 to 26
  and 33 to 35 are "accepted for 0.x, may change". The entries stay for the questions in them, and
  say what to look at if you want one changed. What isn't built, and words for the spec, still wait
  for you.
- **Which files never merge by themselves** (spec §22.2, `never_paths` in `forge/forge.toml`; found on
  2026-12-23, when the folder was renamed). Nothing merges by itself yet, so nothing is open. But the
  list, in the spec and in the file, lacks some code that limits bots: `crates/forged/src/git/**`
  (most of the git safety net, as only `git.rs` is named), `crates/forged/src/runner/**` (the command
  runner's tests), and `crates/forged/src/browser/proxy.rs`. And `bots/**` and
  `policies/**` stand for folders at the repository's root, while this factory's are in `forge/`. Add
  these three, and `forge/**` in place of `forge/skills/**`? (Proposed: yes, before auto-merge is
  built.) Since card #177 how every session of Claude Code starts, and what one may have, is in
  `runs/claude.rs`, which is on the list; `crates/forged/src/runs/claude/**` (what a run's session
  tells, its tokens among it) and `crates/forged/src/limits/**` (the check of the session that reads
  your limits) aren't. (Proposed: add both.)
- **One web page marks every run after it** (spec §16.1; seen in the dogfood on 2026-12-23). A run
  that has read a page is marked, so is what it writes (memories, notes, messages, cards), and so is
  each run that reads one of those. Designer read two pages in run #114, and 14 of the 18 runs since
  were marked, though none had opened a page. A marked run can't use `ask_bot`, so developer's
  question to designer became an ask to you. The marks do what the spec says; what's missing is a
  way to take one off once you've read the text. Today that's saving the memory again as yours and
  deleting the marked one, as the operator did for the dogfood's on 2026-12-23, when you left the
  fix to it. Give the Memory tab a key and the command line a `forge memory trust N` that say "I've
  read it", for you only and never for a bot? (Proposed: yes, for memories and cards; a note and a
  message are read once and gone.) For memories ADR 67 decided otherwise: no key, and a run is told a
  marked one's number alone (card #280). Cards are left.
- **The whole codebase reviewed and cleaned up** (your request of 2026-12-22; in `main` since
  2026-12-23, by your yes, and on GitHub since that day). What's below still waits for you. Fable agents and
  then Opus ones read it area by area, others that wrote none of it reviewed the result, and `git log
  8d53e2b..a403bf8a` says what was fixed and why.
  Each commit that touches the code that limits bots ends its subject in `[limits]`
  (`git log --grep='\[limits\]' 8d53e2b..a403bf8a`), and four more say how a factory's files are
  written and trusted: `50596de7`, `49437add`, `17f02233` and `5e56fcdd`. A reviewer who wrote none
  of it ran 8.2 million git commands through the old and the new rules: all that was refused and is
  allowed now is a `git bisect` with `run`, `view` or `visualize` as a later word, which starts
  nothing.
  What's new there, and the spec doesn't say yet:
  - No config of a repository, a submodule or a worktree has git start a program for a bot, but
    for the cases in [HANDOFF](HANDOFF.md) §5. Where
    git goes by such a key whatever Forge sets, the command is refused: a rebase, cherry-pick,
    revert, pull or submodule where `pull.twohead` isn't git's own, and `gc`, `prune` and
    `maintenance` where `gc.recentObjectsHook` is set.
  - A bot's `git diff` works. It always failed, as Forge set `diff.external` to nothing, which git
    takes for a program. Where a config does name one, the diff fails and says to add
    `--no-ext-diff`. `--submodule=diff` is refused, and `diff.submodule` is always `short`: git would
    show a submodule's changes by the programs that submodule's own config names.
    One thing is weaker than before: a script's `git diff` inside a repository that Forge doesn't
    find starts the program that one names. Such a script can start any program itself.
  - A bot's git reaches a server by `https`, `ssh`, `http` and `git` only, and merges by git's own
    strategies only.
  - A snapshot is saved before `--abort` and `--skip`, `mv -f`, any `clean` but a dry run, and a
    push that deletes a branch on the remote. A push that would publish Forge's snapshots by a
    remote's own settings is refused.
  - A restore is refused while any run works in the same repository, whatever its project.
  - A factory file that was committed asks again where another factory links the repository.

  Say yes to these as words for spec §8.6, or reword them. What the agents left for you
  to decide:
  - **Git kept from starting any program but its own.** Forge finds what a config would start by
    reading the configs beforehand, and can't see a repository the command itself brings in: one that
    only the branch a bot switches to lists, or that `git add -A` adds before a `git status`. macOS's
    sandbox could hold every bot's git to git's own programs and `ssh`; the reviewer tried it on git
    alone, at 6 to 7 ms a command. `git submodule` needs a shell and would stay as it is. Build it?
    (Proposed: yes, as its own change.)
  - **Files kept in Git LFS**: a bot's `git add` of one stores the whole file in the repository, and
    says nothing, as Forge starts no filter. It did so before. Let bots' git start `git-lfs`, or
    refuse to add such a file? (Proposed: refuse, until you have a repository that uses it.)
  - **`git submodule deinit -f` and `submodule update --force`** can lose work inside a submodule, and
    Forge's snapshots can't keep it. Refuse them? (Proposed: yes.)
  - **`protocol.allow = user` in your git config** now keeps bots' git and Forge's own from that way of
    reaching a repository, as git's setting can't say "only if you typed it". `ftp://` and helpers
    such as `codecommit::` no longer work for bots, and nothing turns them on. Spec §8.6 says
    nothing of either. (Proposed: leave it so, and add a sentence to the spec.)
  - **`core.worktree` in a repository's config** can point git at a folder outside the project, and
    a bot's `git clean` there emptied it in plain git (not tried through Forge, whose sandbox should
    stop it). Refuse git where it's set so? (Proposed: yes.)
  - **A `+` in a remote's own `push` setting** forces a push without the snapshot a forced push gets.
    Count it as one? (Proposed: yes.)
  - **A snapshot's commit can still be pushed by its hash**, by a bot you let push. (Proposed: accept
    it; it takes a bot that means to.)
  - **A template's `.gitattributes`** can hide its files' changes in `git diff` and on GitHub; Forge's
    own preview shows them. Refuse names that start with `.git` in a template? (Proposed: yes.)
  - **An empty `FORGE_HOME`** means your everyday Forge. A script whose `mktemp` failed would reach it.
    Refuse to start instead? (Proposed: yes.)
  - **A secret may be named `PATH`, `HOME` or `TMPDIR`**, and then replaces it for the commands it's
    given to. You name them, so it's a slip, not a hole. (Proposed: refuse these names.)
  - **A database file that's read-only** opens, and then every write fails. (Proposed: say so at start.)
  - **What another bot wrote isn't marked as such everywhere**: a workflow step's output, and bots'
    messages in a channel's history, reach the next bot without the fence that notes and web pages
    get, so a message that holds "you: …" could pass for yours. Fence them? (Proposed: yes.)
  - **One factory that can't be opened** keeps `forged` from starting at all. Start with the others
    and say which one failed? (Proposed: yes.)
  - **Your own settings files** (`local.toml`, `me.toml`, `daemon.toml`) aren't synced to the disk
    when they're written; a power cut at that moment could leave one empty. (Proposed: sync them.)
  - **A `claude` that stops saying anything halfway** keeps its run going until you stop it; only one
    that never says a first word is told to you. Tell you after ten quiet minutes? (Proposed: yes.)
  - **`forge` is built with some optimization in development**: its tests take 5 s instead of 34 s,
    and after an edit one test starts up to 2.5 s later. (Proposed: keep it; it's one block in
    `Cargo.toml`.)
  - **A new migration** could index `runs(workflow_run)` and `runs(created_at)`, and make the log's
    text search fast (81 ms on a store of tens of thousands of events). (Proposed: wait until it's
    felt.)

- **A stopped command's leftovers are killed, for your review** (`7cf3a69`; the command runner). A
  command that was cancelled or ran out of time could leave a process running, if the command
  itself ended at SIGTERM and what it had started ignored it and held no output. Forge now waits
  until nobody runs in the command's groups, and kills whoever does after five seconds. The judge's
  note: were a group's id given to another program within the 20 ms between two looks, that one
  would be killed; ids would have to run round once in that time. Card #84's
  flaky test was this wait missing. The other flaky test (card #77, `f9e5c5b`) checks that a session's
  token is refused once its run has ended. It waits now until the session is closed, and takes
  either of the two refusals until then; anything but a refusal still fails it.
- **A stopped command is ended with all it started, for your review** (card #272; the command
  runner). What had a process group or a session of its own went on. Forge now finds it by parents
  and groups in what `ps` lists, and looks again right before each signal, so a number that was
  given out again isn't hit. The SIGKILL for what still holds the output comes after a look too. What
  can't be ended is said in the command's result. *Not found:* a process that left the command's
  groups and whose parent ended before a look saw it. The spec says so in §8.2, and what holds for
  a command that ends by itself, which is as it was, but for a group that's a stranger's by then.
- **A run whose Claude Code says nothing waits, built from card #81, for your review** (`a3881fa`
  and the commit after it; it changes how a session starts, `runs/claude.rs`, and the protocol,
  17). After a minute without a word the run is `waiting: start`, you're told in its channel and by
  macOS, and it goes on by itself. The time until the first word isn't counted. Words for the spec,
  after `waiting: provider` in §7.2: "`waiting: start` is a Claude Code that was started and says
  nothing, as when macOS asks you about it after an update: you're told, and the run goes on by
  itself once it starts. The time until a session's first word doesn't count towards the run's
  limit." And in §17.2, among what Waiting lists: "a run whose Claude Code doesn't start".
- **`forge` says when another build of forged runs, for your review** (`70b8596`; it adds an
  optional `program` to `daemon.status`: the path, size and time of the file forged was started
  from). `forge status`, `forge doctor` and the footer (`! another build of Forge runs`) say so until
  forged is restarted.
- **A mention's message stands once, built on card #68, for your review** (`3c492dd`, `3d49cb4`,
  `32c6df5`; it changes the protocol, 18: a mention's ask may say where its words stand, and 17 is
  still spoken both ways). Its words for the spec, developer's and designer's (say yes or reword):
  §6.2, after "nothing starts.": "Its card says who mentioned you, where, and how to answer; the
  message stands once, in its channel as the bot wrote it and in Waiting above the card, and `o`
  brings it into view, or opens the card it was written on." §17.2: "`o` opens the channel it arose
  in, at the message for a mention", and "mention" among the kinds. §17.3: "open linked run, file or
  message".
- **Projects (ADR 46):** accepted on 2026-12-25, with [its design](design/projects.md) and its order of work.
  What's left for you: a review of each step that changes the protocol, the database or what bots may do.
  - **Step 3a, a project is one thing in the database** (card #117; protocol 23, database 41). It
    changes the code that limits bots: which board and which folder a run may touch follow from its
    place alone. Copy `home/` before the dogfood runs it: the database and `local.toml` are brought
    along one way.
  - **Step 3b, a project has the chat and channels go** (card #120; protocol 24, database 43). It
    changes the code that limits bots: who reads a project's chat comes from the database alone, and
    `channels.toml` decides nothing. It's still among the guarded files, as `boards.toml` is, so a bot
    can't write one that stops the factory. This build refuses a factory whose `channels.toml` lists
    more than `#all`, and says which commands make the projects; `forge/channels.toml` is gone. The
    glossary's words for it wait for your yes: `#all`, Project, Main project, Project's chat, In (a
    chat) and About (a project), which take the place of Channel, Member, Default bot, Channel
    instructions and Channel change.
  - **Step 3c, the terminal's sidebar, a project's chat and its board** (card #123; protocol 25: a project
    says it's quiet, a bot the card it's on, and `board.show` takes `all`). Nothing changes in what bots may
    do. Its words are in the spec's §17 and DESIGN.md as designer proposed them. Forge's lines about cards
    and the marks after a card's number are the next card.
  - **Step 3c+, the lead's chat takes the place of `#all`** (card #127, ADR 50; no change to the protocol or
    the database's version: the place is still called `all` in both). The lead's own chat is merged into it
    when the factory is loaded, one way: every bot then reads what you once said to the lead alone. This
    build refuses a factory without a lead, and says the line that names one.
  - **A project is one page, 1: the lead's tab and the list of all projects** (card #147, ADR 54; no change to
    the protocol, the database or what bots may do). The lead's chat is the first tab and has the whole width,
    and Waiting stands under it. `projects` opens on all projects, or on the only one, and the page of the quiet
    ones is folded into that list. A project still opens as its chat with the sidebar, and `board` is still a
    tab: cards #148 and #149. forged reads `from projects` and `from projects · #61` as a page's line, so a stop
    sent from there is a stop. Its words are in the spec's §6.1, §6.4 and §17, in DESIGN.md and in PRODUCT.md.
  - **A project is one page, 2: its cards beside its chat** (card #148, ADR 54; no change to the protocol, the
    database or what bots may do). A project's list has its name and its cards by column; at its right stands
    the project's chat, or the card that's lit, whose page and ask open in place. A card's number opens it
    there, from anywhere. `esc` goes one level out, so where a card was opened from is no longer kept. Each
    project, each card and the lead's chat has a draft of its own. The sidebar is gone, and with it its list
    of bots: another bot's chat opens with `tab` from its memory (`/memory qa`). `b` opens the board tab, which
    stays until card #149 has the columns on the page; until then the header at 80 columns has no room for
    the factory's name. Its words are in the spec's §6.1 and §17, in DESIGN.md, PRODUCT.md and the guide.
    Each place says when what was said there loads or didn't, and a message that wasn't posted is its draft
    again. An ask that's too tall is cut before words a bot set apart with blanks.
  - **A project is one page, 3: only the columns** (card #149, ADR 54 as you changed it on 2026-12-26; no
    change to the protocol, the database or what bots may do). A project opens on its cards in columns, with
    the rows `chat` and `about` over them, and each of these opens over the whole width. The list beside the
    chat goes, and with it `b`, `^j/^k`, `p`, the `board` tab and the list's width in Settings. A `tui.toml`
    that still names them loads. A message from a card's page ends in `from projects · #61`; forged still
    reads the old `from board` line of an older TUI as Forge's own, so a stop sent from there is a stop. Its
    words are in the spec's §17, DESIGN.md, PRODUCT.md, ADR 50 and the guide.
  - **The places at the left, and their views on top** (card #196, ADR 58; no change to the protocol, the
    database or what bots may do). The row of tabs, the page of all projects and a bot's own chat go; the
    sidebar, a bot's `work` and Waiting as a page come, by
    [design/sidebar-screens.md](design/sidebar-screens.md) (the TUI's `the_places_as_drawn` and
    `every_other_page_as_drawn`). A bot's `instructions`, `permissions` and `skills` wait until forged sends
    them, the faces for card #195. Its words are in the spec's §6.1, §10.4 and §17, DESIGN.md, PRODUCT.md
    and the guide.
  - **The name Travis goes** (card #197, ADR 58; no change to the protocol, the database or what bots may do).
    A new factory's lead is `lead`, its chat is the factory's in all that Forge writes, and a project's chat
    has one name on a screen, `shop's chat`. After you send, a narrow prompt's rule leaves out whole facts and
    keeps the names nobody has. `n` takes your words on a permission ask too, and on Waiting as on the card
    (the wire for them is card #118's). Its words are in the spec's
    §6, §8.4, §10.1 and §17, the glossary, the guide and ADR 50, 51 and 53.
  - **Nothing is written in single bots' chats any more, and setup interviews go** (card #132, ADR 51 and 58;
    database 50, no change to the protocol's number). It takes `finish_setup` and its permission out of the
    code that limits bots, and decides who gets a message. A message, a stop or a `!` line for `@qa`'s chat
    is refused, and the refusal says where to write; `!` output starts no run anywhere. What waited in such
    a chat moves to the factory's as the database is brought along. A setup's run that still waited only
    reads the project's files, as before. Its words are in the spec's §3, §6 and §10.2, the glossary, the
    guide and ADR 23 and 51.
  - **A name or a card's number in code asks nobody** (card #136, ADR 33; no change to the protocol or the
    database). It decides who gets a message: `@qa`, `@all`, `#62` and a stop in code are text, in yours and
    in bots', and bold, italic or struck marks no longer hide a name. Its words are in the spec's §6.2.
  - **A bot you tag reads the chat, in the project or not** (card #236, ADR 64; no change to the protocol or the
    database). It changes what bots may read: your own message that names a bot in a project's chat has it start
    from the newest 30 messages there, for that run. Another bot's request you approved, `ask_bot`, a routine and
    a workflow's step read what they read before (`runs/conversation.rs`, `scenarios/asked_from_outside.rs`). Its
    words are in the spec's §6.1 and §6.2, the glossary and the guide.
  - **A finished card asks "done?" once nobody works on it** (card #243, ADR 65; protocol as it was, with
    one new field that may be missing, `to_do` of work that didn't come in; database 55). It changes when
    you're asked and what about: every run on the card since your last no, with the last words of the newest
    that completed (`forge_store::cards::finished`, `board/done.rs`, `scenarios/quiet_cards.rs`,
    `scenarios/asked_again.rs`). A move to Done answers for them only if the card's branch has nothing left to
    bring in. The upgrade ends the open asks, and each comes back once its card is quiet. A card in Done whose
    work didn't come in, or did without your files, is told of with a notification. Its words are in the
    spec's §8.4 and §10.1, the glossary and the guide.
  - **Step 7a, a card works in its own copy of the repository** (card #121, ADR 49; protocol 24, database 44).
    It changes the code that limits bots: which folder a card's run reaches, and which branches its git
    may write there.
  - **Step 7b, your "done" brings a card's work in** (card #124; protocol 26, database 45). It changes what
    limits bots and what writes in your checkout: only your yes to a card at a commit starts it, Forge's
    git moves that one branch and your files with it, and a folder's checks run what a bot wrote. Moving
    a card to Done, by you or by a bot for you, merges nothing. The iPhone app doesn't know what the
    protocol says of it yet. The glossary's words for it wait for your yes: Done says more, and Coming in
    and Check (of a folder) are new.

- **The spec's words for the new look of the TUI** (you asked for the polish on 2026-12-21; built
  on `draft/m6`, the spec not changed yet). Say yes, or what to change:
  - §17.1, "one accent color, green and coral for status and diffs only" → add "a bot's Markdown and
    code have cool colors of their own, none near those".
  - §17.1, "(a bot's spark, `#`, `›`)" → "(a bot's spark, `#`, `›`, your `▌`)".
  - §17.4, "your messages are headed "you" in the accent and nothing beside them" → "your messages
    are headed "you" in the accent, with a bar in the accent down their side; a bot's have a faint
    bar, and nothing else has either there (`▌` and `│` without color)".
  - §17.1, "You can drag the line between the sidebar and the chat" → "the sidebar's edge": space
    is between them, not a line; every line down a screen is solid, as you asked.
  - §17.1, new: "A gray background is only behind what needs you: what's picked, an ask, and a list
    or a box open over the page", as you asked.
  - §17.2, "Each card is two lines" → "Each card is its title, over two lines when it's long, and a
    line for its bot and state".
  - §17.1, "and as `● on` before how to send" → "then as `● Forge is on`, and as `● on` before how to
    send". While it isn't on, the footer says "○ starting Forge…" or "× Forge stopped · starting it
    again…".
  - Waiting's group of runs that stopped halfway is named "interrupted", and a new factory opens with
    "Welcome to Forge".
  - §17.4, after "the message's text starts under the name", add "Messages one bot writes in one run,
    with nothing between them, stand under one name until 5 minutes have passed; with details on,
    each has its own."
  - §17.3, "a question, permission ask or approval takes the keys until answered or dismissed" → add
    "`↑`/`↓` pick one of its answers (`tab` in Waiting, whose arrows move its list) and `⏎` gives the
    one picked; none is picked at first; each answer's own key works as before".
  - §17.3, "letters type text; only `⏎`, `esc`, `^` combinations act" → "letters type text where the
    cursor is; the arrows, `home`/`end` and `alt` with an arrow move it; `alt+⏎`, or `\` then `⏎`,
    starts a new line in a message; `↑` with nothing written brings back the message you sent here
    before". A message may then have several lines, and a paste into one keeps its lines.
  - §17.3's **The mouse**, now three things and "No click answers an ask, runs a command or starts a
    bot", → "Everything but copying has a key too. The wheel scrolls the text it's over, and moves
    through the list it's over as `↑`/`↓` do, never out of it. A click goes to a screen or tab, a
    channel, a bot, a line of a list, a card (again to open it) or a place in what you're writing.
    Dragging over text copies it, within the part of the screen it starts in; dragging the sidebar's
    edge resizes it. No click answers an ask, runs a command, changes a setting or starts a bot.
    `/mouse` gives the mouse back to the terminal until you run it again."
  - §17.3, after the table: "What can't be undone asks first, in a box over the page: what goes, what
    stays, `y` for yes and any other key for no. `⏎`, a paste and the mouse never say yes." You asked
    for it on 2026-12-21. `/remove-channel` and discarding a run (`d`, `/discard`: it deletes the
    worktree the run had, with changes it hadn't committed) ask now, and deleting a memory or a secret's
    value and disconnecting a server ask in the same box (5c88bda); they asked on their own line before.
  - §6.4, after "it never guesses a run": "A command sent without words it needs opens its form over the
    page, with what you typed filled in: a field for each word that's yours, a list to pick from for
    each the command offers. `⏎` acts on the line you're on: it leaves a field, picks or ticks a
    choice, and on the last line, which says what it will do, sends; held down, it stops there. `tab`
    goes to the next part, `esc` closes. A refusal is said in the form, which keeps what you wrote. No
    form opens that nothing could come of: the chat says why. Typed in full, a command runs without
    one." You asked for it for `/new-channel` on 2026-12-21; the others that need words have it too,
    and all look as designer sketched them for card #79.
  - §17.3, "The TUI has four focus states" → "five", the fifth: "**a box over the page** (a warning or
    a command's form has every key but `^q`, and an ask that comes meanwhile waits behind it)". `^c`
    doesn't stop a run while one is open; `esc` closes it first.
  - §17.3, on lists, after "letters act on what is selected" → add "(a letter held with `^` or `alt`
    isn't one)". `^d` in Waiting discarded a run before.
  - §17.3, new: "Scrolled up, the chat says `↓ newer messages` on the rule above the composer; a click
    on it goes to the newest, and so does `end` while nothing is written."
  - §13.1, before "Forge opens straight into `#all`" → "With no factory yet, Forge asks which code
    the bots work on and where the factory goes, and makes it: the Git checkout you started it in
    and `~/factories/<its name>` are filled in. It opens no folder that holds a factory already; it
    names the command that does."
  - From designer's sketch (card #78), not built, yours to choose: lines of at most 80 columns
    instead of 100 (code and tables keep 100), a fainter `│` before a bot's words, and a `tainted`
    mark on the messages a bot wrote after reading outside content (this one changes `forge-proto`).

- **What you asked for on the call, 2026-12-20** (the pages; accept, change or refuse each ADR on
  its own). The call was written down by speech recognition, so check that each says what you
  meant. Nothing below is built or in the spec until you say so.
  - **ADR 28, the client only:** text drawn as Markdown in the chat, cards and files; `o` opens
    a file in your own app; search on the board and a label picker. *Recommended:* yes; the
    bots can build it from cards as soon as you say so. The chat's messages are
    done already (cards #51 to #54, as you asked on 2026-12-20).
  - **ADR 29, the board is the bots':** you ask a bot for changes, and archive. It turns around
    §10.1 (only you move cards) and touches §7.5 (moving a card to Ready is your OK to start a
    run), so it keeps starting work yours. *Recommended:* yes, with Done staying yours at first.
  - **ADR 30, files:** what a file is for and which bots are given it, and a folder in
    `knowledge/` as a group of its own. It needs a `forge-proto` change. *Recommended:* yes,
    with the folder alone deciding the group.
    A project's `PRODUCT.md` and `DESIGN.md` listed there too, skills on the bot's own page: you
    agreed to that split on 2026-12-20, so only the rest of the ADR is still to say yes to.
  - **ADR 31, routines:** in the header in place of runs; shown on their channel; one switch
    that makes a routine wait for your OK. A bot as the one who approves is left out, since
    §7.5 says bots never can, and so is email, which the spec has in 1.1. *Recommended:* the
    header now, the rest after M6 is merged.
  - *Not in an ADR:* the page for tokens and metrics stays under "Nice to have, after 1.0".

- **ADR 34: no program gets a connection that isn't its own: built, for your review**
  (`28e129e` on `draft/m6`, one commit to revert whole; it changes the command runner, `server.rs`,
  `runs/claude.rs`, git's start and the MCP client). A program a bot starts could, rarely,
  inherit a connection Forge was just accepting: from yours it could read what you send, a secret
  you set included, and answer in Forge's place. You said yes to building it on 2026-12-20; the
  ADR stays proposed until you've read the change. Beyond the ADR as first written, the lock
  covers the command runner's pipes, listeners and the browser proxy's connections too. Left:
  the HTTP client's connections, over TLS.

- **A descriptor forged is given when it starts reaches every program it starts** (found
  2026-12-20 in the dogfood; **fixed** in 8e0644e, merged with your yes on 2026-12-22). ADR 34's lock covers what forged
  opens, not what it inherits. `forge` starts forged (`spawn_detached` in
  `crates/forge/src/launch.rs`) with every descriptor the client holds that isn't close-on-exec,
  and nothing in forged closes or marks them, so each command a bot runs gets them too. In the
  dogfood the TUI, running in the Claude app's terminal, started forged again after a restart;
  that terminal's shell holds a pipe as fd 11, so every bot command had it, and forged's
  `descriptors` test failed inside run #103 (all 800 programs saw `/dev/fd/11`). It passes in
  `check.sh`. A forged that launchd starts as a login item most likely gets none, so this is a
  forged that `forge` starts: with `FORGE_NO_LAUNCHD`, or the next `forge` after
  `forge daemon stop`. The fix changes how forged starts and so what bots' commands get
  (§22.2): forged closes every descriptor above 2 before it opens anything, however it was
  started. A test starts it with a pipe too many and sees that nobody holds it afterwards; tried
  with the real `forge` as well, which left a file open to forged before and doesn't now.

- **Settings, redesigned on card #73 and built on card #71** (spec §17; say yes or reword).
  You asked for `⏎` in place of `space`, a page you can understand, and one layout. Designer's
  sketch: `⏎` acts on every row you can pick and the footer says what it does (`space` and `s`
  still work); a row Settings can't change (a project, the factory's files, a server that needs
  nothing) can't be picked, and its section says where it's changed; every section opens with
  one plain sentence; one left edge and one value column; the sidebar's width is set with `⏎`
  and `←`/`→`. Proposed spec words:
  - §17.2, settings, after the sentence that ends "MCP servers and secrets." (which has card #74's
    words since 2026-12-23): "`⏎` acts on the selected line and the footer says how; a line Settings
    can't change can't be selected, and its part says where it's changed."
  - §17.1: after "You can drag the line between the sidebar and the chat with the mouse", add
    "or set it on Settings with `⏎` and `←`/`→`".
  - §17.3's table: "toggle, pin, pause | `space` (`⏎` on Settings)".
  - §17.2 too (developer's, from building it): "where rows no line stands on would be skipped,
    ↑/↓ scroll by a screen less 2 rows, and nothing acts on a line scrolled out of view."
  Built on card #71 (a69456d, 1b723da; designer checked it: "looks right"). One more for you: the 80×24
  test's list of what a screen hides unsaid gained an entry: while the sidebar's width is
  changed, the rest of the page stays out of view until `⏎` or `esc`, as when you type a
  secret's value. Left out, each a card of its own if you want it: showing `forge.toml` or a bot's `bot.toml`
  in Forge (card #72, needs a new forged request). Changing the default project
  (you said yes) is card #74, below.

- **The default project, built on card #74** (accepted by you on 2026-12-23 with ask 313; `68f8419`,
  with `30862d4` and `e5f03d3`, in `main`). You said yes to it on card #73. `⏎` on another project in
  Settings, or `forge project default <id>`, makes it the default on this Mac: a new request, `project.default`, writes it to `local.toml` as linking
  does. Refused, each saying why: a project that isn't linked here, a name that isn't valid, and a
  bot's session. A forged from before refuses it, and the CLI and Settings say to restart it. Runs
  already started and cards already made keep their project. Checks: `check.sh` on `e5f03d3`, 2183
  tests, 0 failed; each of its 8 refusals and guards, switched off, fails a test; designer: "looks
  right; nothing to change". The spec has its words: developer's, with designer's `⏎` for `space`
  (§4, §14.4 and §17.2).

- **The board's `a`, `e` and `@` in a box, sketched by designer on card #80** (overtaken on
  `feat/bots-change-you-ask`, where those keys and their forms are gone, ADR 38; say yes or reword;
  built in 1e6512e and f1dbabc, and nothing in them starts work the prompts didn't start before):
  - §17.2, board: "`@` assigns it" → "`a` adds a card, `e` edits one and `@` assigns it, each in a
    form over the page whose last line says what `⏎` does, and whether that starts work."
  - §17.3, the fifth focus state proposed above: "a warning or a command's form" → "a warning, or
    the form of a command or of the board's `a`, `e` and `@`".

- **A test of the wall around git, changed by the operator, for your review** (`a_promisors_fetch_is_walled`;
  only the test, no code that limits bots). It passed with the wall taken away, since Forge's rule of
  https only stopped the same fetch. That rule is off in it now, and it fails without the wall. It also
  failed about 1 time in 200 under load, when git died of the refused fetch: it reads again then, and
  checks each time that the program never ran.

- **Card #60 against the real Claude Code** (one short run, on your subscription): whether it
  sends its first event before or after it saves a session. Forge now resumes a session once it
  heard from it and starts afresh otherwise; if the real one says something before it saves, a
  stop in that gap still fails as before. Only the fake `claude` has been tried. *Recommended:*
  try it with the next live test you allow.

- **M4 is merged** (2026-12-22). What its review left is under "From the M4 review" in the
  follow-ups. Say whether what M4 leaves goes where its boxes propose: which run made a commit and
  one worktree per workflow run to M5 (built), `error_source` events to M7 (whose Sentry source is
  started on `draft/m7`).

- **ADR 13: which run moved a ref is observed, not read from trailers** (M5, `draft/m5`;
  accept, or say what to change). It changes the git safety net. Three things in it are yours
  to say: a bot with `sandbox = "never"` in a workflow can leave a process that moves a ref
  after forged looks, which then starts a chain as a new root (*recommended*: workflow steps
  always sandboxed); a push of a commit to a URL rather than a named remote isn't seen, so a
  pull request it updates has no cause (*recommended*: leave it, or refuse bots' pushes to a
  URL); and a commit of yours made while an interactive bot's command runs in your checkout
  is taken for that run's, so that bot's own routines skip it (*recommended*: keep it, it
  errs toward fewer runs; the other way is to pause looks while such a command runs).

- **ADR 14: forged commits a workflow step's work; the step's bot doesn't** (M5, `draft/m5`;
  accept, or say what to change). A step's bot can't commit in its worktree, since the sandbox
  keeps your repository whole (`37cfbb4`); forged's walled git commits what changed when the
  step ends (probed: it switches, adds and commits on `forge/<workflow>-<n>` in a worktree it
  made). The other ways were letting the bot's sandbox write your repository, or a clone per
  workflow run. It also asks for the GitHub token for forged's `git push` of a workflow's
  branch, handed over as for its fetches (ADR 10's answer covered fetching only).

- **ADR 16: a routine that starts a workflow** (M5, `draft/m5`; accept, or say what to
  change). §9.1 says only that a routine may start a workflow; the ADR decides which
  trigger gives which workflow input, that a workflow action takes no `instruction`, what
  steps are told, that a workflow's own work doesn't start it again, and that it tells in
  `#all`. Two things to say beside it:
  - Its breaker: §9.1 switches a routine off after 5 failures in a row, but a workflow run
    doesn't fail, it pauses for you (§9.2), so nothing trips it. Say whether a paused workflow
    run counts (*recommended*: yes, once it has waited a day) or not (as built; `daily_tokens`
    and the depth cap still hold it).
  - A pull request's code: a routine on `pull_request` can't start a workflow with a
    `tests` or `regression_proof` check (refused at load), as the check would run anyone's
    code unasked where the sandbox reads your files and reaches the network. Say if a pull
    request from the repository itself (not a fork) may, or if such a check should ask you
    first.
  - A workflow routine `on = "card"` starts from any card made, a bot's Backlog card too, so
    a bot can start a workflow run without your request (a shell-started lead did, in
    `a_tainted_card_taints_each_step_of_the_workflow_it_starts`). §9.1 allows it, as you trust
    the file; it's the one way besides ADR 15's that a bot's card starts work. Say if it should
    start only from your cards (`skip_if_author` names bots one by one today).

- **ADR 19: a bot's brief is a proposal you accept** (M5, `draft/m5`; accept, or say what to
  change). §9.3 step 1 has lead write the spec in `knowledge/briefs/`, but bots can't
  write the factory (spec §8.6), and a brief isn't a skill. Built as the ADR proposes: a
  `propose_brief` tool offered only by its own `[permissions.board]` rule (no rule is never),
  a new file only, written on your accept, uncommitted. Once you accept, say if the default
  team's lead gets `propose_brief = "ask"` (no bot has it now, forge-dev's included),
  and if a brief should also be changeable once written (*recommended*: not yet; a new name,
  or your own edit, until a team needs it). Accepting it changes the spec: §8.1's "A bot's
  board actions are `create_card` and `comment`" names `propose_brief` (with ADR 15's
  `ready_card`), and Appendix A's `proposals(kind …)` gains `brief`.

- **ADR 20: a regression proof runs the new test on the base and on the head** (M5,
  `draft/m5`; accept, or say what to change). §16.3 says the new test must fail before the fix
  and pass after, but not which test is new or what runs it, and the test is written after the
  fix, so the commit before it has none. Built as the ADR proposes: the step's `commands` (the
  team's, never a bot's) run on the base alone, which must pass; on the base with the files the
  steps it `needs` committed, which must fail; and on the head, which must pass. Three things
  to say beside it: a base that fails alone asks you rather than failing the step
  (*recommended*, as built: no attempt mends the base); a test in a file the fix also changed
  brings the fix onto the base, so the proof fails (a false failure, never a false proof; the
  team puts the regression test in a file of its own); and any exit code but zero on the base
  counts as the test failing, one that doesn't compile there too, which shows the fix is
  needed but not that the test checks the bug (say this before §9.5's auto-merge leans on the
  proof). The check takes three times a `tests` check's time.

- **ADR 21: a template is installed from a commit you previewed** (M6, `draft/m6`; accept, or
  say what to change). §13.2 and Appendix B don't say how a template in a repository is named,
  which URLs and credentials a fetch may use, what keeps a template's routines off on a
  teammate's Mac, or what installing trusts. Proposed: `https` and local URLs only and never a
  credential (a private template is installed from your clone); a bare fetch of one commit read
  without a checkout; only §13.2's layout, with size caps and no secrets; names kept and clashes
  refused, so Appendix B's internal `<template>/<bot>` ids aren't built (a `/` in an id would
  reach every place a bot's name is a folder, a branch or a mention); installing trusts what it
  writes on this Mac; and a template's routines start off on every Mac. A local repository is
  read in place, walled, not fetched, and its path on your Mac is what `forge.lock` records (in
  a file the team shares). A template whose bot names an MCP server the factory lacks is
  refused, as any bot's rule for one is. Built as M6 says. `p` takes only a narrowing, as ADR 21
  says what counts, and `forge.lock` keeps the template's hashes, so a narrowed bot is your
  first change to it: say if either should differ. The `/install` form has no mockup in
  `docs/design`, so it's built from the spec's words.

- **The redactor counts `GIT_CONFIG_KEY_<n>` values as secrets** (secrets code, §22.2;
  found by forge-dev's developer while dogfooding, 2026-12-19). `redaction::with_dotenv` keeps
  the values of forged's own variables whose names `looks_secret` (it matches `KEY`), so git
  setting names a shell passes as `GIT_CONFIG_KEY_<n>` (`core.fsmonitor`, …) are blanked in
  command output. A bot's `run_command` sets them, so inside a bot's run two scenarios fail
  (`commands::commands_run_in_your_checkout_and_every_part_is_checked`,
  `secrets::a_granted_secret_reaches_its_command_and_only_its_name_goes_anywhere_else`); they
  pass outside. Say which: `looks_secret` stops counting `GIT_CONFIG_KEY_<n>` (with a test
  for every name it still counts), or a forged setting for the environment the redactor
  reads, for tests only; or leave it.

- **ADR 26: a template update keeps your changes, file by file** (M6, `draft/m6`; accept, or
  say what to change). Appendix B says only that updating "shows a three-way diff (locked
  base, your copy, upstream) as a proposal". Proposed: each file is taken whole from the
  template where only it changed, kept where only you did, and kept where you both did unless
  you take the template's by name; lines are never merged, as a `[permissions]` merged from two
  would be rules nobody wrote. "As a proposal" is read as a preview you apply, as installing
  is, not a row in Asks; a routine the update adds or changes ends switched off. Say if a
  proposal should wait in Asks instead, or if lines should merge where they can.

- **ADR 25: a retro is a routine on a card coming into Done** (M6, `draft/m6`; accept, or
  say what to change). §5.4 doesn't say how a retro starts or what retro-bot reads. Proposed:
  the routine matcher starts it (once a card), `[action] channel` sends it to `#retro`,
  and a card routine's run is given the card's runs and comments. Three things are yours:
  whether adding retro-bot from the starter writes that routine, off at first (each card
  done would be a Claude run); what a retro's numbered proposal is and which forms it opens,
  as `/new-skill` and `/edit-bot` don't exist yet; and what "invites the bots concerned"
  should ask.

- **ADR 24: a bot's glossary term or decision is a proposal you accept** (M6, `draft/m6`;
  accept, or say what to change). The spec doesn't fix `GLOSSARY.md`'s format or how a
  decision gets its number. Proposed: a term is a row of the first table with a Term column,
  written into the glossary as it is when you accept it; a decision is numbered when you
  accept it; each by its own board rule, which only the starter's domain-expert has. Unlike
  ADR 19, which kept lead's `propose_brief` back until you accept it, domain-expert
  has both rules (`ask`) already, as spec §5 gives it "propose to `knowledge/`": each proposal
  still waits for you. Say if it should wait for the ADR too.

- **ADR 22: what the bots Forge ships may do** (M6; accept, or say what to change). The form that
  suggested them went with card #134; a bot the lead proposes may still do as much as one of them.
  Yours to check, above all: **developer edits
  files and commits on its own branch without asking** (it asks before pushing and before
  every command); lead makes cards without asking but asks before editing files;
  designer and qa ask before editing files and committing; reviewer, domain-expert and
  architect ask before editing files and never commit; ops and retro-bot only read. No
  starter bot has a command rule, so each asks before any command until you add one.

- **ADR 15: lead's cards in Ready** (M5, `draft/m5`; accept, or say what to change).
  §9.3 lets lead make cards directly in Ready from your request, but names no rule
  for it. Built as the ADR proposes: a `ready_card` rule of its own and a `create_ready_card`
  tool, refused by forged unless a message you typed started the run, nothing came between
  and it read nothing untrusted. Once you accept, the default team's lead gets
  `ready_card = "ask"` (no bot has it now, forge-dev's included), and the spec's §4.2 example
  and §8.1 table name it. Also say: an untainted bot's words in the run (a message, a note, a
  clean card) don't taint it, so with `always` or a kept OK they could steer it into a card
  in Ready unseen. *Recommended*: `ready_card` always asks and its OK is never kept.

- **M5's workflows: five things the spec doesn't say** (`draft/m5`; each pauses its workflow
  run and asks until it's answered):
  - *The glossary's avoid list* (§9.3 step 7, `glossary_lint`): the spec names it, but neither
    it nor `GLOSSARY.md` has one. Built as recommended (ADR 18, proposed): an `Avoid` column in
    `GLOSSARY.md`'s tables, read from the factory's folder, never the run's branch. Say if that
    should be the version you trusted instead (`knowledge/` isn't a guarded file today, so a
    change to it asks nothing), and which words forge-dev's glossary avoids. Also say if it
    should read every added line, as now (avoiding `task` fails `tokio::task::spawn`), or only
    prose: Markdown files and comments (*recommended*: every line until a team finds that too
    strict; telling a comment apart per language is guesswork).
  - *`regression_proof`'s new test* (§16.3, Appendix B): Appendix B gives the check no
    commands, and nothing says which test is "the new test". Built as ADR 20 (proposed) says,
    and listed above with it.
  - *Gates* (§9.3 step 3, M5's checklist line): the spec gives no step syntax for "you or
    reviewer approve it". Built as recommended (ADR 17, proposed): a system step
    `action = "approve"` that waits for your OK in Waiting. Say if reviewer may approve one too
    (*recommended*: not a bot's word for a person's OK; a reviewer step before your gate
    instead), and if a gate should apply only "if the card needs design" (a label, say).
  - *Which workflow a card in Ready starts* (§9.3 step 2, §10.1): "the workflow for its assigned
    bot". Built as recommended, and easy to change: the one named on the card (Appendix A's
    `cards.workflow_id`, the board's `/workflow`), else the factory's one workflow with
    `input = "card"`, else one run of its bot, as before M5. Say if "for its assigned bot" meant
    something else, such as a workflow named in the bot's `bot.toml`.
  - *Pushing a workflow's branch* (ADR 14's second half): `open_pr`, `merge` and `revert` need
    your GitHub token for forged's `git push` and GitHub's API. Until you say, they pause.
  - *A workflow run in the TUI*: `space` pauses a card's workflow run and lets one you paused
    go on; one a step paused (it asks you) is resumed only by `forge workflow resume N`
    (`!` in the TUI), and there's no screen listing workflow runs (§10.4 names three Runs tabs,
    none for them). *Recommended*: a fourth Runs tab, `workflows`, with each run's steps and
    attempts and `r` to resume one that asks you, as `/resume` does a run.

- **Two Forge homes on one Mac both count as its routine host** (§9.1; say which): the
  host is named by the Mac's `LocalHostName`, so a development daemon (`FORGE_HOME`) and yours,
  or the separate homes of the dogfooding trial, both fire a factory's routines if the same
  factory is linked in both; so do two Macs given the same name. *Recommended*: name the host
  as the Mac and the home (`studio/onur`) in `forge.toml`, so a second home is never it unless
  named; or keep it and say so where the host is set.

- **A planted rebase runs its `exec` lines when you continue it** (spec §8.6; say which): a bot may
  write `.git/rebase-merge/` (git's own rebase writes it, and bots rebase), so it can leave a
  rebase "in progress" whose todo has `exec <command>`; your `git rebase --continue` runs it,
  outside the sandbox. *Recommended*: forged's scan also takes out a rebase or sequencer state
  with an `exec` line that the run's own git didn't start; or refuse `exec` in todo files by name
  and let bots rebase without `--exec`.

- **Fewer asks for plain reads and for repeated commands** (dogfooding; say which):
  - *Plain reads* (`ls`, `pwd`, `readlink`) ask each time. On `feat/bot-search-edit`,
    `run_command`'s description points bots to the file tools, which do what `ls`, `cat` and
    `grep` did; `pwd` and `readlink` have none. An `always` rule for `ls …` or `readlink …`
    would reach any folder on this Mac, not only the workspace as `list_files` does, and
    interactive runs aren't sandboxed (§8.6). *Recommended*: no such rule; if `readlink` keeps
    coming up, `list_files` could show where a link leads.
  - *A pattern of commands* (`env FORGE_HOME=/tmp/… target/debug/forge …`) asks anew each
    time: §8.2 says an `env` line is asked about each time and "no rule can be kept for it".
    Allowing it would change §8.2. *Recommended*: keep §8.2.

- **A kept secret that is a program's name** (spec §16.2; say which): a program's name is
  always shown, cleared "of nothing", so a bot can see its line. A kept secret written as the
  whole program (`./deploy.sh x` with `./deploy.sh` kept) or inside it (`./hunter2secret.sh`
  with `hunter2secret` kept) is shown and the line runs; a kept value that starts at the program
  and goes on (`./deploy.sh --prod`) is hidden and the line refused. *Recommended*: refuse a line
  whose program's name holds a kept secret, as one that crosses, and change §16.2 to say so.
  Found values (a project's `.env`, which a bot may write) stay as they are: a bot could make
  any program's name one.

- **The browser** (spec §11, ADR 7; accept or say otherwise):
  - *A `forge browser` line is that command alone*: with `&&`, `;` or `||` too it's refused,
    not only in a pipe or with a redirect; any other way of running Forge's programs (`forge
    say`, `forged`, a path to `forge`, `FORGE`) is refused too, so a bot reaches neither.
  - *The run's first `forge browser` command starts its browser*, empty; `snapshot`, `click`,
    `fill`, `press`, `screenshot` and `eval` say there's no page until a `goto`. After a
    restart the page is gone and the bot is told so.
  - *Its profile is in `browsers/<run>`* under the Forge home, not the run's folder (that's
    Claude Code's session folder). The browser stays open while its run waits for you and
    closes when the run ends, so a run interrupted and never resumed keeps its Chrome until
    forged stops.
  - *What taints*: any connection the page, its frames, popups or workers open outside this
    Mac, so a page on `localhost` that loads a font or script from a CDN taints its run. A tainted
    run's browser reaches only this Mac, apart from a page you allow it to open while that
    page loads; that page's own fonts and scripts from other hosts are refused. Once it has
    loaded, what's asked of its host (Chrome asks for its icon) is refused too, without the
    note a refusal otherwise adds to the result.
  - *Chrome's own requests* (Google's update, sign-in, time and search services) can't all be
    turned off with flags, so they go to a proxy of their own that refuses every one: a run's
    browser never reaches them, clean or tainted, and they don't taint it. The page has a
    browser context of its own, with its own proxy. Two Chrome features that connect from
    every context, the page's too, are turned off (the search engine's preconnect and AI
    mode's check); a later Chrome that adds another would taint every run that opens a page,
    and a test says so.
  - *Pixels can't be redacted*: a screenshot of a page showing a secret reaches the model as
    it is; text Forge returns is redacted as always.
  - *Real Claude Code reading a screenshot* is checked only by an opt-in test that spends
    your subscription: `FORGE_LIVE_CLAUDE=1 cargo test -p forged --test scenarios -- --ignored
    live_claude_code_sees_the_screenshot_it_reads`. Run it once (it uses haiku).
  - *Tests need Chrome*: the gate's browser tests start the installed Google Chrome.

- **MCP connections** (spec §11, ADR 9; accept or say otherwise): what `/connect` gives a
  server is kept for that server alone, not as a named secret, and bound to its address or
  command line, so changing a server's version in its command needs `/connect` again. A
  local server's keys are its entry's `secrets` (variable names; you type the values). A
  sign-in that the server refuses to refresh says to `/connect` again; it doesn't raise an
  ask yet. The spec's `mcp_servers` columns `status`, `last_error` and `oauth_secret_ref`
  aren't kept: a server's state is the running instance's, and its connection is found by
  the factory and server (`<factory>/mcp/<server>`), so nothing points at it.

- **MCP tools in a run** (spec §11; accept or say otherwise): a run is offered the tools you
  OK'd when its session starts (Claude Code lists tools once), so one you OK while a session
  goes on is offered from its next. "Needs your OK before use" is read as: Forge doesn't start
  a server for bots before you OK it. A run that starts while a server is one you haven't
  OK'd as its entry is now asks about it by its command line or address alone; once you OK
  it, Forge lists its tools and asks about them (two asks for a new server). `forge mcp
  tools` and `forge mcp test` start it when you run them, OK'd or not, and ask about it and
  its tools at once. A tool the server no longer lists stays offered until a call of it is
  refused for that.

- **Mentions in your `!` output** (spec §6.2, §16.1): the spec says a mention found in
  untrusted content goes to Waiting. The only untrusted text Forge takes in itself today is
  what your `!` commands print (logs, `git log`, test output), which is often full of
  `@names` you didn't mean as requests. Built: they start nothing and aren't listed. Say if
  you want them listed as run starts marked external (one per message and bot), or left
  until mail and error sources arrive (M4, M7), where the spec's examples come from.

- **Tainted runs** (spec §16.1; accept or say otherwise):
  - *What's external today* is the shell output you share, what an MCP server returns (a
    failure too) and pages from outside this Mac (M3); mail and production errors arrive with
    M4 and M7 and are labelled there. A bot's own command
    output and the files it reads aren't: they come from your project as the bot works on it,
    and labelling them would taint nearly every run (none could keep an `always` answer). Say
    if you want a bot's command output counted as a log (§16.1 lists logs).
  - *Your `!` output that you share* is external too (what a program printed is a log, whoever
    ran it): a run is tainted while the output is in the 30 messages it reads, so none of its
    asks can be answered with a rule. The other way is to count your own shell output as
    `you`. Say which.
  - *What a tainted run wrote taints its readers* (a message, a card), as a `!` memory does,
    so a bot can't pass on what it read by retelling it. Not covered: a file a tainted run
    wrote and a clean run reads (`file_changes` keeps the run, so it could be), and a tainted
    run's card comment, unless it mentions a bot (then the bot reads it in its chat, as the
    run's message, and is tainted by it). Say if files should count.
  - *A tainted run's `@bot` and `@you`* still wait for you as requests: §16.1's "can't start
    other bots" is read as "not without you", as for any bot's mention. The other way is to
    refuse them, as a tainted run's `ask_bot` is.
  - *"Can't send anything outside without asking"* covers `git push`, the only sender Forge
    can tell today; other programs that reach the network (`curl`, `gh`) go by their rules.
    A tainted run's every call of an MCP server's tool asks, whatever its rule: a server's
    tool may send anything, and what it says of itself (`readOnlyHint`) is only its claim.
  - *"Can't widen any permission"*: its asks are answered once or denied, for the run too
    (a run grant widens it); rules kept before the taint still apply.

- **Notes and questions** (spec §5.5, §16.1; accept or say otherwise):
  - *The tools are `leave_note` and `ask_bot`*, as Forge's other tools are named, where the
    spec says `bot.note` and `bot.ask`; every bot has both, as with memory.
  - *"Applied"* is when the run a note was delivered to completes; if that run ends any other
    way the note is sent again. Nothing sets `expired` yet: say if old notes should expire.
    At most 20 notes wait for one bot, and a run is given at most 10.
  - *A `!` note taints the run given it*, as a `!` memory does.
  - *An answer-only run can't run commands*, even ones that only read, nor save memories,
    leave notes or propose skill changes: "it can read, it cannot change anything".
  - *A run that has read untrusted content asks no bot a question.* §16.1 says such a run
    "can't start other bots except as a workflow step"; §20 rule 5 lets an answer-only
    question start a run from bot-written text. The other way is to let tainted runs ask.
  - *The Waiting kind `question`* (§3, §17): the glossary says a bot's question to another
    "needs no approval", so none waits for you and the kind has no source. If it means a
    bot's question to you, that's a new tool (say if you want one); a bot that @mentions you
    already waits there.
  - *The exchange as a thread* (§5.5): the question and the first line of its answer show as
    the asking bot's tool line under its message; the whole answer is in the answering run
    (Runs screen), which says nothing in the channel. Say if you want the answer in chat.

- **Memories** (spec §5.2, §5.3, §16.1; accept or say otherwise):
  - *A run given a `!` memory is tainted.* Answered by ADR 67: it's told the number alone, and
    is tainted once it reads the memory (card #280).
  - *Every bot has memory.* §5.2 gives a run its memories "only if the bot's config lists
    it", but `bot.toml` has no key for it; say if you want one (e.g. `[context] memory =
    false`).
  - *"What that run had read"* (§5.3) is kept as the run that saved it and its `!`, which
    Appendix A's columns allow; the run's steps say the rest. A list of what it read would
    need a column.
  - *The tool is `save_memory`*, as Forge's other tools are named, where §5.3 says
    `memory.save`.
  - *The Memory tab* is the only tab of a bot's page so far (§17.2): `tab` in the bot's chat,
    or `/memory`, opens it, and `tab` or `esc` goes back. The rest of the page comes with
    its items.

- **Mentions in card comments** (replaced by ADR 46, step 2: a comment is a message on the card
  and is answered there; what follows is how it was): the spec
  doesn't say where a comment's `@bot` runs. Built: in that bot's chat, as a message
  `On card #N: <comment>` (yours, or the commenting bot's, so trust and taint carry), the way a
  card started from the board talks in its bot's chat; the card's title isn't copied in, since
  it may be a bot's words, and comes with the card instead. `@all` in a comment asks nobody
  (a card has no channel) and the TUI says so. A run you approve from a bot's comment doesn't
  get the card, as for any `#N` a bot writes (§6.2). New in §14.2: `card.comment_preview`,
  and `card.comment` answers with the runs it started (protocol 11, unreleased, so no bump);
  §6.2 has a sentence for it. A bot's comment is passed on to the bot it asks at once, as its
  messages are, so it stays in that bot's chat even if you reject the request; it reads as
  that bot's message there, and taints a reader only if its run was tainted. The other way
  is to hide it from bots until you approve. A bot that may comment without asking can so
  write into any bot's chat by mentioning it.

- **Files** (spec §10.2, §14.2, Appendix A; accept or say otherwise):
  - *Settled by ADR 55 and card #170:* what runs make are a project's own files, and the groups for what was
    made and brought in are gone with their kinds. So is §10.2's link to the code, which the Git screen
    (§10.3) will hold.
  - *The glossary is shown as text*: the spec doesn't fix `GLOSSARY.md`'s format, so the
    mockup's term list, and adding and editing terms (`a`, `e`), wait for the domain-expert's
    glossary proposals (M6).
  - *What's knowledge*: `knowledge/GLOSSARY.md`, `knowledge/adr/*.md` and the files directly in
    `knowledge/briefs/`; a link is left out. A file's pin goes when it's renamed (a new file).
  - *Who made it*: who made a factory file reads its last commit's `Forge-Run` trailer as a run number
    (`Forge-Run: 12` or `#12`); the spec names the trailer but not its value, and nothing writes
    it yet (bots' commits, M4/M5). `artifact.*` made the protocol 11, in `forge-proto`, which
    §22.2 keeps for your review: a bot's session can't call them (`scenarios/sessions.rs`).

- **Proposals are approvals** (spec Appendix A `proposal` RPC and `proposals` table; accept or
  say otherwise): a proposal is listed and answered with `approval.list/get/resolve` (`once`
  accepts, `deny` rejects), and `proposal.get`/`proposal.edit` fetch and replace a skill
  change's text, instead of `proposal list, get, accept, reject, edit`. The `proposals` table
  keeps the proposed text and the SHA-256 of the file it was made to (accepting is refused if
  the file changed since) where Appendix A has `diff_ref`; the diff is worked out from the
  file as it is when shown. Its `status` is its approval's. Say if you want the separate
  `proposal.*` methods too.

- **Waiting opens from the chat** (spec §17.2, worded; accept or reword): `↑` above the
  sidebar's first channel, as the mockup's sidebar row suggests; there's no key for it from
  other screens (`^j`/`^k` and `/` still work there).

- **Cards named in chat** (spec §6.2, §10.1; your call on 2026-12-16): `#62` in a message names
  card 62. Every bot you ask reads the card; when one is the card's bot, its run is the card's
  run, in the card's project, and the card moves to In progress (from Backlog, Ready or Review).
  Refused (the bot still answers, and a notice says why): a done card, a card whose run still
  goes, a card waiting for another, a project not linked here. A `#62` a bot writes or a command
  prints starts nothing. Each card lists the messages that name it. A channel's name already
  can't be digits only. `PlannedRun` gained `card` (added with a default, so no protocol bump).
  Accept, or say otherwise: should naming a card also work for a card with no bot, or assign the
  bot you ask?

- **The TUI's keys changed** (spec §17.3, §17.4, §17.1, §6.5 reworded; accept or reword):
  `esc` leaves the composer to navigate (arrows; Enter or typing goes back), a screen's own
  list is one `↓` in and `esc` or `↑` from its top out. Gone: the `g` chords, `q` (now `^q`),
  `s` and `r` on a message or run in chat (now `/share`, `/resume`). `bot.toml`'s `avatar`
  is gone, as you asked: each bot gets a generated spark, an old `avatar` key is read and
  ignored, and `BotInfo` lost the field (protocol 7, which older clients refuse); a card on
  the board shows its bot's state only while the bot works on that card (spec §5.1, §17.4;
  f2b8b7b and the commit after it).

- **TUI polish, mouse and completion** (spec §6.2, §6.4, §6.5, §17.1–§17.4 reworded; accept
  or reword). Decide:
  - *Mouse capture is on by default.* It's what lets you click, scroll with the wheel and
    drag the sidebar's edge. Dragging over text copies it, as the terminal would; `/mouse`
    gives the mouse back, and is remembered on this Mac. With it off most terminals turn the
    wheel into `↑`/`↓`, which bring back your old messages in the chat. Say if you'd rather
    have it off by default.
  - *`!` completion reads your shell's history file* (`$HISTFILE`, else `~/.zsh_history` or
    `~/.bash_history`; the last 512 KiB, once, kept in memory). It can hold secrets: lines
    show only in the list above the composer when what you typed starts one, never go to
    forged or a bot, and `FORGE_SHELL_HISTORY=` (empty) turns it off. zsh's own programmable
    completions aren't used: they'd need your rc files sourced.
  - *The sidebar shows no `idle`* and a status's glyph is the avatar's shape (`✢◆ developer`
    over `asking you`, not `◆ asking you`): spec §17.2 listed the glyphs with the words.
  - *`^c stop run` is in the footer only while a run here can be stopped*, and the Runs
    screen's detail no longer repeats it.
  - *Cards in chat (`#62`).* `#` completes channels and cards, a `#62` the board has is a link
    (by forge-core's `card_spans`, the rule forged reads cards by), and a click opens it. The
    chat has no message cursor, so "Enter on a message" is built as: `⏎` on a draft that is only
    a card's number opens the card instead of sending it. Say if you'd rather have a cursor over
    messages. The TUI now loads the board on connecting (it used to wait for your first visit)
    to know the cards.
  - *`@all` is offered by `@` completion* in channels.

- **The concept, distilled** ([docs/design/concept.md](design/concept.md)): two designers' merged
  answer to "how do channels, cards, workflow runs and the bots fit together, and how do bots
  talk to each other". Five nouns (card, channel, bot, run, Waiting), workflows as a card's
  route, three ways bots talk (question, send-back, Waiting), and five ranked spec changes.
  Decide: the direction as a whole; send-back only to the stops a workflow file declares; cut
  `bot.note` for card comments; no bot passes a gate.

- **`@you` and your handle** (you said build it; ff4483a and the commit after it; it changes the
  protocol and what a bot's session may call, so review it before any merge): spec §6.2's new
  paragraph; protocol 6 (`mention` asks, `me.get`, `me.set`, `MeInfo`, `MeSetParams`,
  `MentionAsk`), so an older client can't connect. There's no desktop notification yet (none of
  Waiting has one; §8.4's is unbuilt), and the TUI doesn't ask for your handle at first launch
  (§13.1 doesn't have it ask; say if it should); `forge me <handle>` sets it.

- **`dogfood/card-1-stream-order`** (8342516, the developer bot's first fix): a subscriber gets
  a reply's pieces before its stored message. It changes `crates/forged/src/server.rs`, on the
  spec §22.2 list, so it waits for you. Reply numbers (e4c2155–5e38c11) made it unnecessary:
  clients now tell a reply's pieces from its message by number, in any order. Suggestion: drop
  the branch.

- **Spec and protocol changes since you last looked**; accept or reword: when a card starts and
  what its run is until workflows (§10.1, 0a8825a); reply numbers on streamed pieces and stored
  replies (§14.2, Appendix A `messages.reply`, the glossary's "Reply number", forge-proto
  `RunDelta.reply` and `MessageInfo.reply`; e4c2155, 5e38c11), and that a client ignores a
  stopped run's pieces until it runs again (§14.2, 8ceb6ba); the broken-ref refusal's wording
  (§8.6, 05c766e); what a card search matches and what `board.list` returns (§10.1, forge-proto
  `CardSearchParams`, `BoardSummary`, `ColumnCounts`; c92e0db); bots' board actions: the
  `[permissions.board]` keys, what a bot's card and comment may be, and what their asks show
  (§4.2, §8.1, §8.4, §10.1; forge-proto `AskTarget::Card` and `AskTarget::Comment`, protocol
  version 5; cc1890d..1232933). That last change is in code §22.2 keeps for your review
  (`forge-core/src/permissions`, `forge-proto`); it landed after I read it and its refusal
  tests failed with the code they guard removed.

- **Where the board differs from the spec** (§10.1, §14.2, Appendix A); say if you want any
  changed: there are no `boards` or `columns` tables (a board is the factory's own or a
  project's, and the columns are the five fixed ones, so neither needs a row); the methods are
  `board.show` and `card.edit` (which also assigns) where the table says `card.update` and
  `card.assign`. `board.list` lists the factory's own board even once a project is linked,
  but `board.show` with no project then opens the default project's, so the factory's own
  board can't be opened (its cards are found by `card.search` and opened by `card.show`); a
  project not linked here is listed with its counts and refused by `board.show` ("link it
  with `forge project link`"). Say if the factory's own board should open by name, or not be
  listed once a project is linked.

- **Bots search and edit files** (ADR 12, accepted with
  `candidate/0.1`: it changes what bots may do). `search_files` is a
  `grep -rn` under the `read` permission: each file is opened as `read_file` opens it, the
  pattern sees the text with secrets removed, and what a `.gitignore` names without wildcards
  is skipped. `edit_file` replaces exact text under `write`, asks as a write does, and refuses
  an edit that touches a line holding a secret. It adds the `regex` crate to `forged`.
  forge-dev's bots have worked with both in the real Claude Code since 2026-12-19. A search that asks shows the folder it reads
  ("developer asks to read `src`"), not its pattern: your OK covers reading that folder, more
  than the lines the bot gets. Say if you want the pattern shown too (a field added to the ask).
  It also changes `write_file`: an OK'd write whose file went while the ask waited isn't made
  again in its place; the bot asks again.

- **Do budgets count cached input? No**, as you decided on 2026-12-22 (0f3c043). Claude Code
  reports input, cache writes and cache reads; a run's `tokens_in` added all three, so budgets
  and `daily_tokens` counted re-read context, which is most of a long run (card #1: 1.59M in,
  18k out). The spec's data model keeps `tokens_cached` apart from `tokens_in` but doesn't say
  which a budget counts. Now cache reads are only in `tokens_cached`, and input, cache writes
  and output count against budgets. In forge-dev's own Forge 63 of 126 runs went past 400,000
  tokens as they were counted before, and 6 would without cache reads. Left: a word on it in the
  spec, which is yours. Showing cached tokens beside the others isn't built.

- **Should the starter bots read the project without asking?** `forge factory init` writes bots
  with no `[permissions]`, so every new run asks before its first read (the newcomer trials:
  each run asked to read `.`, and a newcomer answers `once`). Giving the starter bots `files =
  { read = "always" }` would stop it; reads stay inside the linked project (never the factory
  or Forge's data), but whatever a bot reads, `.env` included, goes to the model. Suggestion:
  yes for reads, with the ask's notice saying that `mac` stops it asking again. It changes
  what bots may do by default, so it waits for you.

- **What a bot's command may set, and what holds it back** (spec §8.2, §8.4; M3's last
  re-reads; accept or say otherwise): `NAME=value command` is refused, since no shell reads it
  and Forge would take the word for a program in a folder `NAME=…`. A bot writes `env NAME=value
  command`, which Forge reads itself: the command is decided as if `env` weren't there, is asked
  about each time, and is never kept as a rule. `env` can't set `PATH`, `CI`, a `GIT_` variable
  or a secret the command is given, nor set any for git or `forge`; its options, a path to it
  and a second `env` are refused. A command whose program's name would tell a part of a secret
  that starts before it isn't run. A `never` holds back the program a command runs, or the one
  `env` starts; another program that starts one (`nice rm …`, `xargs rm`, `sh -c 'rm …'`) is
  asked about, and the ask shows it, but no rule reads what it starts.

- **MCP up to 2025-11-25** (spec §11, ADR 9; accept or say otherwise): Forge asks a server
  for 2025-11-25 and refuses one that answers with 2026-07-28, because at that version the SDK
  (rmcp 3.15) keeps every tool a server ever listed for as long as it's connected. A server
  that speaks only 2026-07-28 can't be connected until the SDK changes.

- **GitHub, as forged reaches it** (spec §9.1, ADR 10; accept or say otherwise): one token a
  factory, kept on this Mac and bound to GitHub's address; a look about once a minute; squash
  merges pinned to the checked commit. A pull request's commits are fetched from GitHub with
  the token (your answer, 2026-12-18): on git's file 3 alone, through forged's own credential
  helper, for GitHub's address only, and not for a project whose own git config could send it
  elsewhere.

- **Open decisions** (spec §21): auto-merge limits, sandbox for automated commands, who merges
  and reverts. Defaults are built behind settings until you decide.

- **An ask card takes every key** while the composer is empty (spec §17.3, mockup `QaChat`):
  a letter you meant for a message can answer it (`y` allows it for the run, `n` denies).
  A key pressed as the card appears (within 0.4 s of it being drawn) is typed, not taken.
  Keep the spec, or make the card take keys only after you move to it, or ask for a
  deliberate first key? Letters typed mid-draft are safe either way.

- **Where M1 is stricter than the spec**, to keep its promises; say if you want any back:
  - `git clean -x`/`-X`/`-e` is refused (spec §8.6 says `clean` is snapshotted, but a snapshot
    can't hold ignored files like `.env`).
  - Git paths outside the project and git's own file options (`--output`, `format-patch -o`,
    `--no-index`, `commit -F /x`) are refused even when they stay inside; so are
    `init`/`clone --template`, `apply --unsafe-paths`, `hash-object --stdin-paths`,
    `gc --expire-to`, `maintenance register|start`, `help --web`, a push to the repository
    itself and refspec patterns that cover `refs/forge/`. A file git opens itself is refused
    if a symlink leads it outside the project.
  - A git option Forge doesn't know, or an abbreviation that could mean two, is asked about
    even when the bot's git rule says `always`; only a command rule allows it, and the card
    offers it once. Everyday git is known (a test lists 179 commands).
  - Git runs with forced settings a repository can't change: no fsmonitor, hooks, drivers,
    `core.sshCommand`, signing programs or bare repositories found by walking up.
  - Git runs by its name only (`./git` is refused), and a repository named by its path is
    refused (`protocol.file.allow=never`), so a remote that is a folder on your Mac, or a
    `file://` submodule, doesn't work for bots: a bot could plant a repository whose config
    and hooks git would run without Forge's settings.
  - Your git config can't make a bot's command lose work: reflog entries never expire and
    every branch keeps a reflog for bots' git commands; a fetch by a refspec in your config is
    checked like one on the command line, and pruning by one that writes local refs, or a
    fetch into `refs/forge/`, is refused.
  - A ref name that isn't ASCII is refused wherever a ref is written or deleted (a branch
    `café` too); a fetch into a named local ref, forced or not, and setting a symbolic ref
    take a snapshot; `/git restore` puts every local ref the snapshot kept back where it was,
    tags included, after saving where they are now.
  - What a snapshot can't bring back is refused rather than snapshotted: `clean -ff`,
    `worktree remove --force`, `fetch`/`pull --prune` or `--prune-tags` that delete local
    branches or tags (`tag <x>` included), a fetch, pull or `submodule update` that makes the
    repository shallow (`--depth`, `--deepen`, `--shallow-*`), `reflog expire|delete|drop`.
    Pruning set in your git config (`fetch.prune`, `remote.<name>.prune`) is switched off for
    bots.
  - A program whose name isn't ASCII is refused (`ßh`, `ﬁnd`): a Mac's disk takes some other
    letters for ASCII ones, so `/usr/bin/ßh` is `ssh`.
  - A file git opens itself (`commit -F msg`, `notes add -F`, `blame -S`) is checked from the
    folder the command runs in and from the repository's top, since some git commands read it
    from the top. In a project that is a folder inside a larger repository, such files are
    refused (from the top they're outside the project). Linking the repository's own folder
    avoids it.
  - A git command that opens files itself (`apply x.diff`, `commit -F msg`) can't be part of
    a pipeline (`a | git apply`): its files are checked just before it runs, and a pipeline's
    commands start together.
  - A redirect (`> file`) is decided by the bot's file rules and the stale-write check, like
    `write_file`. A relative file starts from the folder the command runs in, as in a shell; so
    does the path of a `forge browser screenshot`.
  - When a linked project can reach the factory's repository (the same repository, a worktree
    of it, or one folder inside the other, as `forge/` in this repo), the last commit
    isn't trusted by itself: every change to a guarded factory file is asked about, your
    teammates' pulled commits too.
  - An edited command can be allowed once or denied, not kept as a rule (spec §8.4 says you can
    edit the command first, but the rules kept would be ones you weren't shown; keeping them
    needs a preview of the edited command's rules).

- **Can a command you allow answer Forge's asks?** (fourth M1 review) Commands run as you
  without a sandbox (spec §16.9), so one you let a bot run (`make`, `cargo test`) can connect
  to forged's socket and answer another run's ask as you, or edit Forge's files. A sandbox
  profile for interactive commands that only denies connecting to that socket and writing
  Forge's data folder would close it and allow everything else. Decide whether interactive
  commands get it (spec §21's second decision covers automated ones); until then it's an
  accepted risk.

- **Anthropic's terms, before Forge goes to anyone else** (GA): Forge launches the official
  Claude Code on your Mac with your own login, which is how you use your subscription. Offering
  that to other people inside a product of their own needs Anthropic's terms checked first
  (ADR 0006).

- **Watch launchd once on the Mac:** `kill -9` forged and see it come back by itself.

- **Secrets on the installed Forge** (M3): development and test daemons keep secrets in files
  under their home, so the Keychain store has only been tested by hand. Once, on the installed
  Forge, run `forge secret set` for a granted name, look for it in Keychain Access (service
  `forge`, account `<factory>/<NAME>`), then run `forge secret delete`.

- **Where secrets are stricter than the spec** (§16.2; accept or say otherwise):
  - *Only the command granted a secret gets it*, not the rest of its line: in `npm test &&
    env`, `env` gets nothing, and neither does the next command of a pipe.
  - *A missing secret stops the line before you're asked*, so you're never asked about a
    command that couldn't run.
  - *A tainted run's ask for a command given a secret is answered once*, like all its asks.
  - *A secret can't be named `CI` or start with `GIT_`* (Forge sets those for commands), nor
    be listed in `env` too: a value comes from Forge, never from your shell.
  - *Only a name some bot is granted can be set*, so what's set is always listed.
  - *A secret's value is at least 8 characters*: Forge finds a secret in what bots and you see
    by its text, and a shorter one can't be told from other text (`1234` would be redacted
    from every number it's in, and missed when it's split). `forge secret set` refuses a
    shorter one, and so does the Secrets page. A value of many lines is redacted line by
    line; a line under 8 characters isn't redacted on its own.

- **Commands outlive a killed forged** (spec §14.1, follow-ups): it says forged reaps stale
  process groups at startup, matching pid and start time; that isn't built, and a SIGKILL leaves
  a bot's cut command or a check's going while the next forged goes on. Nothing records a
  group's pid or start time today, so the fix is a store migration (where groups are kept) as
  well as the command runner and `platform/process.rs`, which you review; the same could wait
  for a killed forged's `claude` before resuming its session (follow-ups): say if I should build
  it on `draft/m6` with a test for each group it must leave alone (a reused pid, another start
  time, not Forge's), or if you'll take it.

- **At 80×24 the footer drops `esc` and other keys** (spec §17.1, §20 criterion 17; say how):
  card #29's test found that a footer too narrow keeps the first hints and drops the rest, and
  `esc` is usually last, on most lists, forms and asks. Put `esc` right after how to move
  everywhere, use shorter labels when narrow, or accept it and reword §17.1. A card for it is
  in forge-dev's Backlog.

- **What a screen cut at 24 rows should say** (spec §20 criterion 17; fix or accept each): card
  #47's test compares each screen at 80×24 with the same one drawn tall. Four things scroll out
  with nothing said, though nothing is lost. The chat's older rows: `pgup` and the wheel bring
  them back, and the footer names neither (*recommended*: a muted `↑ n earlier · pgup` row at
  the top). The settings above a secret while you type its value or confirm its delete
  (*recommended*: accept, `esc` brings them back). The empty chat's hint under first launch's
  form (accept). Waiting's heading under 30 rows, which says they're oldest first (accept; the
  count is in the header). What can't be reached at all is a defect, not a choice, and none
  is left that the 80×24 test finds: a bot below the sidebar's foot, the Settings text between
  lines you can select and Files' empty groups can be reached since cards #49, #50 and #59. The
  spec could add to criterion 17: "what doesn't fit says so, or a key the footer shows reaches it".

- **What Forge is and how it looks, in two drafts** (read them, change what's wrong): you asked for
  a `designer` bot that works with impeccable as FormStep does, and that skill starts from a
  `PRODUCT.md` and a `DESIGN.md` at the repository's root. Both are written from the spec (§1, §2,
  §17), ADR 27, `theme.rs` and the mockups, with nothing from ADRs 28–32. The bot designs and
  checks and never edits a file, as you said; a bot's `files` rule is for the whole project, so
  developer also writes designer's changes to these two. Impeccable is in whole and unchanged; its
  launcher downloads a program and runs it, and no bot has a rule for that, so Forge asks you
  first. Designer has since changed both files with the chat's polish (card #51).

- **Every project's board on the Board screen** (§17.2; say yes or reword): the screen showed only the
  default project's board, and another one took a change in Settings. `p` now shows the next linked
  project's board and `P` the one before; the title row names them all with their cards. A pick
  stays until you step on or make another project the default, and a card you add goes on the board
  that's shown. Proposed for §17.2's board item, at its end: "The title row names the linked
  projects' boards; `p` and `P` show the next and the one before. It opens on the default
  project's."
- **The Forge extension** (§11, §14.2; say yes or reword): the Chrome extension you asked for on
  2026-12-23, by which bots read sites that need a sign-in, Reddit included (ADR 37). You keep its
  list of sites in Chrome, and it only reads. §11 now says bots use "never your Chrome profile,
  cookies or sign-ins". Proposed instead, at the end of that paragraph: "Some sites need a sign-in
  or an everyday browser. `forge browser read <url> …` has up to ten pages read at once by the Forge
  extension, Forge's own Chrome extension, in a Chrome profile you set up for bots. It opens a page,
  reads its words and closes it: it can't click, type or send. You list the sites it may read, in
  Chrome, which refuses it every other. Such a page is external content like any other, so a run
  reads once and asks before it reads again. A run's own browser never has your profile, cookies or
  sign-ins." And for §14.2's table: "reader | next, read, status".
- **Unlinking a project** (§14.2, §14.4; say yes or reword): `forge project unlink <project>`, asked for
  by you on 2026-12-23, makes this Mac forget where a project is. Its folder, cards and runs stay.
  Refused, each saying why: a project that isn't linked, one whose run or workflow run hasn't ended,
  the default while others are linked, and a bot's session. A folder bots worked in is remembered in
  `local.toml` (`once_linked`): a bot's commit to the factory doesn't become trusted by unlinking, and
  the folder's `.env` values stay hidden. Nothing takes a folder out of it again.
  A forged from before can't read a `local.toml` that has such a folder, so after `install.sh --back`
  it doesn't start until the line is taken out (`docs/guide/installing.md`, "Go back"); a folder that
  another project still uses isn't written there. Proposed for §14.2's table: "project | list, link, default, unlink,
  env.refresh".
- **The `│` before a bot's words** (§17.2; say yes or reword): the chat draws a bot's bold, code and
  lists now, so a bot could write a line that looks like your name or an approval. Every row of a
  bot's message therefore starts with a muted `│`, with color and without. Designer asks whether the
  spec should say so, at the end of §17.2's chat item: "Every row of a bot's message starts with a
  muted `│` in the marks' columns, with color and without, and nothing of Forge's or yours has one
  there, so a bot's words never pass for either. In a bot's message Markdown is drawn, a link always
  with its address; what isn't drawn stays as written, and an ask is never read for markup."
  (Without color an ask's box has a `│` there too: it holds the command, the folder and the reason.)
  *Recommended:* yes; card #54 has drawn the rest of Markdown, so the sentence is true now.

- **What the spec says of `/new-card`, `/move` and `/assign`** (§6.4; overtaken on
  `feat/bots-change-you-ask`, where the three commands are gone, ADR 38; say yes or reword): the
  developer on card #27 wrote it into the spec, which bots don't edit, so its commit came onto
  `draft/m6` without it (066d69b). Its sentence, after "the bots in or out of the channel
  (`/add-bot`, `/remove-bot`, `/new-channel`),": "the board's cards, the columns and who a card
  can be for (`/move`, `/assign`, `/workflow`), `restore` and `clear`. `/new-card`, `/move` and
  `/assign` do what the Board screen's keys do, through the same requests, and say forged's
  answer in the chat."

- **A value a bot writes to a `.env` can probe another `.env` value** (secrets, spec §16.2;
  say how far to go): Forge hides a project's `.env` values in what bots see, and a bot may
  write a `.env`. A value it adds made of what stands before another `.env` value and a guess
  at that value's first letter is hidden, with what stood before it, only when the guess is
  right, so it can learn the other value a letter at a time. Forge can't tell a value a bot
  wrote from one you did. The values Forge keeps (secrets) are safe from this since
  5be082f and 05eed4e (`forge-core/src/redact.rs`, on `draft/m6`): secrets code, so read them
  before any merge. 05eed4e also changes three asserts in `forged/src/log.rs` and
  `forged/src/mcp/tests.rs`: a kept bearer token now shows as `[redacted]`, not `Bearer
  [redacted]`. Ways out: hide only
  `.env` values from files no bot run has written, hide them by their name's shape instead, or
  accept it.

- **`forge-core` depends on `url` now** (9617782; accept or say otherwise): parsing only, no
  network, so one parser (`forge_core::address::keeps_secrets`) decides where a credential
  may be sent, for the config load, the MCP client and the sign-in page alike. The house
  style (`forge/skills/forge-rust-style`) lists forge-core's dependencies as serde,
  thiserror, toml and uuid and calls adding one a design change; say yes and the list gains
  `url`. Since card #177 it has `serde_json` too, for a tool's JSON Schema in
  `forge_core::conversation`, and `forge-llm` depends on `forge-core`, as spec §14.3 has it and
  the house style doesn't.

- (M3) a remote MCP server with OAuth to test against (bots' browser is Forge's own, ADR 7).

- (M4, M5) a GitHub repository and token for PRs and checks.

- (M7) a Sentry project and a staging environment for the drill.

- (GA) an Apple Developer ID for signing and notarization.
