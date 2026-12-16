# Glossary

Forge's shared vocabulary. Maintained by domain-expert; every entry here was accepted by a person.
The spec (docs/spec.md §3) is where these terms were first defined.

| Term | Meaning | In code |
|---|---|---|
| Factory | A Git folder with bot definitions, skills, knowledge, channels, automations and workflows. One daemon serves many. | `forge_core::config::Factory` |
| Project | A codebase a factory works on, mapped to a local path on each Mac. | `local.toml` `[projects]`, `forged::local` |
| Bot | A configured AI worker: id, name, model, instructions, skills, knowledge, permissions. | `bots/<id>/bot.toml`, `config::Bot` |
| Channel | A shared conversation. `#all` always exists. Defined in the factory's `channels.toml` (`/new-channel` appends one); its messages stay on your Mac. | `channels` table, `config::ChannelToml`, `channel.create` |
| Member (of a channel) | A bot in a channel: listed in its `members`, or any bot when none are listed; a bot chat's only member is its bot. Members read the channel's messages; a bot asked there that isn't one reads only the message that asked it (spec §6.2). | `Factory::is_member`, `runs::conversation` |
| Default bot | In a bot chat, its bot: it answers what you write there without an @mention. A shared channel has none: only the bots you @mention answer (spec §6.2); an old `default_bot` key is checked and answers nothing. | `Factory::default_bot_for` |
| Command palette | What `/` shows in the TUI's composer: the slash commands that work today, grouped as spec §6.4 lists them, narrowed as you type; Enter runs the picked one. Only your typing reaches it. | `forge::tui::commands::COMMANDS`, `tui::keys::palette` |
| Bot chat | A one-to-one conversation with a bot, the channel `@<bot-id>`. | `chat::bot_chat` |
| Handle | Your name for bots to mention, beside `@you`: a slug kept on this Mac (`forge me <handle>`), never in a factory, so each teammate has their own. It can't be `you`, `forge` or a bot's id (spec §6.2). | `forged::me`, `me.get`, `me.set` |
| Mention (of you) | A bot writing `@you` or your handle: what it said goes to Waiting, once per run, and starts nothing; answering marks it seen or dismisses it. | `ApprovalKind::Mention`, `forged::me::mentioned` |
| @all | What you write in a channel to ask every bot in it at once: one run each, confirmed like any mention. Written by a bot it starts nothing. No bot id or handle may be `all` (spec §6.2). | `forge_core::chat::EVERYONE` |
| Run | One execution of one bot for one request. | `runs` table, `RunStatus` |
| Step | One saved unit inside a run: a model call (one message of the run's session) or a tool call. | `run_steps` table, `StepKind` |
| Reply number | A bot's reply's place in its run: 0 for the first, one more for each next, a whitespace-only reply (never stored) included. A run driven again numbers on from its last stored reply, so a stored reply's number is never given again. Every streamed piece of a reply (`run.delta`) and its stored message carry it, so clients tell replies apart without reading their text. | `RunDelta::reply`, `MessageInfo::reply`, `forged::runs::replies` |
| Session | A run's Claude Code process (ADR 6): it runs the model on your subscription, with Forge's tools only, in an empty folder of the run's own. After a stop it's resumed (`claude --resume`) with a note saying what became of its calls. | `forged::runs::{claude, session}` |
| Bridge | `forged mcp`, the MCP server Claude Code starts for a session: it passes the session's tool calls to forged with the session's token. | `forged::bridge` |
| Session token | The secret that lets one session's bridge call that run's tools and nothing else. It ends with the session. | `forged::sessions` |
| Held call | A session's tool call that waits for your answer (an ask or a budget). The run gives its slot back meanwhile, and the model gets the call's result once you answer. | `runs::session` |
| Workspace | The folder a run's tools work in: your checkout for interactive runs. Paths are checked where the kernel says the open file is. | `forged::workspace::Workspace` |
| Stale-write check | A write or delete is refused if the file changed since the bot last read or wrote it; the bot reads it again and redoes its change. | `file_changes` table, `tools::FileMemory` |
| Outcome unknown | A step that had started when forged died. A tool call left this way is never run again by itself; the model is told to check. | `StepStatus::Unknown`, `runs::agent` |
| Rule | One permission: a command (exact words or a prefix ending in `…`), a file action or a board action, with a mode `always`, `ask` or `never`. | `forge_core::permissions::{CommandRule, FileRule, BoardRule}` |
| Team rule | A rule in a bot's `bot.toml`, shared through Git. | `RuleSource::Bot` |
| Personal grant | A rule you gave a bot on this Mac only, kept in `local.toml`, never shared. | `local.toml` `[grants]`, `permissions::Grant` |
| Run grant | A rule given for one run only. | `run_grants` table |
| Policy | A factory-wide ceiling in `policies/<name>.toml`: it can only cap (`ask` or `never`), never allow. | `config::PolicyToml` |
| Rules in force | Everything that decides a bot's call in a run: team rules, personal grants, run grants and policies. A `never` anywhere wins; a policy's `ask` caps an allow; otherwise any `always` allows; the rest asks. | `permissions::RuleSet`, `forged::permits` |
| Git safety net | What keeps a bot's git from hurting you (spec §8.6): forms that change git's configuration or run other programs are refused, hooks are off unless the bot has `hooks = "always"`, git settings are forced through the environment, and a snapshot is saved before every destructive command. | `forge_core::git`, `forged::git` |
| Snapshot (git) | A commit of the whole worktree, untracked files included, saved under `refs/forge/snapshots/` before a destructive git command, with `HEAD` and any ref the command could lose as parents. `forge git restore <n>` or `/git restore <n>` puts it back, after saving what is there as another snapshot. Not the same as a config snapshot. | `git_snapshots`, `forged::git::Snapshot` |
| Log (Runs screen) | The `log` tab of the Runs screen: every event in the factory's event log, newest at the bottom, searchable with `f` (spec §10.4). Tool calls appear as `tool.called` events with a redacted summary. | `event.query`, `forge::tui::log` |
| Factory-file trust | The files that decide what bots may do (`forge.toml`, `bot.toml`s, policies, automations, workflows, MCP servers) apply only in a trusted version: the one found at the factory's first load, one matching its last commit, or one you confirmed (spec §8.6). Any other change keeps the trusted version in force and raises a trust ask. | `forged::trust`, `forge_core::config::guarded` |
| Trust ask | An approval (kind `trust`, in `#all`) about one changed factory file: `once` applies exactly the version it was raised for, `deny` keeps the version in force and that change isn't asked about again. | `forged::rpc::approvals::trust` |
| Run budget | The limits a run works within (spec §7.3): tokens, tool calls, time spent running (waiting for you doesn't count) and a timeout per tool call. From `forge.toml` `[budgets]` (`run_tokens`, `run_tool_calls`, `run_wall_time`, `tool_timeout`), overridable in a bot's `bot.toml` `[budgets]` (`tokens`, `tool_calls`, `wall_time`, `tool_timeout`). A run that reaches one waits (`waiting: budget`) with a budget ask: `once` goes on with one more allotment of what ran out, `deny` stops it. Tokens stop the next model turn, tool calls the next call, time both. | `forge_core::budget`, `forged::runs::budgets` |
| Shell record | A command you ran with `!` in the TUI and what it printed, stored in the channel as a message of kind `shell` (spec §6.5). In a bot's chat the bot sees it and reacts; elsewhere it's hidden from bots until you share it (`s`). | `shell.record`, `message.share`, `forge::tui::shell` |
| Visibility | Who may read a message: `all` (the channel's member bots too) or `humans` (hidden from bots, e.g. unshared shell output) (spec §6.2). | `messages.visibility` |
| Redaction | Removing secrets from what a bot or a person sees (spec §16.2): values forged holds (secrets it read, secret-named environment variables, the project's `.env` files) and key-shaped tokens become `[redacted]`. Applied to tool results before anything else sees them, and to asks, notices and decision records. | `forge_core::redact`, `forged::redaction` |
| Permission ask | A run asking you for a call its rules don't allow: the exact parsed command or file action, the bot's reason, and the rule `always` would keep. The run waits (`waiting: permission`) until you answer; it survives a restart. | `approvals` (kind `permission`), `forged::asks` |
| Answer | Your reply to a permission ask: once (this call only) · this run (a run grant) · always on this Mac (a personal grant) · share with the team (a proposal to `bot.toml`, and this run meanwhile) · deny. You may edit the command first; the edit is checked again and a `never` still refuses it. | `GrantScope`, `asks::Resolution` |
| Approval notice | Forge's message in chat about an approval: the ask, posted where it arose, or your answer to it. Its text says everything (for the CLI and bots); beside it the message carries which approval it asks or answers, and what an ask asks in a line, so the TUI never reads the words. | `approval::Notice`, `messages.approval`, `forge_proto::ApprovalNotice` |
| Permission decision | The record of how one call was decided (allow, deny or ask) and by which rule or answer. | `permission_decisions`, event `permission.decided` |
| Authorization | The one recorded reason a run was allowed to start. | `authz::Authorization` |
| Interrupted | A run that was running when forged died; waits for you to resume or discard it. | `RunStatus::Interrupted` |
| Suspended | A run stopped at a step boundary by a clean shutdown; resumes by itself. | `RunStatus::Suspended` |
| Config snapshot | The effective configuration a run started with, stored by content hash. | `config_snapshots` table |
| Event | An entry in a factory's log: the outbox and the audit trail. | `events` table |
| Skill | A reusable instruction package in the Agent Skills format (`SKILL.md`). | `skills/<id>/SKILL.md` |
| Knowledge | Shared documents a bot may read only if its config lists them. | `context.knowledge` |
| forge | The client: CLI and TUI. | `crates/forge` |
| forged | The daemon. | `crates/forged` |
| Card | A piece of work on the board: title, description, priority, labels, assignee, due date, the cards it waits for, comments and its activity (its `card.*` events). Every change names the version it was made from. | `forge_store::cards`, `card.*` |
| Board | The cards of one project, in five fixed columns: backlog · ready · in progress · review · done (spec §10.1). | `board.show`, `forge_core::board::Column` |
| Board action | What a bot may do on the board, each ruled on its own: `create_card` (a card in Backlog, nobody's, on its run's board) and `comment` (trusted as a bot's). | `forge_core::board::BoardAction`, `forged::tools::board` |
| Ready (column) | A card here starts its bot once every card it waits for is done. Only you put a card here, or change what a card here is about. | `forge_core::board::{check_change, starts}`, `cards::starting` |
| Card start | A card arriving in Ready (or its last blocker reaching Done) with a bot as assignee, nothing to wait for and no run of its own still going: Forge starts that bot on it, once, and moves the card to In progress (spec §10.1). | `forge_core::board::arrives`, `forged::board::Starter` |
| Card reference | `#62` in a message: names card 62, only as a whole word and not after the word `run`, at most five per message. Typed by you, each bot you ask reads the card; the card's own bot works it as the card's run when it can. Written by a bot or printed by a command, it starts nothing. Every message that names a card is listed in the card's activity (`card.mentioned`) (spec §6.2). | `forge_core::chat::card_spans`, `forged::runs::card_to_work` |
| Card task | What a card's run is asked to do: the card's title and description as they were when it started, with what a bot wrote fenced as untrusted. | `forged::context::card_task` |
| Card's run | The run a card started, or that its bot answers with when you name the card (`#62`); the run names its card and the board shows its status on the card. | `runs.card`, `CardInfo.run` |
| Trust label | Where content came from: `you`, `factory`, `bot` or `external` (spec §16.1). | `forge_core::chat::Trust` |
| Channel instructions | What a channel is for: one paragraph of plain text in `channels.toml` (`instructions`, 500 characters at most), shown at the channel's top and given, fenced, to a bot answering in a channel it's in (spec §6.1). They change no rule or permission and schedule nothing. | `ChannelToml.instructions`, `forged::context::channel_purpose` |
| Channel change | One change to a channel made through Forge: its instructions, bots added, or bots removed. Written through the trust guard like a new channel. | `channel.update`, `forge_core::config::ChannelChange` |
| Navigating | The TUI focus after `esc` (spec §17.3): `←`/`→` move between screens, `↑`/`↓` between channels and bots; Enter or typing goes back to the composer, and `↓` steps into a screen's own list. | `tui::screens::Focus::Navigating` |
| Spark | A bot's avatar in the TUI: a centre glyph and a hue picked from its id, so each bot has its own, always in its hue; it spins while the bot works and is still otherwise. Beside messages it sits in a rounded tile (spec §17.4). | `tui::view::avatar` |
| Forge's background service | What the TUI calls forged where people read it (the footer, notices). | `tui::view::chrome::service` |
