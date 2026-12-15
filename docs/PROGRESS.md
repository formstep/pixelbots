# Progress

The plan to Forge 1.0, from the release plan in [spec.md](spec.md) §19 and the acceptance
criteria in §20. Tick an item (`[x]`) with the commit that finished it. An item that can't be
finished without Onur moves to **Needs you** at the bottom, with exactly what is needed.
Each milestone ends with its *usable when* scenario, written as a test.

## M0: Daemon and chat (built)

- [x] forged: socket, versioning, factories, store, event log and subscriptions, run journal,
  interrupt and resume, suspend on shutdown, config snapshots, `/doctor`
- [x] xAI streaming adapter with a Keychain key; fake provider
- [x] TUI: chat with channels and bot chats, streamed replies, mention confirm, runs screen,
  reconnect; CLI
- [x] Usable when: `kill -9` mid-reply → interrupted → `r` resumes; two clients stream the same
  reply (`crates/forged/tests/survives_kill.rs`)

## M0-verify: close the gaps

- [x] First commit of the M0 tree as it was handed over (`chore: Forge at M0`) (deb2a6e)
- [x] `cargo test --workspace --locked` passes on macOS: 81 tests, clippy clean after marking
  the off-macOS file secret store (6843302)
- [x] Two TUI windows stream the same reply (drive two `scripts/drive_tui.py` sessions against
  one daemon): seen on macOS, both windows showed the same partial and final text;
  repeatable with `scripts/two_windows.sh` (3818752)
- [x] Typed run and bot statuses in `forge-proto` (enums instead of strings); also step,
  wait-reason, check and factory states (d5f5346)
- [x] `cargo deny check` and the MSRV check (`cargo +1.89 check --workspace --locked`) pass,
  or `deny.toml` / `rust-version` are corrected: rusqlite 0.41 for a SQLite advisory raised the
  MSRV to 1.89, jiff replaced the unmaintained chrono (ADR 3); both checks pass (ddf61df)
- [x] Remove the empty `examples/` folder and `target/forge-import.tar.gz` (both untracked; the
  archive held only older copies of files committed in deb2a6e) (e0c60e9)
- Closed: `survives_kill.rs` passes on macOS; thermo-nuclear review of deb2a6e..e0c60e9 found
  two blockers, both fixed in e0c60e9.

## M1: Bots that change code safely (spec §7.1, §7.3, §8, §6.5, §10.4, §16.2)

Started after e0c60e9 (review its changes with `git diff e0c60e9..HEAD`).


- [x] Tool calling in `forge-llm`: streamed OpenAI-style tool calls, usage, retries; the fake
  provider scripts tool calls (§12, §18) (855b61d)
- [x] Agent loop: model turn → tool calls → results → next turn, each tool call a journaled
  step with side-effect flag and idempotency key; unknown steps reported to the model on resume
  (§7.4, §16.4) (8c77637)
- [x] Projects: `project.link` with a path per Mac in `local.toml`; interactive runs work in
  your checkout (§7.1, §14.4) (c2e242c)
- [x] File tools: read, list, write with the stale-write check; real-path checks (no `.git` at
  any depth, case-insensitive; no symlink escapes; inside the workspace) (§7.1, §8.6) (8c77637)
- [x] Command runner: parse, check every segment, run argv directly in its own process group,
  env allowlist from captured login environment, `CI=1`, stdin closed, 10 min timeout, 5 MB
  output cap, stop = SIGTERM then SIGKILL (§8.2, §14.1) (8afe4b7)
- [x] Permission rules in force: team rules, personal grants in `local.toml`, run grants,
  factory `policies/` ceilings, `never` wins (§8.3, §8.5) (5682c5d)
- [x] Permission asks: the run waits (`waiting: permission`), an approval is stored, the ask
  shows the exact parsed command and the bot's reason, answers: once · this run · always on
  this Mac · always for the team (a proposal to `bot.toml`) · deny, with an editable command;
  answered in place in the TUI (§8.4, §17.3) (88dd36d, 834b224)
- [x] Git safety net: refused git forms, hooks off unless allowed, safe git environment,
  snapshot refs before destructive commands, restore (§8.6) (f8abd0f, c2d444f)
- [x] Redaction of command output and tool results (§16.2) (b743c1d)
- [x] Your `!` shell in the TUI (PTY in the client), recorded with `shell.record`; hidden from
  bots unless shared; in a bot chat the bot reacts (§6.5) (db571c4)
- [x] Runs screen tabs `runs · log`, the log backed by `event.query` (§10.4) (4e64b8f)
- [x] Run budgets: tokens, tool calls, wall time, per-tool timeout; `waiting: budget` asks to
  continue (§7.3) (a5132cc)
- [x] Factory-file trust: permission, automation, workflow and MCP files apply only if they
  match the last commit or a Forge form wrote them; otherwise one-key confirm (§8.6) (11903b2)
- [ ] Usable when (§19): developer fixes a failing test in your checkout after one ask for
  `cargo test`; `cargo test && rm -rf x` is refused; a `bot.toml` edited by a command isn't
  applied until you confirm; a bot's `reset --hard` can be restored
- [ ] Dogfooding begins: `forge-dev` registered with this repo as its project (§22.3)

## M2: Workspace (spec §10.1, §10.2, §5.3–5.5, §6.1–6.4, §16.1)

