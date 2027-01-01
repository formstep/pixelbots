# 27. Every page shows the work, and folds the machinery behind one key

Archive note (card #255): the terminal drawings named below are preserved at commit `5316268a`.
Read one with `git show 5316268a:docs/design/terminal-after-review-screens.md`. The decision's text is unchanged.

Date: 2026-12-19 · Status: accepted (Onur, 2026-12-19, "do recommended": Settings reads only
what the daemon reports, the insights page stays after 1.0, the `git` tab hides until Git is
built)

Since 2026-12-26 (card #179) one switch holds for every page, in place of one per page:
[terminal-after-review-screens.md](../../../docs/design/terminal-after-review-screens.md#one-switch-for-details).

Changed on 2026-12-30 by [ADR 63](0063-only-a-runs-steps-fold.md): only what a run did step by step folds, in a
chat and on an open card. Every other page has one level, so the table below no longer holds. What never folds
stays as it is here.

## Context

Onur, 2026-12-19: Forge shouldn't feel complicated. A person should get an overview of what
the bots are doing (bots, the board, files, automations, channels) and step in where Forge asks
them to approve something. Tool calls, issues and other technical detail should be there when
asked for and out of the way otherwise. He also asked for a settings page, to switch things
and make them your own.

What the TUI does today (read on `draft/m6`):

- Nothing can be folded. Under every bot message the chat lists each tool call the run made
  (`run      cargo test`, `read     src/lib.rs`; `view/chat.rs`, from the design canvas,
  8fb343b), and `· run #N` heads every bot message. Spec §17.4 promises that long output folds
  with `⏎ expand`, and that isn't built: a `!` command's output shows in full in the chat, so
  a `cargo test` fills the screen, and `⏎` there sends what you typed.
- Run, workflow and step numbers, config ids, paths, event types and token counts are on
  the pages a person reads to follow the work: the board's card states (`● run #152`), card
  detail (`version`, the activity list), Runs (step kinds, `in ~/code/shop · tokens …`), the
  log tab (raw event types), automations (`defined in automations/X.toml`, the `may` sentence,
  guards, the `host` hint), Files (paths), Memory (ids, `used 3×`, tags).
- No page holds settings. They live in `forge.toml` and `bot.toml` (shared, in git),
  `local.toml` (this Mac, changed only by asks, `space` on an automation and
  `forge project link`), environment variables, and `/mouse`. Secrets has its own page.
- The `git` tab only says Git isn't in this version yet.
- Tokens show only on one run's detail; nothing adds them up (`usage.summary` in spec §14 isn't
  built). An insights page is under "Nice to have, after 1.0" in PROGRESS.

## Decision

**One rule for every page: it shows the work in words, and `v` shows the details.**

- **The overview is the default.** Each page says what is happening in words a person reads at
  a glance: who is working on what, what's done, what failed, what waits on you.
- **`v` shows or hides the details on every page**, the same key everywhere. Spec §17.3 gave
  `v` to "view diff or source"; it now means "view the details", diffs and source among them
  (today only `/install` uses `v`, with this meaning: show every file in full). In the chat, where keys
  type into the input line, `/details` does it. Whether details show is remembered per page,
  on this Mac, and set in Settings.
- **Some things never fold.** What you're asked to approve stays whole on its card: the
  command, the folder, the secrets it's given, `as you`, a warning that the run read outside
  content, and the diff of a file that controls bots. Marks that something went wrong stay too:
  `failed`, `outcome unknown`, `tainted`, `interrupted`. A fold always leaves one line that
  names them, so you know what to check without opening the details: `12 steps · step 3
  failed · step 7 outcome unknown`, as `forge run show` names each step whose outcome is
  unknown.

What moves behind `v`, page by page:

| Page | Stays in view | Behind `v` |
|---|---|---|
| Chat | Messages; one line under a bot's message, `· 5 steps`, with `· 1 failed` when one did; `starts developer · ⏎ start · esc edit`; a `!` command, how it ended, and the last 10 lines of what it printed under `⋯ N lines above` | Each tool call; `· run #N`; the model and channel note in the confirm line; a `!` command's whole output (this is §17.4's fold, with `v` or `/details` in place of `⏎ expand`) |
| Sidebar | Bots' statuses in words: `working`, `queued`, `asking you` | `run #N` |
| Approval card, Waiting | All of it (the rule's floor) | Nothing new |
| Board | Cards with their state in words: `● working`, `asks you`, `waits for #61`, `assign a bot to start it` | Run and workflow run numbers; the model in the confirm line |
| Card | Column, assignee, priority, labels, due, blocked by, description, comments, the newest activity line | `version`; the whole activity list |
| Runs | Everything: runs by day, who, how each ended, from where; a run's error; resume or discard; `12 steps · step 3 failed · step 7 outcome unknown`; the steps one by one; folder, tokens; the taint explanation; the log tab | Nothing: Onur, 2026-12-20, "there is no reason to hide details on this page" |
| Automations | Name, bot, on/off, when it runs next or last, what it does, its recent runs | Its file, the `may` sentence, guards, the `host` hint |
| Files | Collections, titles, who made each and when, the text | Paths; `not committed yet` |
| Memory | Each memory's text, newest first; the taint mark | Ids, the run, `used N×`, tags |
| Header | `chat board files runs`, `◆ N waiting`, factory and project | The `git` tab, until Git is built |

**A Settings page** (`/settings`, a header tab), in two parts:

- **This Mac's display:** details on or off for each page, colors, the mouse, the sidebar's
  width. The TUI keeps them in a file of its own, not in forged's `local.toml`, which holds
  grants and trust records. `NO_COLOR` in the environment still wins over the colors setting.
- **The factory's settings, read only, each with where to change it.** Those the daemon
  already gives the TUI: projects and their folders (`project.list`), automations on this Mac
  (`automation.list`, switched with `space` as today), MCP servers (`mcp.servers`) and
  secrets (`secret.list`; today's Secrets page moves here). The rest has no call to read it:
  the default model and budgets (`forge.toml`), each bot's model and permissions (`bot.toml`;
  `bot.list` gives neither) and GitHub connections. Showing those needs a new `forge-proto`
  call, which is code that only Onur changes (spec §22.2), so they wait for his word; until
  then the page names the file to open.

Changing the factory's settings from the page isn't in this proposal: a change to what bots
may do goes through the trust and approval code (spec §8.6, §22.2), and would be a diff you
accept, as a bot's proposal is. That can come later.

## Consequences

- The TUI gets simpler without losing anything: the details are one key away, and what
  you approve and what went wrong never hide.
- The ask tests for criterion 6 pass unchanged: an approval card never folds. For criterion
  9, a test shows the folded Runs line naming each step whose outcome is unknown; the Runs
  screen tests that check step lines one by one turn details on.
- The rule, the folds and Settings' display part are client code (`crates/forge/src/tui/`),
  not code that decides what bots may do, so forge-dev's bots can build them from cards. The
  read-only rows without a call wait for a `forge-proto` change. `app.rs` is at 949 lines: the details state goes in
  a module of its own.
- Spec §17 says the rule, `v`'s new meaning, the Settings page and the hidden `git` tab.
- Not decided here: the insights page (tokens and other metrics). It stays under "after 1.0"
  unless Onur moves it. A first version could add up the tokens each run already reports, per
  bot and per day, in the client; the spec's `usage.summary` needs a protocol call and a store
  table.
