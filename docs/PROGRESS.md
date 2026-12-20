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
  provider scripts tool calls (§12, §18) (855b61d; replaced by Claude Code, f32b60f)
- [x] Agent loop: model turn → tool calls → results → next turn, each tool call a journaled
  step with side-effect flag and idempotency key; unknown steps reported to the model on resume
  (§7.4, §16.4) (8c77637; the loop is now Claude Code's, f32b60f)
- [x] Bots run in Claude Code on your subscription (ADR 0006, Onur's change): a headless
  session per run with Claude Code's tools off and Forge's tools as its only MCP server
  (`forged mcp`, a token per session that reaches that run's tools and nothing else), its
  first event checked for foreign tools and API keys; asks and budgets hold the call open
  without a slot, and a session that ended first is resumed with a note; usage limits wait;
  the HTTP providers are removed; a fake `claude` runs every scenario through the real MCP
  path, and a live check with Claude Code 2.1.326 held a call 150 s (§12) (f32b60f, 1c1132b)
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
- [x] Usable when (§19): developer fixes a failing test in your checkout after one ask for
  `cargo test`; `cargo test && rm -rf x` is refused; a `bot.toml` edited by a command isn't
  applied until you confirm; a bot's `reset --hard` can be restored (393e37c, the scenario
  `m1_bots_change_code_safely`; review fixes efa5e3b–a0a4e29)
- [x] Dogfooding begins: `forge-dev` registered with this repo as its project (§22.3), on a
  release build with a home of its own in `/Users/onur/git/forge-dogfood` (not your installed
  Forge; you OK'd spending your subscription on 2026-12-15). Card #1: the developer bot
  reproduced `forge say` cutting replies, wrote a failing test and fixed the server's order;
  stopped at 1.6M tokens and finished by hand (03d78ca; the server half waits for you).

Closed: thermo-nuclear reviews of `e0c60e9..HEAD` (core and store, the daemon's runtime,
RPC, protocol and client). The first found blockers (loose asks and answers, free-string
store columns, a split composer, git reads that wrote files, secrets in a capped ask,
untested refusals); they were fixed in efa5e3b–a0a4e29. The second, adversarial, defeated
the git safety net in ways those fixes missed (a planted repository's programs run by a
local push, `./git`, a symlink made earlier in the same line, `clone --bundle-uri`, losses a
snapshot can't undo, look-alike program names on APFS) and found house-rule breaks; they
were fixed in 79b4ce8 and 86dbd2d, each with a test that fails without its fix. A third
review, of those two commits, found more ways to lose work or reach outside (pruning through
`tag <x>` or your git config, `reflog drop`, letters a Mac's disk takes for ASCII beyond `ſ`,
files git opens from the repository's top, remote names counted as files) and that
`update-ref -d`, `branch -M` and `tag -d|-f` lose commits no snapshot kept; fixed in
209b3eb–75426a2. Its fixer found that a fetch moving tags by force, the fetch refspecs and
reflog expiry in your git config, and `core.logAllRefUpdates=false` lose commits too; fixed
in 4e499d6–c3403cb. A fourth, of the switch to Claude Code (f32b60f), found that a
resumed session could miss results Forge had and that a call you approved after the model
spoke was dropped; fixed in a878d47 with its cheap suggestions. It also showed that a
command you let a bot run can answer Forge's asks over the socket as you: that follows from
unsandboxed commands, which spec §16.9 accepts, and is under "Needs you". A final
thermo-nuclear review of all those fixes (1c1132b..c3403cb) found that a snapshot missed a
ref named in another case or with letters the disk folds, every stash entry behind
`update-ref -d refs/Stash`, a restore that didn't move refs back, and fetch and push by a
remote's name refused in a project inside a larger repository; fixed in 93ae6a5–184e2dd,
with snapshots for a symbolic ref and `stash drop 1` found on the way. Every fix has a test
that fails without it. A sixth review, of those fixes, got past them again (a symbolic ref
to the stash, `fetch --refmap`, a `--list --no-list` that hid a refused name, a restore of
`stash drop 'refs/stash@{1}'` that stopped halfway). What a snapshot saved was read from the
command's words while git resolves names its own way, so snapshots now come from the
repository's state: every local ref, stash entry and branch reflog is recorded before a git
write and what it lost is kept after (d75507a–36d7d18, with a corpus scenario that replays
every earlier reviewer's command). A seventh review, bounded to blockers, found the state backstop holds every earlier bypass,
but it broke three restores and relaxed a refusal; fixed in d4f0b93 and c7fce94. It also found
losses older than the backstop: shallow fetches are now refused (f9f0526), and the old
words-based snapshot path it left behind is gone (f1b1c7d), each with a test that fails
without its fix. Onur accepted the backstop with its two remaining gaps on 2026-12-15 (a
commit only a reflog entry's old side keeps after your own `gc` expired older entries; an
older stash entry behind a broken newest one; ignored tests in `scenarios/review7.rs`), and
the spec §8.6 changes that came with it. An eighth review, of everything after the seventh
(36d7d18..f1b1c7d, with the TUI polish), found three blockers: a tangled broken-ref refusal
in the git net (one check now, refusing beside any broken ref as before the backstop,
05c766e), TUI notices read by parsing the daemon's English (each notice now names its
approval as data, 9ef171f), and chat activity read by key from a text search (typed events
loaded by kind, c6edfcc–6d0ff4f). A ninth review, of those fixes, found no blockers; its
comment fixes are in the commit after. What the reviews suggested is under "Follow-ups".

## M2: Workspace (spec §10.1, §10.2, §5.3–5.5, §6.1–6.4, §16.1)

- [x] Board: boards, columns, cards, comments, activity; Ready starts the assigned bot. Built
  (e83520a..247e63a): cards with every field §10.1 names, comments, activity as events, the
  start rules, `forge card`, the TUI board (`<` `>` move, `@` assigns), `card.search`
  and `board.list` with `forge card search|boards` (66f56c6..179e0f0); bots make cards and
  comment, as themselves, each action under its own `[permissions.board]` rule (cc1890d..).
  Review 12 (of the board, the search and the fixes since review 11) found one blocker, a card
  on a project not linked here starting its bot with no project, fixed in 0d37e51; from its
  suggestions, a bot's card text stays fenced after you edit it and the fence makes every `<`
  inert (32a584b), reordered blockers start nothing and a search is at most 200 characters
  (d893b5b), and the start logic is in `cards/ready.rs` (651b374). From review 12 since: an
  edit that makes a card in Ready startable (you assign its bot, drop what it waits for)
  starts it once (`scenarios/ready.rs`); forged refusing a subscription isn't shown as forged
  down (`subscribe_failed`, 26ba9a4's flag, tested); what `board.show` does with each board
  `board.list` lists is pinned (`each_listed_board_opens_or_says_why_not`) and under "Needs
  you". A comment's `@bot` asks (the Waiting item). Proposing a glossary term (§8.1) comes
  with domain-expert (M6), product-owner's cards in Ready with build-feature (M5, §9.3); bots'
  board actions are in the M2 review's scope; review 12's other two suggestions are
  follow-ups. Where it differs from the spec is under "Needs you".
- [x] Waiting screen and approvals of every kind; bot-written and external @mentions go there.
  Built: a bot's `@bot` waits as a run-start approval, once per run and bot, and approving it
  starts the bot with `you_approved` in the same transaction that answers it, reading the
  request fenced as a bot's words (91a5184; protocol 8; `scenarios/requests.rs`, each refusal
  toggled); the TUI's Waiting, `↑` above the sidebar's first channel, lists permission,
  budget, run-start, mention and trust asks and interrupted runs by kind, oldest first, answers
  them with their cards' keys, and holds its selection by item (e821be8); rules proposed for
  the team are listed and answered there and in the chat too (the Proposals item). Mentions
  in card comments (`rpc/comments.rs`, `requests::from_comment`; `scenarios/comment_mentions.rs`,
  each refusal toggled but the write-side "only once written" check, a backstop behind the
  card check made in the same transaction): your comment's `@bot` goes to that bot's chat as your message
  `On card #N: …` and starts it there as that message would, as the card's run if it's the
  card's bot; the TUI shows what it starts first (`card.comment_preview`), `⏎` comments and
  starts, `esc` goes back to writing, and an edit asks again. A bot's comment's `@bot` goes
  to that bot's chat as the bot's message and waits in Waiting as its request, once per run
  and bot with its chat mentions, only once the comment is written (a denied one asks
  nobody); its `@you` waits as a mention. Neither asks the commenting bot, nor anyone for
  `@all` (a card has no channel). A tainted run's request or mention is marked `!` in
  Waiting, the chat and `forge approval list`, and the run it starts is tainted. Gates (M5),
  reconnects (M3) and escalations (M7) come with their milestones; the `question` kind is under
  "Needs you" (a bot's question to another needs no approval), as are mentions found in your
  `!` output.
- [x] Memory: `memory.save`, full-text search, taint marks, Memory tab, 500 per bot.
  A bot saves a note with `save_memory` (no ask), written with the call's result; whether
  its run is tainted is read in that transaction and marks it `!`. A run starts with the
  bot's memories that share words with its request (the message, or the card's title and
  description; SQLite FTS5, stemmed, best match then newest; at most 8 and 6000 characters),
  after its instructions, each fenced as data and without the secrets known now; they count
  as used, and a `!` one taints the run (`run.tainted`). Private to the bot; a deleted one is
  gone from every list and run. Refused, for a bot's save and for yours: empty or longer
  than 2000 characters, a character you wouldn't see, a secret in the text or the tags (with
  every linked project's `.env`), more than 8 tags or one that isn't a plain word, and an
  501st memory. `memory.list/search/create/update/delete` (bots can't call them), `forge
  memory`, the log's lines, and the Memory tab (`tab` in a bot's chat, or `/memory`): read,
  `e` edit in your editor, `a` add, `d` then `y` delete, `u` least used first to prune
  (store migration 19, `scenarios/memories.rs`, each refusal toggled). Taint itself is set by
  the Trust labels item below.
- [x] Notes (`bot.note`) and questions (`bot.ask`, answer-only runs, depth 3).
  **Notes:** a bot leaves another a note with `leave_note`, freely, written with the call's
  result and marked `!` if its run had read untrusted content. The other bot's next run is
  given it after its memories, fenced as a bot's words and without the secrets known now (a
  `!` one taints that run); it's read and marked delivered in the transaction that journals
  the run's seed, so one run gets it, applied when that run completes and sent again if it
  doesn't. The log shows the trail and the sidebar the count (` · 1 note`). Refused: to
  yourself, to a bot that isn't there, a secret, text a memory couldn't hold, a 21st waiting
  (store migration 20, `scenarios/notes.rs`). **Questions:** `ask_bot` starts the asked
  bot's answer-only run (authorization `question`, depth + 1, no ask to you), linked to the
  call so a run driven again, or after a restart, finds the one run its call started (unique
  index, migration 21). The asking run waits without a slot (`waiting · question`, shown as at
  work) and goes on with the answer, fenced as the bot's words; a tainted answer taints it,
  and what the answering runs spent counts against its budget. The answering run reads only
  (files, skills, a question within depth): the rest isn't offered and is refused; it says
  nothing in the channel and its mentions ask nobody; it gets its memories but not the
  notes. Refused: yourself, a bot that isn't there, past 3 deep, a run that has read untrusted
  content, a secret. Stopping or discarding either run: the asker is told, or the answering
  runs stop with it; an asker whose session dies meanwhile hears the answer in the next. One
  slot is enough, even three deep (`max_concurrent_runs` below 4 now holds). The board and the
  Runs screen show a run waiting for an answer as at work, not asking you. Protocol 10
  (`scenarios/questions.rs`; each refusal toggled).
- [x] Custom channels (`/new-channel`), message visibility, the slash command palette
  (8641ecd..1da7fc8): `channel.create` appends a channel to `channels.toml` (refusals each
  tested; bots can't call it), a bot reads only the channels it's in (asked elsewhere, only
  the message that asked it), and `/` shows the palette from the one command table Enter runs
  from. Visibility itself (shell output hidden until `/share` shares it) was there from M1.
- [x] Channel instructions and changing a channel's bots (`channel.update`; `/instructions`,
  `/add-bot`, `/remove-bot`): written through the trust guard, given fenced to member bots
  only, each refusal tested, bots can't call it. What comes next for channels (inbox, tool
  limit, rituals) is proposed in [design/channels.md](design/channels.md), not built.
- [x] TUI navigation and look: `esc`, then `←`/`→` between screens and `↑`/`↓` between
  channels and bots; `/` opens commands from every screen; a spark per bot that turns while
  it works; the footer says in words whether Forge's background service runs.
- [x] TUI polish, responsive layout and completion (dd92a5f and the commits after it on
  `worktree-agent-a84d1345946e62cb4`): a bot's spark sits left of its name over a message
  (no tile); one text edge per pane with marks hanging before it; message lines stop at 100
  columns; the sidebar narrows, hides under 64 columns and is resized by dragging its edge;
  the footer's state shortens before its keys go; one completion list for `/` commands and
  their arguments, `@` mentions and `!` shell lines (programs on `$PATH`, paths, shell
  history; read-only, on this Mac, never sent to forged). Screenshots before and after at
  60×20, 80×24, 120×40 and 200×56 were taken with a throwaway daemon.
- [x] Files screen collections; artifacts (§10.2): the Files screen lists what there is to
  read by collection (pinned; knowledge: glossary, decisions, specs; made by runs; brought in;
  code), each file with who made it, in which run and when (for a factory file, its last
  commit's author and `Forge-Run` trailer), the selected one beside the list, and the folder
  tree one key away (`t`); `space` pins. Store table `artifacts` (migration 23, Appendix A),
  kept in step with `knowledge/GLOSSARY.md`, `knowledge/adr/*.md` and `knowledge/briefs/` when
  listed, so a pin outlives a reload and goes with a file that's renamed or deleted.
  `artifact.list/get/pin` (protocol 11) ask for a file by id, never a path, and show it only
  if it's a regular file inside the factory (no link), at most 256 KiB and text, without the
  secrets known now (`scenarios/files.rs`; each refusal toggled). What runs make and what's
  brought in have nothing to make them yet, and the code link has no Git screen to open
  (under "Needs you").
- [x] Proposals: diff, accept, reject, edit; skill changes apply only when accepted.
  Rules proposed for the team ("always, shared with the team") are accepted or rejected in
  Waiting and the chat; accepting writes them into `bots/<bot>/bot.toml` keeping its layout,
  trusted as yours and uncommitted, only while that file is the version in force, nothing
  says never and no factory policy asks each time for them, and none holds a secret; a link
  is never followed, and accept, reject and a second accept never cross (`config::grants`,
  `rpc/factory_edit.rs`, `scenarios/proposals.rs`). A bot is told its skills and reads one
  with `read_skill`; `propose_skill_change` leaves the whole new `SKILL.md` waiting as a
  proposal (store table `proposals`, migration 18, protocol 9) while the run goes on, shown
  in Waiting, the chat and `forge approval show` as a diff from the file as it is. Refused:
  a skill the bot doesn't list, empty, too big or unchanged text, front matter that doesn't
  name the skill, characters a diff wouldn't show, a secret in the text or the reason, a
  second change to the same skill while one waits. You may replace its text (`e` opens your
  editor; `forge approval text|edit`; `proposal.get`/`proposal.edit`), checked the same way.
  Accepting writes it only over the version it was made to, never through a link, never with
  a secret the project knows by then; an edit and an accept never cross; rejecting changes
  nothing. A tainted run's change is marked (`scenarios/skill_changes.rs`, each refusal
  toggled but the write-side folder check, a backstop behind the read's, toggled with it).
  Proposals are listed and answered as approvals (under "Needs you"). Glossary terms and
  ADRs (domain-expert, M6), automations (M4) and retro proposals (M6) come with their
  milestones.
- [x] Trust labels on content and tainted runs (§16.1). Content keeps its label (`you`,
  `factory`, `bot`, `external`); what you print with `!` is external, and a message or card a
  tainted run writes is marked so as it's written (migration 22). A run is tainted, in the
  transaction that gives it the content and with what it read (`runs.taint_sources`, shown on
  the Runs screen and in the log), when it reads shared shell output, a tainted run's message
  (its channel's history, or a request you approved), a card a tainted run made (named or
  started), a `!` memory or note, or a tainted run's answer. A tainted run can't widen its
  permissions: its asks keep no rule, and an answer for the run, the Mac or the team is
  refused where it's taken, even for an ask from before the taint; it asks before a `git push`
  whatever its rules allow (a `never` still refuses); it asks no bot a question
  (`scenarios/tainted.rs`; each refusal toggled).
- [x] Usable when: you @qa from a card comment and press Enter; developer's @qa lands in
  Waiting; qa's skill change shows as a diff and applies only when you accept it (the
  scenario `comment_mentions::you_at_qa_from_a_comment_and_developers_at_qa_waits_and_qas_skill_change_waits_for_you`
  and the TUI's `a_comment_that_mentions_a_bot_says_what_it_starts_before_it_is_sent`)

The thermo-nuclear review of M2 (80603a1..244afff; four reviewers: RPC, store and proto; the
run engine and tools; forge-core; the TUI and CLI) found six security blockers and held
fourteen structural findings as blockers. All are fixed (f5f5889..b8da50b), among them:
- a tainted run asks before any git command that reaches another repository;
- a step's summary is kept without secrets;
- one check for characters you wouldn't see;
- a comment and its runs are written in one transaction;
- a comment's trust follows from its author;
- one `KeyMode` for the keys and the footer, with a test that every key the footer names
  does something.

The four reviewers re-read the fixes (244afff..8458e2e) and each said "approval bar: yes".
One regression they found is fixed in 7d24f20: your own Windows line ends were refused. What
they left is under "Follow-ups".

## M3: MCP, the browser and secrets (spec §11, §16.2, ADR 7, ADR 8)

- [x] `forge-mcp` on rmcp: stdio and Streamable HTTP clients, supervisor, tool cache with
  schema hashes. Only `forge-mcp` sees rmcp. A local server starts in a process group of its
  own, in a folder of Forge's, with only the basic variables of your login environment and
  the ones its entry lists (never a credential); stopping it stops its group, and what it
  last wrote to stderr says why it failed. The supervisor keeps one instance the factory's
  runs share, or one per run (`instances = "per-run"`, stopped as the run ends), starts it
  when first used and again after it stops (waiting 1 s, 2 s, … up to a minute while it keeps
  failing), and lists its tools again only when the server says they changed. Each tool is
  kept (`mcp_tools`) with the SHA-256 of everything the model is shown of it.
  `mcp/servers.toml` is checked as it loads; `forge mcp servers|tools|test`. Tested against a
  fake server run as a process and over HTTP (`forge-mcp/tests/servers.rs`) and in
  `scenarios/mcp.rs`; each refusal toggled.
- [x] OAuth with tokens in the Keychain; `/connect` (ADR 9). An entry says what connecting
  takes: `auth = "oauth"` (you sign in, in your browser: Forge registers itself with the
  server's authorization server, the browser comes back once to a listener on `127.0.0.1`,
  the tokens are kept and refreshed as they run out, one instance at a time), `auth =
  "token"`, or a local server's `secrets` (variables whose values you type). What `/connect`
  gives a server is one Keychain item of its own, bound to the server's address or command
  line: an entry that now says otherwise gets nothing. Plain http with a token, or a sign-in
  page that isn't https, is refused; values are redacted like secrets and never journaled;
  connecting or disconnecting starts the server again. `forge mcp connect|disconnect`, and
  `/connect <server>` and server lines on the Secrets page (`s` connects, `d` disconnects).
  Tested against the fake's own OAuth server (registration, PKCE, tokens that last 2 s,
  refresh tokens that work once) in `forge-mcp/tests/oauth.rs` and `scenarios/mcp_connect.rs`,
  where a sign-in survives two restarts with a refresh between; each refusal toggled.
- [x] Trust for new servers and changed tools; MCP tools as permissions, offered through
  Forge's own MCP server to every bot whose rules don't forbid them; per-run instances. A
  server's tools are offered only as you OK'd them, of the server as its entry is now: a run
  that starts while a server is new (or its entry changed) asks about it by its command line
  or address, and Forge doesn't start it for bots before you OK it; then its tools are listed
  and asked about in Waiting, each in the server's own words (`forge mcp tools` asks about
  both at once). Later listings ask about new and changed tools, once per set: a set you
  turned down isn't asked again until it changes, and an OK is for the entry shown. A run is
  offered each OK'd tool as `<server>__<tool>` (a name Claude Code can't take isn't offered),
  but none a rule says never for, and none in a run answering a question. Each call is a
  permission like a command (`[[permissions.mcp]]`, a server's tools or named ones; policies
  only cap): asked about by default, `server.tool` kept for the run, this Mac or the team; a
  tainted run asks each time and keeps nothing; a never refuses even after an answer. The
  server must list the version offered, else the call is refused and the new version asked
  about. What a server returns, a failure too, taints the run in the transaction that gives it
  to the model, redacted and cut at 100 000 characters, with its first PNG or JPEG (told by
  its bytes) as an image; what a server that can't be reached said goes to the log, not to a
  clean run. `instances = "per-run"` runs one instance per run, stopped as it ends.
  `scenarios/mcp_trust.rs`, `scenarios/mcp_calls.rs`; each refusal toggled.
- [x] `forge browser`: a command the runner runs inside forged, a headless Chrome per run
  with a throwaway profile, element refs, screenshots a bot reads (the read tool returns
  images), the built-in `browser` skill; pages outside `localhost` taint, and a tainted run
  asks before opening one. A line that runs Forge must be one `forge browser` command alone;
  it's ruled, asked about and journaled as a command, and a screenshot's path is a write the
  bot's file rules decide. Chrome is driven over a pipe (it ends when forged does). The page
  lives in a browser context whose every connection goes through the run's SOCKS proxy, which
  notes each host before a byte flows; Chrome's own connections go to a second proxy that
  refuses them all. A clean run's browser goes anywhere, and the hosts outside this Mac it
  connected to come back with the result that could carry them and taint the run in its
  transaction; a run tainted by anything closes its browser to all but this Mac at once,
  cutting what's open, and a `goto` outside asks, then opens only that host while it loads and
  cuts it after. Each command starts once what was cut has closed. `read_file`
  gives a PNG or JPEG to the model as an image (MCP image content), and the journal keeps
  what it was, not its pixels. What a page says is redacted like any command's output, and
  downloads are refused (the console says so). `/doctor` names the Chrome. Real-Chrome tests run in the gate
  (`browser/tests.rs`: images, fetches, beacons, WebSockets, workers, service workers,
  redirects, popups, odd addresses), with `scenarios/browser.rs`; each refusal toggled.
- [x] Secrets for bots' commands (ADR 8): `secrets` in `bot.toml` grants a secret to command
  rules, its value only in those commands' environment, never the bot's; per-factory names in
  the Keychain; a tainted run asks first; a missing secret stops the command and names it; the
  journal keeps the names given; the Secrets page (`/secrets`). The store is the Keychain for
  the installed daemon and 0600 files under the Forge home for a daemon with a home of its own
  (2d3ac17), so development and tests never touch the Keychain. The value reaches only the
  command it's granted to, not the next command of the line or of a pipe (7e1eb8d,
  `scenarios/secrets.rs`; each refusal toggled). The Secrets page and `forge secret
  set|list|delete` set, replace and delete values, typed hidden; granting from the page is a
  follow-up, and which MCP servers use a secret comes with MCP.
- [x] Usable when: qa screenshots a page at two widths with `forge browser` and reads them,
  with `forge browser eval` asking; a remote OAuth server survives a daemon restart; qa's
  `npm test` gets `STRIPE_TEST_KEY` while the run's model, chat and journal show only its name
  (the scenarios pass: `browser::qa_screenshots_a_page_at_two_widths_and_reads_them_and_eval_asks_first`,
  `mcp_connect::a_remote_oauth_server_stays_signed_in_across_restarts`,
  `milestones::m3_qas_npm_test_gets_its_secret_while_only_its_name_shows`; ticked 2026-12-18,
  once the re-reads below had no blockers)

The thermo-nuclear review of M3 (d28efb0..62d9eb4; four reviewers: the TUI, CLI and protocol;
secrets, rules and MCP calls in runs; the MCP client and trust; the browser) found blockers in
each part. Fixed in 3cf1f8d..1b80f89, each refusal toggled: a paste is never keys; the CLI
cleans servers' words; secrets stay redacted after a restart and before any cut, and are at
least 8 characters; one URL parser decides where a credential may go; an MCP ask shows all an
OK covers; a run's browser taints by what its page context connected to (a proxy that notes
each host before a byte flows), cuts what's open when the run is tainted, and refuses
Chrome's own connections; a disconnected server's credentials can't come back through a stale
transport or a refresh; forged owns the work it does on its own; every refusal has a test.
The re-reads since (2026-12-16 and 17) settled T3, B2 and S8 and kept finding blockers, fixed
up to 22e4920. The latest, of 4255134 (asks and secrets) and 22e4920 (the MCP client), found 11,
fixed in d1e8197, c6d38d5 and the commit that says so here: a secret is hidden word by word, so
it hides no command and none shows for how it's quoted; asks stored in an older shape still
read; an OK acts only on the file or folder the ask showed; a diff shows each line end and byte
that changes; what a bot named stands in the ask's box, not in Forge's line; an MCP server that
never stops talking doesn't hold up its stop; its tools are listed each time one is called, so
one that changed unsaid isn't; what it writes to stderr and says of its tools is cleared of
secrets before it's cut, shown or kept; a client secret it gave is kept with the sign-in.

Those refusals were toggled and read again (2026-12-18). The MCP client, supervisor and trust
(1a963c3..9553b94) had no blockers. Asks and secrets took four more re-reads, each finding one
blocker the last had missed, fixed on `m3-fix` and squashed into the commit that ticks M3: a
secret running across a line's operators, redirects or a program's name can't be shown, so the
line never runs and offers nothing to keep (`CommandLine::shown_all`, read once for the line,
its commands, files and rules; `scenarios/shown.rs`); a run's step summaries and `tool.called`
events show a command as its card does, an MCP call cleared name by name before JSON escapes it,
a tool's name cleared before it's cut; a chat notice and a card for such a line offer only deny;
a refusal for a `never` that came while you thought names the rule, not the line's words; values
are found in linear time. The last re-read had no blockers; what it and the others left is under
"Follow-ups", and a kept secret that is a program's name is under "Needs you".

## M4: Automations and worktrees (spec §9.1, §7.1, §8.6)

Built on `draft/m4-3`, not merged: the squash into `main` is Onur's (it changes the sandbox and
the git safety net). Each box names the tests that show it.

- [ ] Automation files, all v1 triggers, guards, circuit breaker, kill switch, automation host,
  catch-up after sleep, local switches. Built: every trigger's file and event
  (`automation.rs`), the breaker (`an_automation_that_keeps_failing_switches_itself_off`), the
  kill switch and switches (`you_switch_automations_off_pause_them_and_start_one_by_hand`),
  the host, catch-up, the depth cap (`automations_that_start_each_other_come_to_an_end`,
  `automations_that_make_cards_for_each_other_come_to_an_end`), budgets
  (`a_card_that_comes_into_a_column_starts_one_and_its_budget_holds`,
  `automations_stop_when_the_factory_used_its_tokens_of_the_day`). Skipping a commit or pull
  request its own bot made, and `skip_if_author` for those, needed Forge to know which run made
  a commit: built on `draft/m5` (ADR 13, `a_commit_a_run_made_leads_on_from_it` and the rest of
  M5's first box). Left: `error_source` matches but has no events until M7's Sentry source.
- [ ] Worktree manager (create, share per workflow run, remove, sweep orphans). Built: a
  snapshot per automated run, removed with it, remade if half made, swept after a week
  (`a_review_reads_a_copy_of_the_commit_that_goes_with_it`,
  `a_worktree_that_is_nobodys_is_swept_after_a_week`, `beneath.rs`'s tests). Sharing one per
  workflow run, and its sweep, are built on `draft/m5` (the workflow engine's box,
  `a_workflow_runs_worktree_goes_a_week_after_the_run_ends`).
- [x] Sandbox for automated commands (decision §21.2; default on, behind a setting):
  `Sandbox::Automated` by default, `sandbox` in `bot.toml`
  (`a_bots_setting_says_which_of_its_runs_are_sandboxed`, `platform/sandbox.rs`'s tests, the
  wall around forged's git in `walled/tests.rs`).
- [x] Waiting asks with macOS notifications (`an_automated_run_reads_and_asks_for_the_rest`,
  `asks_you_werent_told_of_are_told_of_once_forged_is_back`).
- [x] Native GitHub: PRs, required checks, merge pinned to a SHA (`github/tests.rs`:
  `the_checks_waited_for_are_those_required`, `a_merge_is_of_the_commit_checked_only`; the
  `pull_request` trigger in `scenarios/github.rs`). Nothing opens or merges a pull request
  yet: M5's build-feature does.
- [x] Usable when: review-on-commit posts once per commit, even after a restart
  (`review_on_commit_posts_once_for_each_commit_even_after_a_restart`); closing the lid across
  a scheduled time gives exactly one catch-up run (`a_mac_that_slept_catches_up_once`); a
  daemon that isn't the host doesn't fire
  (`a_mac_that_isnt_the_host_starts_nothing_nor_what_is_old_once_it_is`,
  `a_mac_that_isnt_the_host_starts_none_by_hand_either`). Two Forge homes on one Mac both
  count as its host: see "Needs you".

## M5: Workflows and build-feature (spec §9.2, §9.3, Appendix B)

On `draft/m5`, stacked on `draft/m4-3` (unmerged): `main` is merged into it once M4 is in.

- [x] Which run moved a ref (ADR 13, proposed, so Onur's to accept): forged lists the refs
  around every command line that can move them and keeps what moved (`run_moves`, migration
  30); a commit event is caused by the run that left its branch there, a pull request opened
  or updated by the run that left any ref at its head (a review, merge or close by no run);
  else by a run of the same repository with such a command under way, else by one unsettled
  (a crash in `run_command`, refs unreadable after, a plant stuck), until the next look of
  that kind ends the mark. A sandboxed line in a worktree Forge made can't move your refs
  (probed: `Operation not permitted` on `.git/refs` and the worktree's index), so it lists
  none and is never a suspect. The event's run is that run's child, and its bot's own
  automations skip it (`a_line_moves_what_it_moves_whatever_its_words`,
  `a_sandboxed_line_in_a_made_worktree_moves_nothing`,
  `a_stuck_plant_keeps_the_snapshot_saved_before`, `a_commit_a_run_made_leads_on_from_it`,
  `a_commit_seen_while_its_command_runs_is_its_runs`,
  `a_commit_while_a_sandboxed_command_runs_is_yours`,
  `a_commit_while_your_bots_command_runs_is_taken_for_its`,
  `a_commit_is_its_runs_seen_from_another_project_of_its_repository`,
  `a_mark_ends_at_the_next_look_though_nothing_moved`,
  `a_pull_request_a_runs_commit_heads_is_its_runs`, `automations::movers` tests,
  `a_run_cut_short_in_a_command_is_unsettled`, `run_moves` tests; each toggled). Not yet
  tested: the cap reached through commits, which needs a step that may commit (the workflow
  engine's first test). `c2f82a1`'s message says each refusal had a test; these were added
  after it.
- [ ] Workflow engine: bot, check and system steps, attempts, gates, outputs, resume at a step.
  Built on `draft/m5`, each refusal tested and toggled:
  - Workflow files load with every mistake refused (`config::load::workflows`); a run keeps the
    version it started with. Migration 31 (`workflow_runs`, `workflow_steps`, `runs.workflow_run`)
    names things as the code does, not as spec Appendix A's line does (`workflow` for
    `workflow_id`, `config_snapshot` for `config_hash`, `card` and `project` columns, a worktree's
    path, branch and base commit for `worktree_id`, `budget_tokens` for `budget_json`, plus
    `round`, `channel` and `error`); the spec line is older than the code.
  - The engine (`forged::workflows`) decides each step from the stored attempts (pure
    `Workflow::next`), so a killed forged goes on where it was
    (`a_workflow_killed_in_step_3_resumes_at_step_3`, on a branch). A run that works in a branch
    gets a worktree on `forge/<id>-<n>`; a step's bot is held to automated runs' rules
    (`Run::unattended`), may not move a ref there, and runs sandboxed or not at all. forged
    commits a step's work with its walled git, records the move as the step's run's (ADR 13),
    and moves the branch before the run goes on (ADR 14's first half; `workflow_commits.rs`).
  - Check steps: `tests` runs the step's `commands` (the spec doesn't say where "configured test
    commands" live; they're the step's) in the sandbox on the branch's commit, puts the worktree
    back after, sends a failure back to `on_fail`'s step fenced and tainting, and runs again as
    the same attempt after a stop (`workflow_checks.rs`). `glossary_lint` and `regression_proof`
    are below; `permission_fixtures` pauses and asks.
  - System steps pause and ask: `open_pr`, `merge` and `revert` push or write to GitHub with
    your token, which ADR 14 asks Onur for (the token goes to `git fetch` only, today).
  - `workflow.start`, `list`, `runs`, `get_run`, `pause`, `resume` and `cancel` (protocol 16;
    `workflow_control.rs`). A run's worktree is made by its first look, not by `start`, so a
    card's or an automation's transaction can start one; one that can't be made asks you.
  - A card in Ready starts its workflow (`card_workflows.rs`): the one named on it
    (`cards.workflow`, migration 32, Appendix A's `workflow_id`; `forge card edit --workflow`),
    else the factory's one workflow with `input = "card"`, else one run of its bot as before.
    Two such workflows and none named: it can't start, and says so; a card on the factory's own
    board starts its bot rather than a default workflow that works in a branch. Each step is
    given the card, fenced by who wrote it; a tainted card taints the step. It never starts
    beside a workflow run it started that still goes, and only you change a Ready card's
    workflow. `workflow.start` takes a card only for a workflow for cards, on the board of the
    project it works on, and only one that can be worked now. A card shows its workflow run
    (`● workflow run #3`, `◆ … asks you` when paused) in `forge card` and on the board; `forge
    workflow list/runs/show/start/pause/resume/cancel` is the CLI.
  - product-owner's cards in Ready (§9.3, ADR 15, proposed, so Onur's to accept; the code that
    decides what bots may do, never auto-merged): a `ready_card` board rule of its own (no rule
    is `never`, so the tool isn't offered) and a `create_ready_card` tool. forged makes the card
    only for your own request, read from the stored run as it's decided and again as it's
    written: a message you typed started the run (not shell output, a bot's, a card's or another
    run's), `you_confirmed`, interactive, no automation or workflow, and not tainted. A card
    that can't start is refused before any ask; the ask says the assignee and what it starts,
    and an OK keeps `ready_card`, never `create_card`; if what it starts changed while the ask
    waited, nothing is written. The card and its start are one savepoint in the run's
    transaction (`Tx::unless_refused`), and what it starts is in the asking run's chain, one
    deeper (`ready_cards.rs`, `your_request_s_bot_makes_a_card_in_ready_only_whole`,
    `a_refused_part_of_a_write_leaves_nothing_behind`, `only_your_own_untainted_request…`,
    `a_run_is_your_request_only_from…`, `a_card_in_ready_s_ask_reads_back_only_whole`; each
    toggled; the write-side checks are backstops, as after your answer the gate decides the
    call again and refuses first: the run's check is unit-tested, a start that changed or
    can't happen between that decision and the write isn't; `6895bb1`'s message says every
    refusal is toggled, which overstates those two). A policy only caps `ready_card`. No bot
    has the rule until ADR 15 is accepted. Its gate (27) had one failure, Chrome not starting
    within 30s in `what_a_page_reached_is_in_the_result_that_could_carry_it` under the gate's
    load; it passed 3/3 alone. If it recurs, look into it: the last browser "flake" was a
    real bug.
  - An automation starts a workflow (§9.1, `action.workflow`; ADR 16, proposed;
    `automation_workflows.rs`, `an_automation_starts_a_workflow_that_starts_from_what_it_gives`,
    `its_own_workflow_runs_work_never_starts_it`, `a_workflow_run_it_started_is_its…`): the
    file names a workflow whose input its trigger gives and no `instruction`; anything else is
    refused at load, naming both. A run of it starts in the event's transaction from the
    event's commit, on its card if it starts from one, `standing_policy`, in the chain of the
    run that did it, one deeper. Each step is told what happened, what others wrote of it
    fenced, and is tainted as a bot's run would be; a telling that can't be read pauses the
    run. Its own work doesn't start it again: run end to end for a commit forged made of a
    step's work and a card a step made (a step's run ending goes the same way, by its run,
    untested end to end); the branch forged makes for the run has no new commit, so it starts
    nothing. One that can't start is written down as `refused` and said once a day in `#all`;
    by hand, one that starts from a pull request or an incident doesn't start (only an event
    gives a pull request, whose number is stored; Forge opens no incidents until M7, and no
    `error_source` event exists yet, so that pair only loads). No `pull_request` automation
    starts a workflow with a `tests` or `regression_proof` check, refused at load
    (`no_pull_request_starts_a_workflow_that_runs_its_code_in_a_check`, toggled): the run's
    branch starts at the pull request's commit, which may be anyone's, and the check would run
    it unasked in a sandbox that reads your files and reaches the network. `daily_tokens`
    counts its steps' runs; `forge automation run` says the workflow run it started;
    `pause-all` lists the workflow runs still going. Toggled as built, but the pull-request
    path (the event's number into the run's inputs, its title fenced and tainting a step) has
    no end-to-end test yet: the GitHub fake gives no pull request to a workflow automation in
    any scenario. Not yet: nothing trips its circuit breaker (under "Needs you").
  - The board's workflows in the TUI (§9.3, §10.1, mockup `Palette`; `board/workflows.rs`,
    `space_pauses_a_cards_workflow_run_and_lets_only_one_you_paused_go_on`,
    `slash_workflow_names_a_cards_workflow_and_starts_nothing`,
    `a_card_tells_a_workflow_run_you_paused_from_one_that_asks_you`): `space` on a card pauses
    its running workflow run and lets one you paused go on, hinted only when it would act; a
    workflow run a step paused asks you, and `space` only says how to resume it
    (`!forge workflow resume N`), so no key pressed in passing gives its steps their attempts
    again. A card's workflow run says whether you paused it (`you_paused`, protocol 16), so the
    board shows `■ workflow run #3 paused` apart from `◆ … asks you`. `/workflow <card>
    <workflow|none>` names the workflow a card starts in Ready, offering cards not done and the
    workflows for cards (loaded with the board and again on `factory.loaded`); it starts
    nothing. The open card shows its workflow and its workflow run. The board reloads on
    `workflow.*` events, so a run that pauses or ends by itself shows without a key. Driven in
    a pseudo-terminal on a throwaway daemon with the fake `claude`: `/workflow 1 feature`,
    `>` into Ready, `space` (paused), `space` (goes on).
  - Gates (§9.3 step 3, §7.2's `waiting_gate`; ADR 17, proposed; `gates.rs`,
    `a_gate_is_a_step_you_approve`, `a_gate_is_asked_for_its_workflow_run_and_closes_with_it`,
    `a_gate_asks_in_forges_facts_only`, `a_gate_shows_in_waiting_in_forges_words`): a system
    step `action = "approve"` begins its attempt, asks you in Waiting (kind `gate`, in Forge's
    words: workflow, run, step, card, the commit its branch is at) and has the run wait
    (`waiting_gate`), in one transaction. Only your answer moves it: looks, `pause`, `resume`
    and `space` don't, and `run`, `mac` and `team` answers are refused. `once` passes the step
    and the run goes on; `deny` fails it and the run pauses ("you stopped it at `approve`"),
    and resuming asks again. Cancelling the run closes the ask (migration 34,
    `approvals.workflow_run_id`); an answer whose run no longer waits at that attempt is
    refused; a restarted forged finds the run waiting and the ask open. The card shows
    `◆ workflow run #3 asks you`. Each safeguard toggled. Driven in the TUI on a throwaway
    daemon: the gate in Waiting under `gate`, `y`, the run finished. Not yet: reviewer
    approving, and "if the card needs design" (ADR 17 leaves both to Onur).
  - The wording check, `glossary_lint` (§9.3 step 7; ADR 18, proposed; `wording_check.rs`,
    `forge_core::glossary`'s tests, `a_diff_is_read_up_to_the_most_asked_and_runs_no_program`):
    forged reads the `Avoid` column of the factory folder's `knowledge/GLOSSARY.md` (never the
    branch's) and the branch's `git diff` from its base, walled, with no diff or text-conversion
    program and at most 16 MB, and fails on an added line that uses an avoided word, whole and
    in any case, outside a `GLOSSARY.md`. It says `path:line`, the word and its term, at most
    50, never the line; the step's `on_fail` sends the work back. No glossary, or no `Avoid`
    column, passes and says so; a glossary forged can't read asks you. The check runs no
    command. Each safeguard toggled. A retried step now reads "what it found" from a check, as
    the wording check runs no command. forge-dev's own glossary has no `Avoid` column; adding
    one is Onur's, with domain-expert.
  - The regression proof, `regression_proof` (§16.3, Appendix B's heal-incident; ADR 20,
    proposed; `regression_proofs.rs`): the new test is every path the passed attempts of the
    steps it `needs` committed, of those the base and the head differ on, so a test written
    before a `retry:fix` still counts and a file a later step deleted doesn't. forged runs the
    step's `commands`, sandboxed as a `tests` check's, three times: on the base alone (they
    must pass, or the run asks you: a base that fails alone would prove any test), on the base
    with the new test's files as the head has them (they must exit with a code that isn't
    zero) and on the head (they must pass). The base runs put the worktree's files at the base
    with `git read-tree` and move no ref, so a forged stopped there finds the branch at the
    head and runs the same attempt again; the worktree is put back to the head after. No new
    test, a test that passes on the base, or one that fails on the head fails the step, saying
    which; a command that timed out, was stopped or couldn't start, no `commands` and no
    `needs` ask you. Each rule toggled. A long suite takes three times as long: `commands`
    should run the regression tests. What a process left by one run plants is taken out against
    the list Forge kept when it made the worktree, the same for all three runs. A check's
    commands share that list (`Sandbox::keeping`) as a bot's do; that alone isn't toggled, as
    each command's own list and the take-out after the last catch all but a plant landing in the
    moment between two commands, which no scenario can time.
  - A workflow run's worktree is swept a week after the run ends, never while it goes on or
    waits however old, and its branch stays; a folder no run knows of goes a week after it last
    changed (`a_workflow_runs_worktree_goes_a_week_after_the_run_ends`, each rule toggled; the
    run's end moved back in the store, with a restart, stands in for a test clock).
  - Not yet: a Workflows tab or screen (§10.4 gives Runs three tabs and no mockup shows one;
    under "Needs you"), and where a card goes as its workflow run opens a pull request or ends
    (§9.3 doesn't say; it stays where it is, as after a run).
- [ ] build-feature: product-owner intake → spec in `knowledge/briefs/` → cards in Ready →
  worktree → developer, qa, reviewer, wording check → PR with your merge; designer gate
- [ ] Usable when: "Customers want CSV export" becomes a spec and 3 cards; Ready produces a PR
  with tests while your checkout stays untouched; killing the daemon in step 3 resumes at step 3
  - Shown short of the pull request, with the fake model
    (`build_feature_goes_from_a_card_in_ready_to_its_pull_request`, run 5 times): a card moved
    into Ready runs developer, qa, a `tests` check, reviewer, a gate you pass and the wording
    check on its own branch, and stops at `pr`; forged stopped while qa's write waits on you
    starts again with that same attempt and run waiting, and begins no step again; your
    checkout's HEAD and files never change. Left, each waiting on Onur: the pull request
    (pushing, ADR 14), the spec in `knowledge/briefs/` and product-owner's cards in Ready
    (ADR 15, ADR 19), and the designer gate.
  - The spec in `knowledge/briefs/` as a proposal (ADR 19, proposed; `brief_proposals.rs`): with
    its own `propose_brief` rule, a bot proposes a brief by name and text; it waits in Waiting
    as the lines it adds, the run goes on, and you accept it (Forge makes the file, uncommitted,
    in folders it makes, never over a file or through a link), edit it first (`e`) or reject
    it. In one run from your message, product-owner proposes the brief and makes its card in
    Ready, which starts work while the brief waits. No bot has the rule yet: that's Onur's,
    with ADR 15.

## M6: First launch, setup, templates, retro (spec §13, §6.3, §5.4)

- [x] First launch interview and bot suggestions from the `starter` template
  - On `draft/m6`, as ADR 22 (proposed) says. Built: the `starter` template as files built
    into forge-core (`crates/forge-core/starter`, the nine bots of `docs/design/Launch.html`,
    none with an MCP rule, a secret, a command rule, `ready_card` or `propose_brief`);
    `starter.suggest`, which reads the factory's project (or the folder you're in, when none
    is linked) only once you say yes, and only a project's folder in a repository, within
    bounds (names and a few known files, never through a link, past 4 folders down, 5000
    names or a 256 KB file: `forge_core::launch`), and ticks each bot by Forge's own rules over
    what it found and the words of your answer, saying why when it doesn't; and `starter.add`,
    which writes the bots you pick as the factory's own, narrowed by `p` as a template's are,
    after a trial load, trusted as yours (`rpc/starter.rs`, scenarios in `starting.rs`).
    `forge factory init` writes no bots now; `--bots <ids>|all` adds them at once.
  - The TUI's form (`tui/first_launch.rs`, `view/first_launch.rs`, as `docs/design/Launch.html`
    draws it): it opens in `#all` when the factory has no bots, names the folder and asks
    before anything is read (`y`/`n`, which take keys only once seen), takes your answer,
    then lists the bots ticked or with why not; `space` ticks, `p` opens a bot's `bot.toml`
    in your editor and forged checks what you save (the reply changes only that bot's
    permissions and refusals, and only for what you last saved), `⏎` adds the ticked bots
    with their narrowings, held while one is checked or refused, and `esc` leaves with
    nothing added (not while forged writes). `/starter` opens it again; a bot the factory
    has is shown, never added. Like `/install`'s form it gives way while you type a command
    (`/install` a template instead, which closes it once the factory has bots), hides an ask
    card until it's gone, and in a terminal too short to settle takes no keys. Tests in
    `first_launch/tests.rs` and the footer fixtures; each refusal shown to fail without it.
    Driven by hand in a throwaway factory at 120x40, 90x26 and 90x12: read, answer, a
    widening refused, a narrowing taken and written, five bots added and `#retro`, and a
    template installed over the form.
- [x] domain-expert's glossary terms and ADRs as proposals (§8.1 "propose a glossary term",
  its own permission; §5.4), shown as a diff and applied only when you accept them
  - On `draft/m6`, as ADR 24 (proposed) says. `propose_glossary_term` and `propose_adr` are
    board actions of their own (`board = { propose_glossary_term = "ask" }`), never with no
    rule, and go the brief's way (`tools/knowledge.rs`: one proposal path for briefs, terms
    and decisions). A term is a row (`forge_core::glossary::entry`) written into the glossary
    as it is when you accept it, keeping the row's other cells; terms proposed together don't
    stale each other, and one of a term waits at a time. A decision is numbered when you
    accept it, one after the highest; one of its name is never made twice. You see the row as
    a diff of the glossary now, and a decision with the number it would get now; `e` edits a
    term's meaning or a decision's text. Each refusal toggled. Scenarios in
    `knowledge_proposals.rs`; the brief's pass unchanged.
- [x] Setup routines, one bot at a time, postponable
  - On `draft/m6`, as ADR 23 (proposed) says. A `[setup]`'s skill must be one of the bot's
    `context.skills` (load refuses it otherwise). Bots with a setup that `/install`,
    `starter.add` or `factory init --bots` add are recorded as waiting (store migration 35,
    `forge_store::setups`); nothing starts one by itself, not a reload or a restart.
    `setup.start` (`/setup <bot>`, `forge setup <bot>`; a session can't call it) starts the
    bot's setup run in its chat, `system` authorization, interactive, told to read its setup
    skill and interview you, refused while another bot's setup is open or its own run hasn't
    ended (`forged::setups`). The setup stays open across the runs your answers start in the
    bot's chat: each is told it again (`context::setup_again`) and offered `finish_setup`
    (`tools/setup.rs`), which closes it as done and offers the next, never starting it; only an
    interactive run in the bot's own chat that the setup or your message started is part of it
    (`setups::may_be_part`), and `finish_setup` anywhere else changes nothing. A setup run that
    fails or is cancelled leaves it open and says how to go on; `setup.later` (`/setup <bot>
    later`, `forge setup <bot> later`) puts it off. `setup.list` (`/setup`, `forge setup`) says
    where each is. The notes after adding bots name the setups waiting. Scenarios in
    `scenarios/setups.rs` (two at once, an ask holding one, cancel, put off, finished by its
    bot, `finish_setup` from another bot, another channel, a card's run or once put off,
    restart, a bot that left, one that left mid-setup), the store's, the loader's and
    `may_be_part`'s tests, the TUI's in `tui/setups.rs`; each refusal shown to fail without it.
    `starter.add` records waiting setups the same way (`setups::added`), but no test reaches it
    while no starter bot has a `[setup]`.
  - None of the starter's bots has a `[setup]` yet (ADR 23 says why): domain-expert's, qa's
    and ops's come with the boxes that give them what their setups need.
- [ ] Templates: `/install <url>` pinned to a commit, full preview, automations off, `forge.lock`
  - On `draft/m6`, as ADR 21 (proposed) says. Built: what a template may hold (the layout of
    §13.2, caps of 500 files, 1 MB a file, 16 MB in all, paths that are names), its
    `template.toml` (a newer Forge it requires is refused), `forge.lock`, and which URLs,
    refs and folders are taken (`template::source`)
    (`forge_core::template`, its tests). A factory loads each installed template from
    `templates/<name>/` (`config/load/templates.rs`): its bots, their skills from the
    template's own `skills/`, its channels and automations, each refused at load when its name
    is the factory's or another template's (with `<template>-<id>` suggested), as is a skill
    folder whose name another has, and a template's `#all`. A template's paths are ASCII names
    and no two differ only in case, which a Mac takes as one file. Its `bot.toml`s, `channels.toml` and automations are guarded. Its automations start
    off on every Mac (`Automation::first_switch`; the store keeps a switch only once you or
    forged switches it) and stay off however often one fails by hand; what you accept for its
    bot (a team rule, a skill change) and a change to its channel go in the template's files,
    and a new channel can't take its channel's name. Tested by `load::templates` (forge-core),
    the store's `one_first_off_stays_off_until_its_switched_on` and the scenarios in
    `scenarios/templates.rs`; each refusal and each place that reads the first switch was
    shown to fail without it.
  - forged reads a template's commit (`git/template.rs`): one on `https://` is fetched, one
    commit deep, into a new bare repository under Forge's data that's dropped once read, with
    a size limit checked as it grows (the fetch and all it started are stopped) and a time
    limit; one on this Mac is read where it is by a git walled to write nothing and read
    nothing of Forge's data (`walled::reading`), since fetching it would start the other end
    through a shell under that repository's own config. git gets no `HOME`, global or system
    config, no protocol but `https`, and fetches no object a repository lacks (a promisor's).
    A repository's `refs/replace` doesn't change what a commit names. Links, submodules, files
    that aren't text and what isn't a template's are refused before any file is read. Tested
    by `git::template` and the walled tests; each refusal and wall was shown to fail without
    it. Fetching from `https://` is tested with `file://` URLs, and by an ignored `live_` test
    against a public GitHub repository.
  - `template.preview`, `template.install` and `template.list` (`rpc/templates.rs`, protocol
    16): a preview reads the commit, then loads the factory as forged would with the template
    in it (a copy of what the loader reads, under Forge's data, with the template's guarded
    files as installing would trust them) and shows its bots, channels, skills, automations,
    MCP needs and every file in full, with why it can't be installed (a clash, installed
    already); nothing is written. Installing takes the commit in full and the preview's
    digest of every file, reads that commit again and refuses if anything differs, writes
    `templates/<name>/` at once (made beside it and moved in) and its entry in `forge.lock`,
    trusts its guarded files on this Mac and switches its automations off here, even under a
    name this Mac kept a switch for. A factory that doesn't load gets no template, nor one
    whose `templates/` leads out of it or whose `forge.lock` doesn't read; a template half
    there (its folder or its pin) counts as installed. A file that holds a secret, or text
    shaped like a key, is refused. A grant this Mac kept for a bot of the template's bot's id
    is shown with its permissions. The copy and the install write folder by folder, never
    through a link. Copies a stopped forged left are dropped at start. A bot's session can't
    call any of them. Tested by `scenarios/installing.rs` (a 15 MB template is shown whole),
    the sessions scenario and `rpc::templates`; each refusal was shown to fail without it.
    The ignored `live_` test fetched a public repository from GitHub once (2026-12-19).
  - [x] `forge template preview|install|list`: two steps, the preview's commit and digest in
    the command it prints; a refused template exits non-zero with no command. Every line of
    a file is printed after a gutter, so none passes for Forge's. forged refuses a file
    holding a control character, a bidirectional control or a character drawn as nothing
    (the tag characters among them). Tried by hand against a throwaway forged (preview,
    a wrong digest, install, list, installing again); unit tests for the text, the gutter
    and the paths; each refusal was shown to fail without it.
  - [x] `/install <url> [folder] [--at ref]` in the TUI: a form inline in the chat where an
    ask's card goes, showing the preview with each file by path, `v` every file in full
    (after the gutter), `⏎` installing that commit and digest and `esc` dropping it. Like a
    card, it isn't drawn over a draft and takes no key until it's been on screen 400 ms;
    `⏎` works only once the form was read to its end and nothing in it is refused. A reply
    for an earlier `/install`, or after `esc`, is dropped; a refused install leaves nothing
    armed. The new bots and channels show at once. Tested in `tui::install` (each refusal
    shown to fail without it) and the footer's "every hinted key acts" test, and driven
    with `scripts/drive_tui.py` against a throwaway forged: fetched, read, installed, and
    `#retro` and `retro-bot` in the sidebar. A card or the form settling now redraws the
    screen, so the footer names `⏎` once it works. The template's words in Forge's lines are
    one space apart and their wrapped rows hang a column in (tested at every width from 80
    to 160); forged says a path that isn't ASCII escaped (driven through the CLI and the TUI
    with an escape sequence and U+202E in a name). The form's rows are laid out once per
    width and `v`, so a 15 MB template's 311,000 rows scroll at once after `v` (the layout
    takes a few seconds in a debug build). One `/install` is answered at a time, each
    told apart by its number.
  - [x] `p` in `/install`'s form narrows a bot's permissions before installing (ADR 21): it
    opens the bot's `bot.toml` in your editor (with several bots, by number); forged takes
    what you save only if nothing but `[permissions]` differs and they let the bot do less
    as the rules decide (`forge_core::config::narrowed`), and refuses it with every way it
    widens. The form then shows the bot's permissions against the template's (`−`/`+`), to be
    read again; a refusal is said at the form's top and `p` opens what you wrote. Installing
    checks the narrowing again, writes your `bot.toml`, trusts those bytes, and keeps the
    template's hashes in `forge.lock`. The CLI doesn't narrow. Tested by `config::narrowing`
    (each widening refused, and every set of up to three rules from a pool decided no more
    loosely by the rule set than the template's, wherever the check takes it), the
    scenarios `a_bot_narrowed_before_installing_is_installed_narrowed` and
    `only_narrowing_is_taken_and_nothing_else`, and `tui::install`; driven with an editor
    script against a throwaway forged (a widening refused and said, then a narrowing shown
    `−`/`+`, read and installed). A narrowing the factory couldn't load the template with
    (a `never` for a server it lacks) is refused the same way, keeping the preview you read.
    What git says when a fetch or a command fails reaches you with what a screen wouldn't
    show as it is escaped, cut to 300 characters, since a server writes its `remote:` lines.
    A template's TOML files are checked for what their strings say once read, not only how
    they're written (`"\u202e"` is ASCII in the file), keys too, and under `[permissions]`
    no string holds a line break or a tab, which could start a line that reads as another
    rule (`template::check_toml`); a narrowed `bot.toml` is checked the same way.
  - Updating, as ADR 26 (proposed) says: `template.update` (`forge template update <name>
    [--at <ref>] [--take <file>]…`) sorts each of the template's files by three hashes (the
    lock's, your copy's, the new commit's): the template's change is taken, yours stays, and a
    file you both changed stays yours unless you take the template's by name; lines are never
    merged. It shows every file it writes or removes, a file you both changed with its text at
    the commit installed (or why that commit can't be read), the bots whose permissions change
    (`−`/`+`), the automations it switches off and the bots it adds with a setup; applying
    takes the commit and a digest of all that, your copy and the lock included. Refused: a
    template not installed, a commit naming another template, a file taken that you didn't
    both change, a guarded file waiting for your trust, a secret, a result the factory
    wouldn't load, a link or too many files in your copy, and an apply without the whole
    commit and its digest. Applying switches off what it adds or changes (an automation whose
    bot it rewrites too) first, then writes and removes files (and the folders it empties) and
    `forge.lock`, then trusts or forgets the guarded files; a copy that has the template's
    changes already is only pinned. Tested by `scenarios/updating.rs`, `template::update`'s
    tests and `templates::tests`; each refusal and step was shown to fail without its code.
  - Left: `/update` in the TUI (the CLI's only for now).
- [ ] retro-bot retros and proposals that open the right form
  - On `draft/m6`, as ADR 25 (proposed) says. Built: a retro is an automation on a card coming
    into Done (`once_per = "card"`, so once a card), whose `[action] channel` sends its run and
    what it tells to `#retro` (a channel the factory lacks, one its bot isn't in, or one for a
    workflow is refused at load, and so is `/remove-bot` of that bot there); the run is told
    it answers there and given the channel's instructions, and the listing says where. A card
    automation's run is given the card's story, its runs in Forge's words and its comments, a
    bot's fenced; a comment keeps its run's taint (schema 36; a bot's comment from before counts
    as tainted, its run unknown), and taints the run reading it
    (`automations/story.rs`). Tested by `scenarios/retros.rs`, the load test
    `a_bot_s_runs_answer_in_a_channel_it_is_in`,
    `a_bot_an_automation_answers_in_a_channel_stays_in_it`, the store's comment test and
    `story`'s tests; each refusal and each part was shown to fail without its code.
  - Left: the starter writing the retro automation (proposed off at first), a workflow
    finishing as a trigger (M4's box), and proposals: `/new-skill` and `/edit-bot` don't
    exist, retro-bot has no skills to propose a change to, and what a numbered proposal is and
    what inviting the bots concerned asks are open (ADR 25, Needs you).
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
  - Built (2026-12-19, `draft/m6`), the tool path: `survives_kill.rs`'s
    `chaos::killed_at_seeded_points_no_call_runs_twice` kills forged (SIGKILL) at points a seed
    picks while a bot makes eight calls, each leaving a mark, and some of them ask you (the test
    says yes). A kill can take a call before it reaches forged: the session then tells the model
    it was interrupted, and there's no step and no mark. Kills land just after calls are
    journaled, inside a call after its mark and before its result, or just after a yes; the
    gated seeds have each kind. Each time the run comes back (interrupted after a cut command,
    and resumed; or waiting on an ask, or going on by itself after a yes, and otherwise not)
    until it ends; then no mark is there twice, a call that finished left its mark once, a call
    a kill cut shows unknown and isn't run again, each kill inside a call left an unknown step,
    and no call was asked about twice. Four seeds in the gate; `chaos_soak` (ignored) runs 200
    more. It fails if forged runs a call it journaled again, forgets a yes after a restart,
    doesn't mark a cut step unknown, or lets a run that ran a command go on by itself (each
    tried). The soak found one bug, in the fake `claude`: it saved its session in place, so a
    kill while saving left an empty file `--resume` couldn't read (now written whole, then
    renamed, each process its own new file: two of its processes saved one session at once, so
    the `claude` a killed forged started can still be going when the next forged resumes its
    session; whether real Claude Code minds is under follow-ups).
  - The workflow path: `workflow_chaos::a_workflow_killed_at_seeded_points_does_each_step_once`
    runs four of the developer's steps on a branch, each meant to run a program that leaves a
    mark in the run's worktree (in about one seed in ten a step makes its neighbour's call too
    and the last makes none: a kill landed after a step's model had said it was done and before
    forged saw its run end, so forged resumed the session, as it should not knowing, and the
    shared script's next turn went to it; the model's requests show it, and the checks hold
    either way), and kills forged just after a call is journaled, inside a call, just as a
    step's run completes, or just as the branch takes a step's commit. Kills at a run's
    completion land before the branch has the step's work (in the gate and one soak, all 139:
    its files not yet committed, or staged for a commit not yet on the branch), and the gated
    seeds have one, and each kind of kill. After each restart a step's run cut in a command is
    interrupted and resumed. At the end each step had one attempt and a run of its own, no
    commit is on the branch twice, no mark twice, every finished call's mark is in its own
    step's commit, a call is unknown for each kill inside one, and the run said it was done
    once. It finds the run's worktree by its branch: by path it found the main checkout wherever
    the temporary folder's path goes through a link, as macOS's default does (card #30's bot saw
    that). Three seeds in the gate; `workflow_chaos_soak` (ignored) runs 100 more. It fails if
    forged runs a journaled call again, doesn't mark a cut call unknown, lets a step's run that
    ran a command go on by itself, goes on to the next step before the branch has a step's
    commit, or, after a kill as the branch took one, doesn't see it's there already (each
    tried). Leaving a step open when its run completed after that look's commits were written
    guards a race inside one forged (each look after a restart writes its commits afresh):
    turned off, the test still passes. `a_check_a_kill_cut_off_runs_again_as_the_same_attempt`
    kills forged while a check's command runs: the check runs again when forged starts, as the
    same attempt (it fails if a cut-off check starts a new attempt, or isn't run again, which it
    shows by timing out).
  - A kill doesn't stop the commands forged started: they go on after it, and the next forged
    doesn't reap them, though spec §14.1 says it reaps stale process groups at startup
    (follow-ups; not built). So a call forged marks unknown and doesn't run again still goes on:
    in the test a cut command's late write was left in the run's worktree after the run said it
    was done, and in a longer run it could go into a later step's commit. A cut-off check runs
    again while its first run's command is still going, in the same worktree;
    `a_killed_forgeds_check_command_is_stopped_when_forged_starts` (ignored) shows it and passes
    once reaping is built.
  - Left: reaping (above), and migration tests from every released schema (none is released yet;
    each migration has its own test in `forge-store/src/migrations.rs`).
- [ ] Signed and notarized release; `forge upgrade` / `forge rollback` (§22.1)
- [x] Simpler pages (ADR 27, accepted 2026-12-19; spec §17.1, §17.2): every screen shows the
  work in words and `v` (`/details` in the chat) shows the details, remembered per screen on
  this Mac; what you approve and what went wrong never fold; a Settings page (this Mac's
  display, the factory's settings forged reports, read only); the `git` tab hidden until Git is
  built. Built by forge-dev's bots from cards, each read and gated before it's taken.
  - Built (cards #38 to #44; 1a45a2b, d2b56fd, 0f43346, 3a3b1c4, 9f314dd, 666ec15, 9cc978c,
    e830096): each fold has a test that fails without it, and the 80×24 test draws every changed
    screen with details off and on. The last review found one thing that mustn't fold and did: a
    server's address, right where you type its token. It shows now. `scripts/tui_shots.sh`
    shoots the chat, board, card and runs both ways, and Settings.
    Card #46 (847ddb3) then took out a details switch that changed nothing (Waiting's: what waits
    on you never folds) and a line on Files about the Git screen that isn't there yet.
- [ ] Docs
  - The README says what `draft/m6` has (card #36, be33502): its Try-it steps run as written in
    a throwaway home with the fake `claude` (factory init, project link, `forge say` with
    `--bots all`), each command in its table matches `forge <command> --help`, and it says which
    parts rest on proposed ADRs.
  - A user guide in `docs/guide/` (card #48), for someone who has done the README's Try-it
    steps: bots (the factory's folder, `bot.toml`, `system.md`, skills, asking in a channel and
    a bot's chat, memories, models and budgets), asks (rules, the five answers, `never` and
    policies, factory-file trust, snapshots and `forge git restore`), the board and automations
    (cards and Ready, each trigger, switching them off and `pause-all`, workflows and their
    steps), connections (projects, GitHub, MCP servers, secrets, the browser) and trouble
    (`forge doctor`, the daemon, waiting, failed and interrupted runs, where data and logs are).
    It says what's built; what isn't (pull requests opened or merged, system steps other than
    `approve`, error sources, stopping a killed forged's commands) is a line each. Its examples
    are checked: every `toml` block loads as the factory file its first line names
    (`crates/forge-core/tests/guide.rs`), every `forge …` line of a `sh` block parses with the
    CLI's own clap definition (`every_forge_command_in_the_guide_parses` in
    `crates/forge/src/main.rs`).
  - Left: whether these are the docs 1.0 needs (yours to say); templates and setups have no
    page yet; the README again once M4 to M6 are merged.
  - Followed end to end on 2026-12-20 with the fake `claude`, in a throwaway home: its files
    and shell commands in order, a card's run, a commit and a card into Done starting bots, a
    workflow through its gate, a run cut off by `kill -9` and resumed. It left out what a new
    user trips on, now in it: `factory init` makes no Git repository, no automation starts until
    `forge.toml` names a host, a workflow's card needs a bot. It also found three faults in
    Forge. Fixed on card #58 (2a753c2): `forge approval list` hid interrupted runs, and a
    workflow start ignored its card's project. Fixed on card #60 (cbdd9fa): a run suspended
    before its session was saved failed on resume. Not walked: the TUI's keys and commands, GitHub, MCP servers and
    their sign-ins, the login item (`forge daemon install`), the browser, restoring a git
    snapshot, and the answers besides `once` (their own tests cover them).
- [ ] Every acceptance criterion in §20 checked, each with the test or demo that shows it
  - Where each stands (read on `draft/m6`, 2026-12-19; M4 to M6 unmerged). Met: 3 (one load
    reports every problem, a bad reload degrades the factory: `reports_every_problem_at_once`),
    6 (`an_ask_shows_in_place_with_its_five_answers`, `never_always_wins`), 7
    (`every_part_of_a_chain_must_be_allowed`, `refuses_shell_features`), 10 (M2), 11 (M3).
  - Partly: 1 (the plist is tested and a killed forged resumes, `survives_kill.rs`; nobody has
    watched launchd bring it back after a reboot, and there's no installer yet); 2 (first launch
    and setups are tested, `starting.rs`, `setups.rs`, but no starter bot has a `[setup]`); 4
    (`@bot` then `⏎` is, `a_mention_is_previewed_then_needs_a_second_enter`; a message without a
    mention reaching product-owner contradicts your 2026-12-15 call, see Needs you); 5 (every
    run has its authorization; a mention in backticks still asks, Needs you); 8 (a bot's file
    tools refuse the whole factory checkout, `refused_paths_change_nothing`, and its own changes
    go through proposals and trust; a command you allow in an interactive run isn't sandboxed
    and could write there, the accepted risk under Needs you); 9 (a cut-off call is reported,
    not repeated, `a_call_cut_off_by_a_crash_is_reported_not_repeated`; an unknown outcome is
    shown on the Runs screen, even among steps that don't fit,
    `an_unknown_outcome_is_shown_among_steps_that_dont_fit`, and by `forge run show`,
    `show_names_each_step_whose_outcome_is_unknown`, both from a `RunDetail` built by hand; and
    `forge run show`'s text (`forge::runs::shown`) from runs a crash left, card #37: after a
    restart it names the cut step in §7.4's words and the way on,
    `a_call_cut_off_by_a_crash_is_reported_not_repeated`, and after each real `kill -9` inside a
    command, `survives_kill::chaos::killed_at_seeded_points_no_call_runs_twice`; the Runs
    screen's line is still only drawn from one built by hand; the chaos tests above are GA's,
    and a command a kill cut goes on, as nothing reaps it, spec §14.1); 12 (once per event, the
    host only, catch-up and the breaker:
    `review_on_commit_posts_once_for_each_commit_even_after_a_restart`,
    `a_mac_that_slept_catches_up_once`, `an_automation_that_keeps_failing_switches_itself_off`;
    two Forge homes on one Mac both count as its host, Needs you, and nothing trips the breaker
    of an automation that starts a workflow); 13 (build-feature reaches its `pr` step; pushing
    waits on ADR 14); 15 (a retro after Done, ADR 25; no finished workflow trigger, no proposal
    forms); 16 (a run's memory, note, card, comment, ask and a pinned file leave the factory's
    folder and its commits as they were, all of it in the data folder,
    `nothing_kept_at_runtime_is_written_in_the_factorys_folder`; a clone, with no data folder,
    loads in a second home with the same bots, channels and skills,
    `a_clone_of_the_factory_runs_the_same_bots_channels_and_skills`, card #30; and with the
    factory a folder in its project, as forge-dev is, a workflow an automation starts leaves
    only its branch in the project,
    `a_workflow_an_automation_starts_leaves_a_factory_in_its_project_as_committed`, card #35;
    secrets: `redaction.rs`, `secrets.rs`, but a value a bot writes to a `.env` can probe
    another, Needs you, and how a command line is shown hides by whole words, above); 17 (the
    footer's keys act; `every_mode_fits_80_by_24_and_draws_no_color_when_color_is_off` draws
    every screen, form, ask and the palette at 80×24, in color and under `NO_COLOR`, with no
    panic, no cell with a color under `NO_COLOR`, and a footer that starts with how to move and
    shows only keys valid there, in order; what a screen holds at 24 rows is compared with the
    same app 400 rows tall, details off and on, for those and 14 fuller fixtures, card #47:
    `at_80_by_24_no_screen_hides_something_without_saying_so` lets a row only the tall one
    has be said (`12 more`, `· pgdn`, `⋯`) or reached with a movement key the footer shows,
    and lists what's hidden unsaid today, failing once an entry no longer holds: the chat's
    older rows, settings' text above a secret being set, Waiting's heading under 30 rows, and
    the empty chat's
    hint under first launch; a `more` line covers its whole pane, and no count is checked;
    the width check catches only a character wider than counted, the buffer being 80 wide; at
    80 columns the footer drops keys from its end, `esc` on most lists and asks, card #32 on
    forge-dev); 18 (forge-dev's bots ship cards, each read and gated before it's taken;
    nothing has gone through build-feature, which needs M5 merged and ADR 14, and nothing can
    auto-merge yet).
  - Not met: 14 (no Sentry source, incidents, heal-incident, auto-merge or auto-revert: M7, M8).

## Nice to have, after 1.0

Ideas to come back to. Not part of 1.0, not designed, and nothing here is decided.

- **Community plugins and a marketplace** (Onur, 2026-12-16; to discuss). Someone makes a set
  for a domain or a kind of business, and downloading it sets up the workspace in Forge, ready
  to work.
  - *What a plugin could hold:* bots, channels, instructions, files, MCP servers and other
    integrations, and perhaps pages.
  - *A second kind* changes Forge itself: themes, settings, fun extras, and existing behavior.
  - *Start simple.* Perhaps only bots, channels and instructions, with no pages.
  - *Already planned:* templates (§13.2, M6) bundle bots, skills, channels, automations and MCP
    needs, installed with `/install` after a full preview, and the spec's v2 list has a template
    registry (§2). So the first version may be templates plus a place to find them.
  - *To settle:* whether a plugin and a template are one thing, whether pages belong in it, and
    how far a plugin by a stranger may change what Forge does, since it must never loosen
    what bots may do.

- **An insights page** (Onur, 2026-12-16): the tokens spent, and other metrics. The spec has a
  `usage.summary` call for it (§14) but no page. *To settle:* which numbers, and over what time
  (per bot, run, day).
- **An iOS app** (Onur, 2026-12-16), rather than notifications to a phone alone: hear that a bot
  needs you, and chat with the bots from it. A bigger job, not now. *To settle:* how a phone
  reaches a daemon that today listens only on this Mac.

## Follow-ups found along the way

- A connection Forge has just accepted can reach a program it starts (2026-12-20): macOS marks it
  close-on-exec in a second call, and a program started in between keeps a copy. Shown with a
  probe: 54 of 6,000 programs got one while connections came as fast as they could, 0 of 6,000
  with a lock around accepting and starting. Rare in real use. It's the likely cause of the one
  time `browser::proxy::tests::only_a_socks5_connect_of_a_name_or_an_address_is_taken` waited 5 s
  for a hang-up, in `check.sh`'s first run on `main` (then 25 passes alone and 15 with its
  neighbours). The fix is ADR 34 (proposed, under "Needs you"), as it changes the command runner.

- `browser::a_clean_answer_leaves_the_askers_browser_open` failed once (2026-12-20, card #57) and
  then passed 1,078 times; its cause isn't known. Since b43b061 a wait that runs out lists the
  events that came instead, which will show where it stopped. Since card #63 (4939e00) a call to
  Chrome ends at its time and names the call that got no reply.

- A proposal accepted and rejected at once (2026-12-19): writing a skill, a rule for the team or
  a brief checks again, under the factory-file lock, that the approval still waits
  (`factory_edit::pending`), so a reject that wins the lock leaves nothing written for an
  accept already past `approval.resolve`'s own check. The tests that accept and reject at once
  (`proposals.rs`, `brief_proposals.rs`) check that the file is as the winner says, but don't
  reliably hit that window: taken out, the check isn't missed by them. For a brief it's now
  tested deterministically (`factory_edit/tests.rs` calls `make_brief` on an answered
  approval); `rewrite_skill` and the team's rules have no such test yet.

- A browser that closed wasn't known at once (2026-12-18): the CDP reader failed the waiting
  calls before `listen` set `gone`, so a command could keep a dead browser and the next one
  waited its whole tool time (10 minutes) for a reply. Seen as a flaky
  `a_browser_that_ends_in_a_command_still_tells_what_it_reached` (its "to start again" line;
  what the page reached was still reported, so taint was never lost). Fixed in b60ebd6.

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
  Runs screens have their own keys); a mention of a bot that isn't in the channel isn't marked
  on the confirm line (done, d8f451d and the cards after it: the line names every bot it starts
  and marks one not in the channel, at any width); there's no `forge channel create` for the
  CLI (done, ca9e31d); the board's §6.4 commands (`/new-card`, `/move`, `/assign`) aren't
  commands yet (done, card #27: they run from the chat through the board's own requests and
  say forged's answer there). From its review (not blocking): `rpc/channels.rs` and `rpc/chat.rs`
  each turn a `ChannelToml` into a `ChannelInfo` (done, card #25: both call
  `rpc::channels::info`, which gives a shared channel no default bot, §6.2); `read_channels`
  and `check_channels` belong in `config/channels.rs` (done, card #24); `submit`'s `/` branch
  is reachable only around the palette (fold it in, with a test that a command is never
  posted); `channel_made` asks for the channel list that `channel.created` brings anyway (done,
  card #28: `factory.loaded` alone asks); the ELOOP check copies `workspace.rs`'s; the new
  `channels.toml` gets the default mode, not the old file's.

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
- Replay provider and `forge run replay <run>` (spec §12, §18).
- Blob store for large outputs, with a tool to page through them; today the model sees the
  first and last 16 KB and the rest of a long read or command output isn't kept (spec §7.4).
- Share one provider per name across runs so the rate-limit gate is shared (spec §12).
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
- From the M1 reviews, structure: `runs/agent.rs` (900 lines) should move the permission gate
  to `runs/gate.rs`; `rpc/methods.rs` and `tui/view.rs` should be split (ask cards to
  `view/card.rs`); `asks::answered()` returns a tuple that wants a struct; one card model in
  the client instead of one per ask kind; a `KeyGate` type for the card's settle time; the
  file memory as an enum; the scenario helpers `read`, `trust_ask`, `FACTORY_RELOAD` and
  `APPROVAL_LIST` calls are repeated across files, and so are a few small helpers in forged.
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
- A project's `.env` value could uncover a kept secret (fixed 2026-12-19, found on
  `feat/bot-search-edit`): values were hidden one after another, longest first, so a `.env`
  value a bot wrote, made of the text before a kept secret plus its first letter, was hidden
  first and left the rest of the secret in clear. Hiding where each value is in the text as it
  is (5be082f) closed that but left a yes or no: with a right guess what stood before the
  secret was hidden too, with a wrong one it wasn't, so a bot could still learn the secret a
  letter at a time. Now (`Redactor::redact`, `words`) a found value's place is hidden only if
  it misses every place of a kept value, a private key or a key-shaped token, or covers each
  one it touches whole, so what's shown is the same whatever a bot guessed. How a command line
  is shown (`command::shown`, `Redactor::across`) still hides whole words by every value, found
  ones too: a line holding a secret the bot didn't type (one you edited in at an ask) isn't
  covered by this. Before, a found
  value could also cut a key-shaped token so the rest no longer had the shape and was shown;
  the token's place is now found in the text as it is.
  `a_found_value_overlapping_a_secret_tells_nothing_of_it` checks both sides of a secret, a
  key-shaped token and a command's words, each shown to fail without its part. Left from the
  same finding: the work is the number of values times the text (a `.env` of thousands of
  values is slow), only the top `.env` files are read, and a found value can still probe
  another found value (under Needs you).
- A snapshot's ref is saved before the command runs but its row only when the step finishes;
  after a crash in between, the ref is in the repo but `forge git snapshots` doesn't list it.
- Factory-file trust (`trust::Commits::of`) treats the last commit as trusted again once the
  project that could reach the factory's repository is unlinked; it should stay asked about
  for changes made while it was linked (M1 re-review).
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
  many at once could be stopped and resumed instead (the fallback path exists). A run whose
  `claude` never started is resumed with `--resume`, which then fails; resume only once a
  session started. `waiting: provider` is lost on a restart (the run is interrupted, for you
  to resume); it could go on by itself. An answer handed to a held session that dies before
  taking it goes on in a new session (`Ended::Again`), untested because it's a race; an
  answer in the microseconds before `close()` asks the same budget question again. A session
  that dies while a call runs fails the run, where it could be interrupted and resumed.
  `forge run replay` and a replay of recorded runs through the fake `claude` aren't built yet
  (spec §18).
- From the fourth M1 review, sessions: answers reach a run two ways (the `Answers` states with
  `deliver`, and `go_on` with `Ended::Again`); one inbox per run (spec §14.1) and one function
  that gives results either as replies or in the resume note would replace both. `Held` and
  `Seen` want a `LiveSession`; `Agent` has about 20 public fields across three files.
  `runs/claude.rs` mixes the protected launch code with stream parsing; split it (launch,
  events, process) so a parser change doesn't touch protected code. `Session` should own its
  `mcp.json`. `server.rs` keeps a connection's state as `hello` and `session`; a `Peer` enum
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
  changed since" in the run detail (`RunDetail`), message context like `· to product-owner`,
  and verbs for tools besides run, read, write and delete.
- From dogfooding (forge-dev's board, cards #2–#6, in `/Users/onur/git/forge-dogfood`): bots
  have no search tool, so every grep asks you (8 times in one run); no edit tool, so a bot
  rewrites whole files and twice truncated one; budgets count cached input, so a 400k run
  budget lasts about 15 tool calls (card #1's run reached 1.6M with 18k tokens of output; see
  "Needs you"); an answer can't allow a pattern of commands. (`forge factory init` pointing to
  `forge chat` is fixed in 384b807.) Also: plain reads (`ls`, `pwd`, `readlink`) ask (see "Needs you"). (A card
  line's empty field, `developer · · run #1`, is fixed in 0301892, and a card list that long
  titles pushed out of line in 7f3ea68.) The full log is `DOGFOOD-LOG.md` there.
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
  words (display only, like the log). (`tui/app.rs` is split: its tests are in
  `tui/app/tests.rs`, fb8aaab.)
- Streamed replies (review 10 of 03d78ca/05b01f5 found the text matching unfixable): pieces and
  stored messages carry a reply number (e4c2155–5e38c11), and a reply whose start or middle
  didn't stream is printed whole (06ea609). Review 11 (of fb8aaab..2788050) found one blocker,
  a piece that arrives after its run stopped reopening its stream, fixed in 8ceb6ba; its
  suggestions are in be904ec. Left: with a daemon from before reply numbers a reply's late
  pieces show again; each piece cleans the whole reply so far again (a resumable `clean` would
  fix it); a piece's trailing whitespace shows only with the next piece; `session_ended()` in
  `runs/session.rs` has no test that fails without it; the rule for which events touch
  replies is checked in both `tui/app.rs` and `render.rs`.
- From the newcomer trial (`/Users/onur/git/forge-dogfood/newcomer/LOG.md`; real Claude Code,
  someone who has never seen a software factory asks for a bakery website): they got a working
  page in 11 runs and 87k tokens, but only with three rescues from outside what Forge showed.
  Fixed: `project link` took the factory's own folder as the project, so every file tool
  refused (6e1f278); a bot with no project didn't know it had no tools and didn't know its
  teammates, so the developer pasted a whole website into chat and product-owner promised
  that "the builders" would get in touch (e13becc); `factory init` didn't say what a factory
  is or what comes next (384b807); `forge say` hid permission asks, since it stopped at
  `run.waiting`, just before forged stores the ask's notice (2788050); with no factory the TUI
  repeated an error five times and said "forged down" (26ba9a4); `factory init .` in a folder
  of code locked bots out of it (04d8cb6). A second trial from an empty home
  (`newcomer2/LOG.md`) went from first launch to a reviewed working site with no rescues in 5
  runs and 85k tokens; `approval resolve` now prints the run it lets go on (79c17e3). Open: a
  command ask can be a one-liner a newcomer can't judge (only its reason helps); product-owner
  can only write a brief in chat until M5 gives it the board; plain reads (`ls`, `pwd`) and the
  first `list_files` each ask.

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
  - S8 (open, see the M3 section): a tainted run's ask for a command given secrets names the
    grants read when its drive started. A grant added while the ask waits, then a restart,
    then your "once" may give a secret the ask didn't name: the reviewer traced it through
    `prepare` (runs.rs) and the `(Ask, Approved)` arm (runs/agent/gate.rs), and
    `asks::an_ask_outlives_a_restart_and_a_cancel_closes_it` shows an answer after a restart
    runs the call. Settle it with a scenario; if it gives the secret, close the ask and ask
    again when the names re-derived aren't among the ones it showed.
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
- **Decided 2026-12-18 (ADR 11, option a):** Forge guarantees its own git in a sandboxed run,
  by running it walled (`platform/sandbox/walled.rs`); the plant scan is best-effort for
  yours. Open (ADR 11 lists them): forged's git at a project's own path isn't walled; a
  `*_AUTOSTASH` a bot writes in `.git` makes a restore's checkout store that stash entry;
  after `brew upgrade git` walled git fails until forged restarts. The wall's re-reads were
  clean at `833c09f`; worktree removal, rewritten after the re-reads of `3eeff73` and
  `1503569` found it could be led to delete a folder outside, was re-read clean at `84e9908`
  and, with its limits on time, memory and open files, at `fe97919` (its one should-fix, a
  removal's time starting before its turn, is in since). The code-quality review's must-fixes are open: the git
  rules built twice (`Sandbox::keep_git`, `walled::keep_git`), the wall carried as text in
  the env (a caller that forgets it runs unwalled), four checks of what git reads as a
  repository (they differ only in characters APFS doesn't ignore: `.g\u200cit` is no
  `.git` to it or to git), and the plant scan on the async runtime. Known limits, each
  failing closed: a tracked file named `head` (any case) stops a restore partway, as it
  stops a sandboxed bot; a repository in the `reftable` format gets no snapshot or restore;
  a worktree whose folder something else deleted, or whose project is itself a linked
  worktree, leaves its record in `.git/worktrees`;
  the wall's tests with a fake `git` live under `target/` and fail in a checkout under a
  temporary folder. Not tested: a project outside the temporary folders (the reviewer's
  sandbox couldn't make one). Hardening left for later, each closing one of the
  three ways past the scan (ADR 11): bots' commands as a macOS user of their own, so forged
  stops every process of a run before it scans and when the run ends (closes a process left
  running); refusing sandboxed runs where the folder holds a `HEAD` outside `.git` (closes a
  folder that already holds one); moving out new links that lead outside the folder, dangling
  ones too (closes a link to a repository made in a temporary folder).
- **A test's fake `git` refused, the real one runs** (`github::fetch` tests): a fake `git` in a
  folder under `target/` is refused when the checkout itself is in a temporary folder
  (`git::absolute_path`), and the tests then run the real `git`, which fetches from github.com
  with the test's made-up token, and fail. Found running the gate in a worktree under
  `/private/tmp`. The tests should refuse to go on when the fake isn't the `git` that runs.
- **The M4 review (2026-12-19)**, four reviewers on `git diff main...draft/m4-3` at `8282f9b`.
  Fixed, each with a test toggled: a sandboxed command could rename a folder above Forge's
  data, a linked project or its own (`da23802`); refusals without a test, of launchd jobs, the
  wall's network, a pipe named `HEAD` and each kind of setting `STEERS` keeps the token from
  (`88c4329`); a commit's `Forge-Run` trailer, anyone's to write, decided the own-bot skip,
  `skip_if_author` and a run's parent (`aab55a1`, which reverts `8282f9b`); a card a run made
  started its automation as a new root, past the depth cap (`e359550`); reviews missed of the
  same commit, of a pull request known before, or given out of GitHub's numbering, and a change
  in the same second as a look (`82f8ac7`, migration 29); a default branch with a C1 control
  printed raw (`049338d`); a fast-forwarded branch never counted as moved (`aab55a1`); a switch
  on a Mac that isn't the host set its catch-up point (`497527e`); an automated run's ask kept
  on this Mac (`5ea23c3`); a worktree left unwritable never removed, and one half made reused
  (`844e85b`); the notifier a batch a look behind (`9b7c035`); the automations tab: a late
  answer for another, "may" wrong for one in a project, "recent" off screen at 80x24, times cut,
  refusals said only in the chat (`31a0738`, `c161787`, `8d6fe5e`); `FiredRun` (`847b90a`).
  A re-read of those fixes found no blocker; fixed from it: the temporary folder itself could
  move, to another (`e9480e2`); a read-only folder 16 deep kept a worktree for good
  (`3c8900e`); the tab said a run watching every project might edit (`df32d83`); the notifier
  read the whole log in one read (`b3f7add`). Two fixes had no test that failed without them
  (remaking a half-made snapshot, the notifier catching up): `b3f7add` adds both, and the card
  chain's test now checks the depth (`f45d553`). A re-read of `8576362..f45d553` found no
  blocker; fixed from it: a bot taking the names Forge moves deep folders up under stopped a
  removal (`764c5b4`); the folders that must stay were denied having their times set (`touch
  .`, a `tar` with `./`), now only moving, removing, remaking or remoding (`0582edb`); a failed
  listing stayed above a good one (`2546a23`). A third re-read (`f45d553..db8e651`) found one
  blocker: `0582edb`'s narrowing let `setattrlist` through, which is checked only as
  `file-write*`, so a command could lock a folder above a project and then write in it; those
  folders are denied every write again, so `touch .` and a `tar` with `./` fail in a sandboxed
  run's folder (`b4fa3e8`), and a project that can't be read refuses the sandbox (`ca8d10e`).
  Also fixed from it: one nonce a listing for the names deep folders move up under
  (`c6c6bc9`); a failed listing cleared by a key (`6f3b5bf`). Left, from before this branch:
  `(deny file-write-flags file-write-acl)` doesn't stop `setattrlist` setting an ACL
  (`ATTR_CMN_EXTENDED_SECURITY`) on a folder a command may write: a deny ACL there leaves the
  scan unable to read it (it stops the folder, failing closed) and the worktree unremovable,
  as `to_empty` fixes the mode, not ACLs. Clear ACLs where `to_empty` fixes the mode, and say
  so in `planted.rs`'s header, which claims no command can set one. By the same premise,
  `setattrlist` with `ATTR_CMN_FLAGS` likely sets `uchg` past `(deny file-write-flags …)`
  (not tried): an immutable planted file fails its removal and its move out (closed, but it
  stalls the clean-up); clear flags with the ACLs. A fourth re-read (`db8e651..6f3b5bf`)
  found no blocker; fixed from it: what you did on the tab took the place of why it can't be
  listed, and a failed read of one automation's history was said as the list's
  (`AutomationsTab::unlisted`, the history's error under "recent"); the unreadable-project
  test wasn't kept to macOS. Two of its fixes had no test that failed without them (`430f0da`).
  Found while building M5 (`37cfbb4`): a linked project that is part of a larger repository,
  or whose `.git` names a git folder elsewhere, kept only its own folder from a sandboxed
  command; the rest of the repository was safe only by lying outside every folder the sandbox
  writes. In a temporary folder (`/tmp`, your `TMPDIR`) it wasn't: a command wrote a hook into
  the repository's `.git/hooks`, which your next git there runs, and moved its branches, from
  a worktree Forge made of it. The sandbox now keeps each linked project's whole repository,
  and the one a run's worktree names.
  The gate is clean at `37cfbb4` (1401 tests). Nits left from all four: a test of `beneath` claims a
  link's own mode is changed without following it, which only a race reaches; the long-log
  notifier test shows catching up in one look, not that only asks are read; the launchd,
  wall-network and long-log tests wait a fixed time.
  Not fixed:
  - *Who made a commit:* nothing in Forge records which run made a commit or a push, so commit
    and pull-request events have no author: the own-bot skip and `skip_if_author` don't hold
    for them (`skip_if_author` for pull requests is partial), and a chain of them is bounded
    only because an automated run may not commit or push. A bot pushing through an MCP tool
    is outside that bound. Forge writing `Forge-Run`/`Forge-Bot` itself, or keeping what each
    run's commands made, is M5's, where workflows commit and push.
  - *The ask still offers "always on this Mac"* to an automated run (it's refused when given):
    a `Keep` that leaves one answer out is a protocol change.
  - *Engine:* both daily budgets count only tokens spent, so many events at once start many runs
    (count what runs under way may still use); a `run_finished` automation on its own bot can
    never fire but loads; a look that ends during a drain may start runs; an automated run at
    depth 3 can't ask a question, which it isn't told.
    Code: `Look` is both a look's findings and the context for starting runs; event keys are
    strings parsed back for display, event kinds and fields read by string; the engine and the
    notifier each consume the log their own way.
  - *GitHub:* an answer over 8 MiB (pages of 100 pull requests with long bodies) fails every
    look of that repository for good; its looks run inside the automations' tick, and a rate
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
  - *TUI:* the switch state and a fired run's status are words in colour, no glyph; `/automate`'s
    completion reloads only with the tab open;
    `forge::automations::{near, day}` repeat `view/text.rs`; the switch notes are written twice
    (`cmd/automations.rs`, `tui/calls.rs`); `keys/runs.rs` steps back by `step(2)`, true of
    three tabs only; `MIN_PROTOCOL_VERSION` went to 15 for additions alone.
- The plant scan reads the whole run folder after each pipeline, `node_modules` and `target`
  included: on a large worktree that is a cost per command, unmeasured. The quarantine folder
  in Forge's data is never emptied. A folder stopped for a plant is unlocked only by deleting the
  file Forge names; no command or TUI page says it yet. Seatbelt matched `.git` names in any case
  on this Mac even without the rules' own case classes, so the tests don't show those are needed.
- A run suspended just as its first Claude Code session starts failed after the restart instead
  of going on (seen on 2026-12-20, following the guide with the fake `claude`). Fixed on card #60
  (cbdd9fa): the first event Forge reads from a session journals it (`runs.session`, schema 37);
  a run with none starts a new session with its first message, under an id of its own. Not shown
  with the real Claude Code: if it sends its first event before it saves the session, a stop
  in between still fails as before. M7's migration 37 (incidents) becomes 38 when M6 is merged
  into it.

## Needs you

- **What you asked for on the call, 2026-12-20** (the pages; accept, change or refuse each ADR on
  its own). The call was written down by speech recognition, so check that each says what you
  meant. Nothing below is built or in the spec until you say so.
  - *Built already, from ADR 27:* one line for a bot's tool calls in place of the list, with
    what failed still named; run numbers off the board and the chat; details kept behind `v`
    (`/details` in the chat); a Settings page that keeps your choices (cards #38 to #44).
  - **ADR 28, the client only:** text drawn as Markdown in the chat, cards and files; `o` opens
    a file in your own app; search on the board and a label picker. *Recommended:* yes; the
    bots can build it from cards as soon as you say so. The chat's messages are
    done, since you asked for those on 2026-12-20 (cards #51 to #54).
  - **ADR 29, the board is the bots':** you ask a bot for changes, and archive. It turns around
    §10.1 (only you move cards) and touches §7.5 (moving a card to Ready is your OK to start a
    run), so it keeps starting work yours. *Recommended:* yes, with Done staying yours at first.
  - **ADR 30, files:** what a file is for and which bots are given it, and a folder in
    `knowledge/` as a group of its own. It needs a `forge-proto` change. *Recommended:* yes,
    with the folder alone deciding the group.
    A project's `PRODUCT.md` and `DESIGN.md` listed there too, skills on the bot's own page: you
    agreed to that split on 2026-12-20, so only the rest of the ADR is still to say yes to.
  - **ADR 31, automations:** in the header in place of runs; shown on their channel; one switch
    that makes an automation wait for your OK. A bot as the one who approves is left out, since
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
  2026-12-20 in the dogfood; say whether I build the fix). ADR 34's lock covers what forged
  opens, not what it inherits. `forge` starts forged (`spawn_detached` in
  `crates/forge/src/launch.rs`) with every descriptor the client holds that isn't close-on-exec,
  and nothing in forged closes or marks them, so each command a bot runs gets them too. In the
  dogfood the TUI, running in the Claude app's terminal, started forged again after a restart;
  that terminal's shell holds a pipe as fd 11, so every bot command had it, and forged's
  `descriptors` test failed inside run #103 (all 800 programs saw `/dev/fd/11`). It passes in
  `check.sh`. A forged that launchd starts as a login item most likely gets none, so this is a
  forged that `forge` starts: with `FORGE_NO_LAUNCHD`, or the next `forge` after
  `forge daemon stop`. The fix changes how forged starts and so what bots' commands get
  (§22.2): forged marks every descriptor above 2 close-on-exec before anything else, and `forge`
  starts it with 0–2 only; a test starts forged with an extra pipe and shows a bot's command
  doesn't get it.

- **Settings, redesigned on card #73 and built on card #71** (spec §17; say yes or reword).
  You asked for `⏎` in place of `space`, a page you can understand, and one layout. Designer's
  sketch: `⏎` acts on every row you can pick and the footer says what it does (`space` and `s`
  still work); a row Settings can't change (a project, the factory's files, a server that needs
  nothing) can't be picked, and its section says where it's changed; every section opens with
  one plain sentence; one left edge and one value column; the sidebar's width is set with `⏎`
  and `←`/`→`. Proposed spec words:
  - §17.2, settings: "…each with where to change it: projects and which is the default,
    automations on this Mac, MCP servers and secrets. `⏎` acts on the selected line and the
    footer says how; a line Settings can't change can't be selected, and its part says where
    it's changed."
  - §17.1: after "You can drag the line between the sidebar and the chat with the mouse", add
    "or set it on Settings with `⏎` and `←`/`→`".
  - §17.3's table: "toggle, pin, pause | `space` (`⏎` on Settings)".
  Left out, each a card of its own if you want it: showing `forge.toml` or a bot's `bot.toml`
  in Forge (card #72, needs a new forged request). Changing the default project from Forge: you
  said yes (2026-12-20), card #74, on Settings and as `forge project default <id>`.

- **product-owner is now `lead`** (your call, 2026-12-20; nothing to decide): the starter's
  bot, forge-dev's own, the spec (§2, §3, §9.3, §10.1, §15, §20), the tests, scripts and design
  notes. Its job is unchanged: briefs and cards. A factory made before keeps its
  `product-owner` until its folder and the names in `forge.toml` and `channels.toml` are
  renamed; its past chat and memory stay under the old name. The entries below and the log
  above keep the old name, as they were written.

- **Card #60 against the real Claude Code** (one short run, on your subscription): whether it
  sends its first event before or after it saves a session. Forge now resumes a session once it
  heard from it and starts afresh otherwise; if the real one says something before it saves, a
  stop in that gap still fails as before. Only the fake `claude` has been tried. *Recommended:*
  try it with the next live test you allow.

- **Merge M4** (`draft/m4-3`, `git merge --squash`; never auto-merged: it changes the sandbox
  and the git safety net). The gate is clean (see "The M4 review" for the commit), and the review's fixes
  are in (see "The M4 review" under follow-ups). With it, say whether what M4 leaves goes where
  its boxes propose: knowing which run made a commit (so its own bot's commits and
  `skip_if_author` are skipped) and one worktree per workflow run to M5; `error_source` events
  to M7.

- **ADR 13: which run moved a ref is observed, not read from trailers** (M5, `draft/m5`;
  accept, or say what to change). It changes the git safety net. Three things in it are yours
  to say: a bot with `sandbox = "never"` in a workflow can leave a process that moves a ref
  after forged looks, which then starts a chain as a new root (*recommended*: workflow steps
  always sandboxed); a push of a commit to a URL rather than a named remote isn't seen, so a
  pull request it updates has no cause (*recommended*: leave it, or refuse bots' pushes to a
  URL); and a commit of yours made while an interactive bot's command runs in your checkout
  is taken for that run's, so that bot's own automations skip it (*recommended*: keep it, it
  errs toward fewer runs; the other way is to pause looks while such a command runs).

- **ADR 14: forged commits a workflow step's work; the step's bot doesn't** (M5, `draft/m5`;
  accept, or say what to change). A step's bot can't commit in its worktree, since the sandbox
  keeps your repository whole (`37cfbb4`); forged's walled git commits what changed when the
  step ends (probed: it switches, adds and commits on `forge/<workflow>-<n>` in a worktree it
  made). The other ways were letting the bot's sandbox write your repository, or a clone per
  workflow run. It also asks for the GitHub token for forged's `git push` of a workflow's
  branch, handed over as for its fetches (ADR 10's answer covered fetching only).

- **ADR 16: an automation that starts a workflow** (M5, `draft/m5`; accept, or say what to
  change). §9.1 says only that an automation may start a workflow; the ADR decides which
  trigger gives which workflow input, that a workflow action takes no `instruction`, what
  steps are told, that a workflow's own work doesn't start it again, and that it tells in
  `#all`. Two things to say beside it:
  - Its breaker: §9.1 switches an automation off after 5 failures in a row, but a workflow run
    doesn't fail, it pauses for you (§9.2), so nothing trips it. Say whether a paused workflow
    run counts (*recommended*: yes, once it has waited a day) or not (as built; `daily_tokens`
    and the depth cap still hold it).
  - A pull request's code: an automation on `pull_request` can't start a workflow with a
    `tests` or `regression_proof` check (refused at load), as the check would run anyone's
    code unasked where the sandbox reads your files and reaches the network. Say if a pull
    request from the repository itself (not a fork) may, or if such a check should ask you
    first.
  - A workflow automation `on = "card"` starts from any card made, a bot's Backlog card too, so
    a bot can start a workflow run without your request (a shell-started product-owner did, in
    `a_tainted_card_taints_each_step_of_the_workflow_it_starts`). §9.1 allows it, as you trust
    the file; it's the one way besides ADR 15's that a bot's card starts work. Say if it should
    start only from your cards (`skip_if_author` names bots one by one today).
- **ADR 19: a bot's brief is a proposal you accept** (M5, `draft/m5`; accept, or say what to
  change). §9.3 step 1 has product-owner write the spec in `knowledge/briefs/`, but bots can't
  write the factory (spec §8.6), and a brief isn't a skill. Built as the ADR proposes: a
  `propose_brief` tool offered only by its own `[permissions.board]` rule (no rule is never),
  a new file only, written on your accept, uncommitted. Once you accept, say if the default
  team's product-owner gets `propose_brief = "ask"` (no bot has it now, forge-dev's included),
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
  which URLs and credentials a fetch may use, what keeps a template's automations off on a
  teammate's Mac, or what installing trusts. Proposed: `https` and local URLs only and never a
  credential (a private template is installed from your clone); a bare fetch of one commit
  read without a checkout; only §13.2's layout, with size caps and no secrets; names kept and
  clashes refused, so Appendix B's internal `<template>/<bot>` ids aren't built (a `/` in an id
  would reach every place a bot's name is a folder, a branch or a mention); installing trusts
  what it writes on this Mac; and a template's automations start off on every Mac. A local
  repository is read in place, walled, not fetched, and its path on your Mac is what
  `forge.lock` records (in a file the team shares). A template whose bot names an MCP server
  the factory lacks is refused, as any bot's rule for one is. Built so far: loading installed
  templates, reading a template's commit, `template.preview`/`template.install` and
  `forge template` and `/install` with `p` (see M6). `p` takes only a narrowing, as ADR 21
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

- **§20's fourth criterion says a message without a mention in `#all` reaches product-owner**,
  which your 2026-12-15 call (channels work like Slack: no mention, no answer) and §6.1 undo;
  the code follows your call (`at_all_asks_every_bot_in_the_channel_and_no_mention_asks_none`).
  Say how criterion 4 should read.

- **The spec still has a default bot leaving a channel** (§6.1's `/remove-bot`: "when its
  default bot leaves, the first one left becomes the default"), while §4.3 says an old
  `default_bot` answers nothing and §6.2 that only the bots you mention answer in a shared
  channel, as the code does (no shared channel has a default bot). Found by forge-dev's reviewer
  on #25. Say whether that clause goes; Forge's bots don't edit the spec.

- **A mention inside backticks is still a mention** (spec §6.2 says a bot's `@you` puts its
  message in Waiting and its `@bot` asks you to start that bot; it says nothing of code). On
  forge-dev a developer's report quoted the composer, ``In #reviews with `@developer @qa`:``,
  and Forge asked you to start qa (approval 40, denied). Say whether a name in backticks or a
  code block should start nothing; that's a spec change, not a card.

- **ADR 26: a template update keeps your changes, file by file** (M6, `draft/m6`; accept, or
  say what to change). Appendix B says only that updating "shows a three-way diff (locked
  base, your copy, upstream) as a proposal". Proposed: each file is taken whole from the
  template where only it changed, kept where only you did, and kept where you both did unless
  you take the template's by name; lines are never merged, as a `[permissions]` merged from two
  would be rules nobody wrote. "As a proposal" is read as a preview you apply, as installing
  is, not a row in Asks; an automation the update adds or changes ends switched off. Say if a
  proposal should wait in Asks instead, or if lines should merge where they can.

- **ADR 25: a retro is an automation on a card coming into Done** (M6, `draft/m6`; accept, or
  say what to change). §5.4 doesn't say how a retro starts or what retro-bot reads. Proposed:
  the automation matcher starts it (once a card), `[action] channel` sends it to `#retro`,
  and a card automation's run is given the card's runs and comments. Three things are yours:
  whether adding retro-bot from the starter writes that automation, off at first (each card
  done would be a Claude run); what a retro's numbered proposal is and which forms it opens,
  as `/new-skill` and `/edit-bot` don't exist yet; and what "invites the bots concerned"
  should ask.

- **ADR 24: a bot's glossary term or decision is a proposal you accept** (M6, `draft/m6`;
  accept, or say what to change). The spec doesn't fix `GLOSSARY.md`'s format or how a
  decision gets its number. Proposed: a term is a row of the first table with a Term column,
  written into the glossary as it is when you accept it; a decision is numbered when you
  accept it; each by its own board rule, which only the starter's domain-expert has. Unlike
  ADR 19, which kept product-owner's `propose_brief` back until you accept it, domain-expert
  has both rules (`ask`) already, as spec §5 gives it "propose to `knowledge/`": each proposal
  still waits for you. Say if it should wait for the ADR too.

- **ADR 23: a bot's setup starts only when you start it** (M6, `draft/m6`; accept, or say
  what to change). §6.3 doesn't say what "added" is, whether a setup starts by itself, how
  the bot asks you or where "once" is kept. Proposed: nothing starts one; bots added through
  Forge wait, and `/setup <bot>` starts each, one at a time, as a `system` run in its chat
  that may do no more than a chat run, kept per Mac. You chose on 2026-12-19 that a setup
  spans its runs until the bot says it's done: it's built so (`finish_setup`, the setup
  told again to the runs your answers start in its chat, `/setup <bot> later`).

- **ADR 22: first launch suggests starter bots from what the repo holds** (M6, `draft/m6`;
  accept, or say what to change). §13.1 doesn't say who reads your answer and the repo, where
  the bots you add go, what `factory init` writes now, or which folder is "the repo".
  Proposed: Forge's own rules, not a model's (no run starts and nothing is spent before you
  have a team; a model-run interview can replace them later); the factory's linked project
  is the repo, else the folder `forge` runs in, read only with your yes and within bounds;
  the bots go to the factory's own `bots/`, not `forge.lock`; `factory init` writes none and
  takes `--bots`. What the starter grants is yours to check, above all: **developer edits
  files and commits on its own branch without asking** (it asks before pushing and before
  every command); product-owner makes cards without asking but asks before editing files;
  designer and qa ask before editing files and committing; reviewer, domain-expert and
  architect ask before editing files and never commit; ops and retro-bot only read. No
  starter bot has a command rule, so each asks before any command until you add one.
  Also proposed: the TUI's form gives way to `/install` (a template installed closes it)
  and `/starter` opens it again; forged asks only about a folder it would read (else it
  says why and doesn't ask), and reads only the folder your yes was to, so a project linked
  after it isn't read on it.

- **ADR 15: product-owner's cards in Ready** (M5, `draft/m5`; accept, or say what to change).
  §9.3 lets product-owner make cards directly in Ready from your request, but names no rule
  for it. Built as the ADR proposes: a `ready_card` rule of its own and a `create_ready_card`
  tool, refused by forged unless a message you typed started the run, nothing came between
  and it read nothing untrusted. Once you accept, the default team's product-owner gets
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

- **Two Forge homes on one Mac both count as its automation host** (§9.1; say which): the
  host is named by the Mac's `LocalHostName`, so a development daemon (`FORGE_HOME`) and yours,
  or the separate homes of the dogfooding trial, both fire a factory's automations if the same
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
  - *Your `!` output in a bot's chat* is external too (what a program printed is a log, whoever
    ran it), and that bot sees it at once: its runs there are tainted while the output is in
    the 30 messages they read, so none of their asks can be answered with a rule. The other
    way is to count your own shell output as `you`. Say which.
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
  - *A run given a `!` memory is tainted* (it has read what an untrusted run wrote). The
    spec doesn't say; the other way is to leave `!` memories out of what runs start with
    until you edit or delete them.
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
- **Mentions in card comments** (spec §6.2, §10.1, §14.2; accept or say otherwise): the spec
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
  - *Made by runs and brought in are empty.* The store keeps such files and the screen groups
    them, but nothing makes one: the spec's RPC is `artifact list, get, pin`, with no tool for
    a run to keep a report or a design (the designer's mocks, "kept in Files › designs", M5)
    and no upload (mail is M4). Say how a run keeps a file (a tool, or the workflow engine
    keeping a step's outputs) and whether you upload files (`artifact.add`, `forge file add`).
  - *The code link has nowhere to go.* §10.2's "code (a link to today's changes in Git)" needs
    the Git screen (§10.3), which no item in this list builds; Files says so. Say which
    milestone builds it (it fits M4, with worktrees and native GitHub).
  - *The glossary is shown as text*: the spec doesn't fix `GLOSSARY.md`'s format, so the
    mockup's term list, and adding and editing terms (`a`, `e`), wait for the domain-expert's
    glossary proposals (M6).
  - *What's knowledge*: `knowledge/GLOSSARY.md`, `knowledge/adr/*.md` and the files directly in
    `knowledge/briefs/`; a link is left out. A file's pin goes when it's renamed (a new file).
  - *Beyond Appendix A*: `artifacts.kind` also takes `glossary` and `decision` (Appendix A lists
    brief, design, report, attachment, image, log), and `origin_type` is factory, run, mail or
    upload. Who made a factory file reads its last commit's `Forge-Run` trailer as a run number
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
  run, in the card's project, and the card moves to In progress (from Backlog, Ready or Review). Refused (the bot still
  answers, and a notice says why): a done card, a card whose run still goes, a card waiting for
  another, a project not linked here. A `#62` a bot writes or a command prints starts nothing.
  Each card lists the messages that name it. A channel's name already can't be digits only.
  `PlannedRun` gained `card` (added with a default, so no protocol bump). Accept, or say
  otherwise: should naming a card also work for a card with no bot, or assign the bot you ask?
- **Channels work like Slack** (spec §3, §4.1, §4.3, §6.1, §6.2; your call on
  2026-12-15): a message without an @mention starts nothing in a shared channel; every bot in it
  reads it, and only the bots you mention answer. `@all` asks every bot in the channel, so no
  bot id or handle may be `all`. Forge writes no `default_bot` any more; an old one (in
  `channels.toml`, or `[chat]` in `forge.toml`) is still checked when the factory loads but
  answers nothing, which keeps the tests of those checks. Drop the old keys and their checks
  instead? `ChannelInfo.default_bot` is now set only for bot chats (no protocol change).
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
  - *Mouse capture is on by default.* It's what lets you drag the sidebar's edge and scroll
    with the wheel, but a plain drag no longer selects text in most terminals: hold `option`
    (iTerm2, Terminal.app) or `shift`, or `/mouse` gives the mouse back until you run it
    again. Say if you'd rather have it off by default, or remembered between sessions (the
    dragged width and `/mouse` last only while the TUI is open).
  - *`!` completion reads your shell's history file* (`$HISTFILE`, else `~/.zsh_history` or
    `~/.bash_history`; the last 512 KiB, once, kept in memory). It can hold secrets: lines
    show only in the list above the composer when what you typed starts one, never go to
    forged or a bot, and `FORGE_SHELL_HISTORY=` (empty) turns it off. zsh's own programmable
    completions aren't used: they'd need your rc files sourced.
  - *The sidebar shows no `idle`* and a status's glyph is the avatar's shape (`✢◆ developer`
    over `asking you`, not `◆ asking you`): spec §17.2 listed the glyphs with the words.
  - *`^c stop run` is in the footer only while a run here can be stopped*, and the Runs
    screen's detail no longer repeats it.
  - *Cards in chat (`#62`).* `#` completes channels and cards, a `#62` the board has is a
    link (by forge-core's `card_spans`, the rule forged reads cards by), and a click opens it. The chat has no message cursor, so "Enter on
    a message" is built as: `⏎` on a draft that is only a card's number opens the card
    instead of sending it. Say if you'd rather have a cursor over messages. The TUI now
    loads the board on connecting (it used to wait for your first visit) to know the cards.
  - *`@all` is offered by `@` completion* in channels.
- **Channel instructions and `channel.update`** (spec §4.3, §6.1, §6.4; protocol, additive):
  see [design/channels.md](design/channels.md), which also lists the decisions for what
  isn't built (inbox, tool limit per channel, rituals).
- **The concept, distilled** ([docs/design/concept.md](design/concept.md)): two designers' merged
  answer to "how do channels, cards, workflow runs and the bots fit together, and how do bots
  talk to each other". Five nouns (card, channel, bot, run, Waiting), workflows as a card's
  route, three ways bots talk (question, send-back, Waiting), and five ranked spec changes.
  Decide: the direction as a whole; send-back only to the stops a workflow file declares; cut
  `bot.note` for card comments; no bot passes a gate.
- **`@you` and your handle** (you said build it; ff4483a and the commit after it; it changes
  the protocol and what a bot's session may call, so review it before any merge): spec §6.2's new paragraph; protocol 6 (`mention` asks, `me.get`,
  `me.set`, `MeInfo`, `MeSetParams`, `MentionAsk`), so an older client can't connect.
  There's no desktop notification yet (none of Waiting has one; §8.4's is unbuilt), and the
  TUI doesn't ask for your handle at first launch (§13.1 doesn't have it ask; say if it
  should); `forge me <handle>` sets it.
- **`channels.toml` waits for your trust now** (you said guard it; ae8aa96 and the commit
  after it; trust code, never auto-merged). Review the behaviour:
  an edit, a new file or a deletion made outside Forge waits for you, and the version in
  force stays; `/new-channel` writes as you and asks nothing, but refuses while a change
  waits (`/asks`) or after you refused one (put the version in force back); a factory from
  before asks once about a `channels.toml` that isn't its last commit's, its custom channels
  hidden and `/new-channel` refused ("isn't trusted yet") until you answer; deleting a bot that a channel names leaves the factory unusable
  until you answer both asks (the bot's and `channels.toml`'s). Spec §6.1 and §8.6 say so.
- **Spec sentences added with custom channels** (8641ecd..1da7fc8); accept or reword: who is
  in a channel and that a bot asked in a channel it isn't in reads only that message (§6.2);
  what `/new-channel` refuses and that it writes `channels.toml` uncommitted (§6.1); the
  palette lists only commands this version runs (§6.4). Protocol, additive: `channel.create`
  with `ChannelCreateParams { factory, name, bots }`, answering a `ChannelInfo`.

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
- **Do budgets count cached input?** Claude Code reports input, cache writes and cache reads;
  a run's `tokens_in` adds all three, so budgets and `daily_tokens` count re-read context,
  which is most of a long run (card #1: 1.59M in, 18k out). The spec's data model keeps
  `tokens_cached` apart from `tokens_in` but doesn't say which a budget counts. Suggestion:
  keep cache reads in `tokens_cached` and count input, cache writes and output against
  budgets, showing cached tokens beside them. It changes `runs/claude.rs` (§22.2), so it waits
  for you.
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
    `write_file`.
  - When a linked project can reach the factory's repository (the same repository, a worktree
    of it, or one folder inside the other, as `forge-dev` in this repo), the last commit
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
- **The `│` before a bot's words** (§17.2; say yes or reword): the chat draws a bot's bold, code and
  lists now, so a bot could write a line that looks like your name or an approval. Every row of a
  bot's message therefore starts with a muted `│`, with color and without. Designer asks whether the
  spec should say so, at the end of §17.2's chat item: "Every row of a bot's message starts with a
  muted `│` in the marks' columns, with color and without, and nothing of Forge's or yours has one
  there, so a bot's words never pass for either. In a bot's message Markdown is drawn, a link always
  with its address; what isn't drawn stays as written, and an ask is never read for markup."
  (Without color an ask's box has a `│` there too: it holds the command, the folder and the reason.)
  *Recommended:* yes; card #54 has drawn the rest of Markdown, so the sentence is true now.
- **ADR 33, where a mention counts** (§6.2; say yes, or change it): a mention in bold
  (`**@you, …**`) doesn't count today, and one in a code block does. On 2026-12-20 designer asked you
  something in bold and it never reached Waiting, while `@qa` in its sample text asked for a run.
  *Recommended:* yes: code never mentions anyone, and bold doesn't hide a mention.
- **What the spec says of `/new-card`, `/move` and `/assign`** (§6.4; say yes or reword): the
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
  2026-12-19 (see "A project's `.env` value could uncover a kept secret"). Ways out: hide only
  `.env` values from files no bot run has written, hide them by their name's shape instead, or
  accept it.
- **`forge-core` depends on `url` now** (9617782; accept or say otherwise): parsing only, no
  network, so one parser (`forge_core::address::keeps_secrets`) decides where a credential
  may be sent, for the config load, the MCP client and the sign-in page alike. The house
  style (`forge-dev/skills/forge-rust-style`) lists forge-core's dependencies as serde,
  thiserror, toml and uuid and calls adding one a design change; say yes and the list gains
  `url`.
- (M3) a remote MCP server with OAuth to test against (bots' browser is Forge's own, ADR 7).
- (M4, M5) a GitHub repository and token for PRs and checks.
- (M7) a Sentry project and a staging environment for the drill.
- (GA) an Apple Developer ID for signing and notarization.