- [ ] Board: boards, columns, cards, comments, activity; Ready starts the assigned bot
- [ ] Waiting screen and approvals of every kind; bot-written and external @mentions go there
- [ ] Memory: `memory.save`, full-text search, taint marks, Memory tab, 500 per bot
- [ ] Notes (`bot.note`) and questions (`bot.ask`, answer-only runs, depth 3)
- [ ] Custom channels (`/new-channel`), message visibility, the slash command palette
- [ ] Files screen collections; artifacts
- [ ] Proposals: diff, accept, reject, edit; skill changes apply only when accepted
- [ ] Trust labels on content and tainted runs (§16.1)
- [ ] Usable when: you @qa from a card comment and press Enter; developer's @qa lands in
  Waiting; qa's skill change shows as a diff and applies only when you accept it

## M3: MCP (spec §11)

- [ ] `forge-mcp` on rmcp: stdio and Streamable HTTP clients, supervisor, tool cache with
  schema hashes
- [ ] OAuth with tokens in the Keychain; `/connect`
- [ ] Trust for new servers and changed tools; MCP tools as permissions; per-run instances
- [ ] Usable when: qa screenshots a page at two widths through the Chrome MCP with
  run-JavaScript asking; a remote OAuth server survives a daemon restart

## M4: Automations and worktrees (spec §9.1, §7.1, §8.6)

- [ ] Automation files, all v1 triggers, guards, circuit breaker, kill switch, automation host,
  catch-up after sleep, local switches
- [ ] Worktree manager (create, share per workflow run, remove, sweep orphans)
- [ ] Sandbox for automated commands (decision §21.2; default on, behind a setting)
- [ ] Waiting asks with macOS notifications
- [ ] Native GitHub: PRs, required checks, merge pinned to a SHA
- [ ] Usable when: review-on-commit posts once per commit, even after a restart; closing the
  lid across a scheduled time gives exactly one catch-up run; a daemon that isn't the host
  doesn't fire

## M5: Workflows and build-feature (spec §9.2, §9.3, Appendix B)

- [ ] Workflow engine: bot, check and system steps, attempts, gates, outputs, resume at a step
- [ ] build-feature: product-owner intake → spec in `knowledge/briefs/` → cards in Ready →
  worktree → developer, qa, reviewer, wording check → PR with your merge; designer gate
- [ ] Usable when: "Customers want CSV export" becomes a spec and 3 cards; Ready produces a PR
  with tests while your checkout stays untouched; killing the daemon in step 3 resumes at step 3

## M6: First launch, setup, templates, retro (spec §13, §6.3, §5.4)

- [ ] First launch interview and bot suggestions from the `starter` template
- [ ] Setup routines, one bot at a time, postponable
- [ ] Templates: `/install <url>` pinned to a commit, full preview, automations off, `forge.lock`
- [ ] retro-bot retros and proposals that open the right form
- [ ] Usable when: on a fresh repo, a new user goes from `forge` to a working team with a
  glossary in under 20 minutes; `/install` previews everything and lands uncommitted with
  automations off; a retro proposal opens the right form

## M7: heal-incident with your merge (spec §9.4)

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
- [ ] Signed and notarized release; `forge upgrade` / `forge rollback` (§22.1)
- [ ] Docs
- [ ] Every acceptance criterion in §20 checked, each with the test or demo that shows it

## Follow-ups found along the way

- Status glyphs and tones in one place: `glyphs` returns a glyph and a tone, `Theme` maps
  tones to styles, the bot-row glyphs move there too (M0-verify review).
- `FactorySummary` carries `state` and `problem`, one fact twice; fold the problem into the
  degraded state (M0-verify review).
- `forge doctor` checks: small `ok`/`warn`/`fail` constructors instead of `check(.., status, ..)`
  (M0-verify review).
- Reap stale command process groups at startup, matching pid and start time (spec §14.1).
- Cost per run: a price table per provider and model to fill `cost_micros` (spec §7.6, §12).
- Replay provider and `forge run replay <run>` (spec §12, §18).
- Blob store for large outputs, with a tool to page through them; today the model sees the
  first and last 16 KB and the rest of a long read or command output isn't kept (spec §7.4).
- Share one provider per name across runs so the rate-limit gate is shared (spec §12).
- "Always for the team" only stores a pending proposal (kind `proposal`) and grants the run;
  nothing is written to `bots/<bot>/bot.toml` until M2's proposals screen accepts it (spec §8.4,
  §10.1).
- A macOS notification when an automated run starts waiting on you (spec §8.4, M4).
- Git arguments that name paths outside the workspace (`git worktree add /x`, `clone … /x`,
  `diff --output=/x`) aren't checked; in automated runs the sandbox covers them (spec §8.6).
  Git run through a wrapper (`env git …`, `xargs git …`) gets the forced settings but not the
  refused-form check.
- Redaction covers tool results, asks, notices and decision records. The model's own words
  (its replies, the arguments of its calls, step summaries) aren't redacted: it only sees
  redacted inputs, but could still repeat a secret you typed in chat (spec §16.2).
- A snapshot's ref is saved before the command runs but its row only when the step finishes;
  after a crash in between, the ref is in the repo but `forge git snapshots` doesn't list it.

## Needs you

- **Open decisions** (spec §21): auto-merge limits, sandbox for automated commands, who merges
  and reverts. Defaults are built behind settings until you decide.
- **xAI API key and OK to spend** for a live check of the Grok adapter (`forge secret set xai`).
- **Watch launchd once on the Mac:** `kill -9` forged and see it come back by itself.
- (M3) a Chrome MCP server and a remote MCP server with OAuth to test against.
- (M4, M5) a GitHub repository and token for PRs and checks.
- (M7) a Sentry project and a staging environment for the drill.
- (GA) an Apple Developer ID for signing and notarization.
