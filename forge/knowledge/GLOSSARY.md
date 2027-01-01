# Glossary

Pixelbots' shared vocabulary is maintained by glossary-keeper and accepted by a person.
The spec is the source of truth for the rules behind these definitions.
Pixelbots was called Pixelbots until 2026-12-31; historical records keep that name.
Commands, crates, files and settings keep their old names until card #300.

| Term | Meaning | In code |
|---|---|---|
| Pixelbots | Pixelbots is the app, its background service and its commands, on Mac and iPhone. | `forge`, `forged`, `forge-*` |
| Factory | A factory is the software factory as a whole, including its pixelbots, projects, shared definitions and work. | `forge_core::config::Factory` |
| Delegation | Delegation is stored, scoped and revocable authority for a lead to coordinate local work, accepted in ADR 72 but not built or activated. | spec §8.7, #311 |
| Wait | A wait is a proposed durable one-shot condition with a deadline and at most one continuation for the same bot and card, without a held model session. | spec §7.7, #324 |
| Condition outcome | A condition outcome is a wait's immutable result—satisfied, expired or cancelled—determined independently of when its continuation can run. | spec §7.7, #324 |
| Continuation delivery | Continuation delivery is admission and execution of a wait's continuation, which may be held without changing the condition's outcome. | spec §7.7, #324 |
| Background command | A background command is a proposed daemon-owned command that outlives its model session while retaining its confinement, authority and copy's writing turn until reconciled. | spec §7.8, #326 |
| Bot | A bot is one pixelbot, a configured AI worker in a factory with its own identity and pixel face. | `bots/<id>/bot.toml`, `config::Bot` |
| Template | A template is a commit-pinned bundle of factory definitions, previewed before installation and installed with its routines switched off. | spec §13.2, ADRs 21/26; `forge_core::template` |
| Place | A place is where a message is written: the factory's chat, a project's chat or a card. | `forge_core::chat::Place` |
| Factory's chat | The factory's chat is the factory-wide conversation, where the lead answers messages that address no other bot and resulting work belongs to the main project. | spec §6.1; `chat::Place::Lead` |
| Project | A project is one feature or piece of work, with its own chat, board, participating bots and optional linked code folder. | `forge_store::projects`, `project.new`, `project.change` |
| Main project | The main project is the factory's single default project for work that names no other project. | ADR 50; `Projects::main` |
| Project's chat | A project's chat is its conversation, read by its participating bots and the lead. | `chat::Place::Project`, `Projects::chat` |
| Note (on a card) | A note on a card is your message in Backlog, Ready or Done that names no bot and starts nobody. | spec §6.2; `forge_core::chat::answers_on_card` |
| In (a chat) | Being in a chat is a bot's membership, which determines what it reads except for the temporary access granted by a person tagging it there. | spec §6.2, ADR 64; `Team::is_in`, `runs::conversation` |
| Lead | The lead is the factory's required coordinating bot, selected by `[chat] default_bot` or the id `lead`. | spec §6.1; `config::Team::lead` |
| Overview | An overview is a bounded factual account of the factory's state, made without a model for the lead and excluding marked source prose. | ADR 48; `forged::context::overview`, `tools/overview.rs` |
| Handle | A handle is your Mac-local name for bots to mention as an alternative to `@you`. | spec §6.2; `forged::me`, `me.get`, `me.set` |
| Mention (of you) | A mention of you is a bot's `@you` or handle reference that puts its message in Waiting without starting work. | `ApprovalKind::Mention`, `forged::me::mentioned` |
| Request for work | A request for work is a bot's request to start another bot, which currently waits for your approval rather than starting it. | spec §5.5; `ApprovalKind::RunStart`, `forged::requests` |
| @all | `@all` is your request for a read-only roll call of the bots in the current factory or project chat. | spec §6.2; `forge_core::chat::EVERYONE` |
| Roll call | A roll call is a read-only run mode that posts at most one final reply and cannot work, ask or start another bot. | spec §6.2, ADR 44; `RunMode::RollCall` |
| Report | A report is the lead's optional read-only account of changed work, delivered under ADR 62's batching, limits and stale-result checks. | spec §6.1; `forge_store::reports`, `forged::reports` |
| Stop (in words) | A stop in words is your message containing only a recognized stop instruction, which cancels the selected work without starting a model. | spec §6.2, ADR 45; `forge_core::chat::stop` |
| Run | A run is one execution of one bot for one request. | `runs` table, `RunStatus` |
| Step | A step is one saved unit inside a run: a model call or a tool call. | `run_steps` table, `StepKind` |
| Reply number | A reply number is its sequence number within its run, shared by its stream and stored message so clients can distinguish replies. | `RunDelta::reply`, `MessageInfo::reply`, `forged::runs::replies` |
| Session | A session is a run's provider process, restricted to Pixelbots' offered tools and the selected adapter's isolation contract. | spec §12, ADRs 6/59; `forged::runs` |
| Bridge | A bridge is the `forged mcp` server that passes a session's tool calls to forged with its session token. | `forged::bridge` |
| Session token | A session token is the secret allowing one session's bridge to call only that run's tools until the session ends. | `forged::sessions` |
| Held call | A held call is a session's tool call waiting for your answer while its run gives its slot back. | `runs::session` |
| Workspace | A workspace is the folder a run's tools may use, selected according to the run's kind and checked against real filesystem paths. | spec §7.1; `forged::workspace::Workspace`, `WorkspaceKind` |
| Card's copy | A card's copy is its isolated Git worktree and branch, shared by work on that card and managed under spec §7.1. | spec §§8.6, 10.1; `forge_store::card_copies::Copy`, `forged::copies` |
| Stale-write check | A stale-write check refuses a write or delete if the file changed since the bot last read or wrote it. | `file_changes` table, `tools::FileMemory` |
| Outcome unknown | Outcome unknown describes a step that started before forged died and whose tool call must never be replayed automatically. | `StepStatus::Unknown`, `runs::agent` |
| Rule | A rule is one command, file or board permission with a mode of `always`, `ask` or `never`. | spec §8.3; `forge_core::permissions` |
| Team rule | A team rule is a permission in a bot's `bot.toml`, shared through Git. | `RuleSource::Bot` |
| Personal grant | A personal grant is a permission you gave a bot on this Mac only, kept in `local.toml` rather than shared. | `local.toml` `[grants]`, `permissions::Grant` |
| Run grant | A run grant is a permission given for one run only. | `run_grants` table |
| Policy | A policy is a factory-wide ceiling that can cap permission with `ask` or `never` but cannot allow it. | spec §8.3; `config::PolicyToml` |
| Rules in force | Rules in force combine team rules and grants under policy ceilings, with any `never` winning and any policy's `ask` capping an allow. | spec §§8.3–8.5; `permissions::RuleSet`, `forged::permits` |
| Git safety net | The Git safety net restricts bot commands, disables unapproved hooks, forces safe settings and snapshots state before destructive commands. | spec §8.6; `forge_core::git`, `forged::git` |
| Snapshot (git) | A Git snapshot is saved repository state that lets the Git safety net restore work a destructive command would otherwise lose. | spec §8.6; `git_snapshots`, `forged::git::Snapshot` |
| Factory-file trust | Factory-file trust requires authority-bearing factory definitions to take effect only in a version Pixelbots trusts. | spec §8.6; `forged::trust`, `forge_core::config::guarded` |
| Trust ask | A trust ask is your decision whether to apply the exact changed factory-file version shown in the ask. | spec §8.6; `forged::rpc::approvals::trust` |
| Run budget | A run budget is its token, tool-call and running-time allowances, with a timeout for each tool call. | spec §7.3; `forge_core::budget`, `forged::runs::budgets` |
| Visibility | Visibility determines whether a stored message may be read by bots or remains human-only until explicitly shared, with neither recording nor sharing old shell output starting work. | spec §6.2; `messages.visibility`, `message.share` |
| Redaction | Redaction replaces protected secrets with `[redacted]` before tool results, asks, notices or decision records are exposed. | spec §16.2; `forge_core::redact`, `forged::redaction` |
| Browser (a run's) | A run's browser is its throwaway Chrome, controlled through Pixelbots and constrained by the browser permission and provenance rules. | spec §§11, 16.1; `forged::browser`, `forge_core::browser` |
| MCP server | An MCP server is a configured local program or remote service whose approved tools Pixelbots may offer to permitted bots. | spec §11; `forge_mcp`, `forged::mcp`, `config::McpServer` |
| MCP connection | An MCP connection is Mac-local credentials bound to one MCP server's configured address or command. | spec §11, ADR 9; `forged::mcp::kept`, `forge_mcp::Credentials` |
| Tool hash | A tool hash is the SHA-256 of an MCP tool's model-visible definition with object keys sorted, used to detect changes. | `forge_mcp::Tool`, `forge_store::mcp` |
| MCP tools ask | An MCP tools ask is your approval of the exact server entry and tool versions Pixelbots proposes to offer. | spec §11; `forged::mcp::trust`, `forge_core::approval::McpToolsAsk` |
| Offered tool | An offered tool is an approved MCP tool version available to a run under its bot's rules and run mode. | spec §11; `forged::tools::mcp::Offered` |
| Pixelbots extension | The Pixelbots extension is its Chrome extension, which reads listed sites and permits actions only on sites you switched on. | ADRs 37/43; `forged::reader`, `crates/forge/extension`, `reader.*` |
| Switched-on site | A switched-on site is a listed extension site where you enabled clicking and typing, still subject to the bot's rules. | ADR 43; `forge_core::browser::Sites`, `extension/sites.js` |
| Step (in your Chrome) | A step in your Chrome is a navigation, snapshot or action in the run's named tab, which closes when the run ends. | `forge_core::browser::Step`, `reader/steps.rs` |
| Element ref | An element ref identifies a snapshot element for an action and stays stable until the page changes. | `extension/snapshot.js`, `forge_core::browser::ElementRef` |
| Secret | A secret is a protected value supplied only to explicitly granted commands, never directly to a bot. | spec §16.2, ADR 8; `forge_core::secret`, `forged::platform::secrets` |
| Secrets page | The Secrets page is the Mac's controls for setting, replacing or deleting granted secrets without returning their values. | spec §16.2; `rpc/secrets.rs`, `cmd/admin.rs` |
| Permission ask | A permission ask shows an exact parsed command or file action, its reason and the rule an enduring answer would keep. | spec §§8.3–8.5; `approvals`, `forged::asks` |
| Answer | An answer allows once, grants a scope, proposes team rules or denies a permission ask, with edited commands rechecked and `never` still winning. | spec §8.5; `GrantScope`, `asks::Resolution` |
| Memory | A memory is a bot's private, project-scoped or general note for later runs, maintained under spec §5.3's ownership, scoring and provenance rules. | `forge_store::memories`, `tools/memory.rs`, `forge_core::memory::score` |
| Note (between bots) | A note between bots is a message delivered once into another bot's next completed run, without starting that run. | spec §5.5; `forge_store::notes`, `tools/notes.rs`, `runs/given.rs` |
| Finding | A finding is a note a card's run leaves the lead for one restricted attempt to pass useful knowledge on. | spec §§5.5, 6.1, ADR 52; `forge_store::notes::findings`, `forged::findings` |
| Question (between bots) | A question between bots is a read-only peer run that answers its caller within the question-depth and shared-budget limits. | spec §§5.5, 16.1; `tools/questions.rs`, `forge_store::questions` |
| Tainted run | A tainted run is irreversibly marked after reading untrusted content, and its outputs carry that provenance while its tools retain spec §16.1's restrictions. | `runs.tainted`, `forge_store::runs::taint`, `runs/trust.rs` |
| Brief proposal | A brief proposal is a proposed new document in `knowledge/briefs/`, written only after you accept its exact text. | spec §5.2, ADR 19; `tools/briefs.rs`, `factory_edit::make_brief` |
| Knowledge proposal | A knowledge proposal is a glossary entry or ADR that becomes shared knowledge only when you accept it. | spec §§5.2, 10.2, ADR 24; `glossary::entry::Entry`, `tools/knowledge.rs` |
| Skill change | A skill change is a proposed replacement for a skill, shown as a diff and applied only after your acceptance. | spec §5.4; `Ask::SkillChange`, `tools/skills.rs`, `tools/proposals.rs` |
| Proposal (of team rules) | A team-rules proposal is shared permission rules for `bot.toml` that take effect only after your acceptance. | spec §8.5; `Ask::Proposal`, `config::grant_in_bot_toml` |
| Approval notice | An approval notice is Pixelbots' structured record of an ask or its resolution, displayed without inferring authority from its prose. | spec §16.8; `approval::Notice`, `forge_proto::ApprovalNotice` |
| Permission decision | A permission decision records how one call was allowed, denied or asked about and by which rule or answer. | `permission_decisions`, event `permission.decided` |
| Authorization | An authorization is the one recorded reason a run was allowed to start. | `authz::Authorization` |
| Interrupted | An interrupted run was running when forged died and waits for you to resume or discard it. | `RunStatus::Interrupted` |
| Suspended | A suspended run stopped at a step boundary during clean shutdown and resumes automatically. | `RunStatus::Suspended` |
| Config snapshot | A config snapshot is the effective configuration a run started with, stored by content hash. | `config_snapshots` table |
| Event | An event is a persisted entry in the factory's audit trail and transactional outbox, available through `event.query` and `pixelbots watch`. | `events` table |
| Skill | A skill is a reusable Agent Skills instruction package that a bot reads when its advertised description fits the work. | spec §5.4; `skills/<id>/SKILL.md`, `config::Skill` |
| Knowledge | Knowledge is the shared glossary, decisions, specs, and product and design documents kept in Git. | spec §§5.2, 10.2; `context.knowledge`, `artifact.*`, `forge_core::files` |
| Project file | A project file is a project-owned, versioned text kept outside its repository and read or written through the `kept_file` tools. | ADR 55; `forge_store::project_files`, `tools/project_files.rs`, `file.*` |
| Version (of a project file) | A project-file version is one numbered state retaining its author and inherited provenance mark. | spec §16.1; `project_file_versions`, `project_files::Version` |
| Result | A result is a card's account of what its work produced, with a sentence, available before-and-after pictures and checks actually tried. | ADR 70; `forge_store::results`, `result.*`, `tools/results.rs` |
| forge | `forge` is the command-line client executable, whose name stays unchanged until card #300. | `crates/forge` |
| forged | `forged` is Pixelbots' background service executable, whose name stays unchanged until card #300. | `crates/forged` |
| Card | A card is a versioned piece of work on one project's board, with its task, ownership, dependencies and activity. | `forge_store::cards`, `card.*` |
| Board | A board is a project's cards arranged in that project's columns. | spec §4.4, ADRs 39/46; `board.show` |
| Column | A column is a named board position whose `acts-as` value, not its display name, determines its behavior. | ADR 39; `forge_core::board::{Column, columns::BoardColumn}` |
| Board action | A board action is one separately permitted operation on the current run's board, with additional restrictions when it starts work. | spec §§8.1, 10.1, ADR 15; `forge_core::board::BoardAction`, `forged::tools::board` |
| Your own request | Your own request is a run started directly by a message you typed, without an intervening routine, workflow, card or bot run. | spec §§8.1, 10.1, ADR 15; `forge_core::board::request::YourRequest` |
| Ready (column) | Ready is the board's starting column, where an assigned card begins once its blockers are done and its start is authorized. | spec §10.1; `forge_core::board::{check_change, starts}` |
| Card start | A card start is the transactional claim that starts an eligible Ready card once and moves it to In progress. | spec §10.1; `forge_core::board::arrives`, `forged::board::Starter` |
| Finished | A finished card has a run that ended normally or a workflow that completed, without yet establishing that its work is acceptable. | spec §10.1; `Ask::Done`, `forge_store::cards::finished` |
| Quiet (card) | A quiet card has no active, waiting, queued or interrupted work and no outstanding request to start work on it. | ADR 65; `forge_store::cards::finished::is_quiet` |
| Done | Done means a card's work has been accepted and, where required, successfully brought into its destination branch. | spec §10.1; `forge_core::board::Column::Done`, `approval::DoneAsk` |
| Coming in | Coming in is the serialized merge, check and branch-update process following acceptance of a card's work. | spec §§7.1, 8.6, 10.1; `forge_store::card_arrivals`, `forged::copies::arriving` |
| Check (of a folder) | A folder's check is a person-configured command that must pass on the merged candidate before a card's work comes in. | spec §10.1; `local.toml`, `forged::checks` |
| Card reference | A card reference is a recognized `#number` that identifies and links to a card without itself granting authority. | spec §6.2; `forge_core::chat::card_spans`, `forged::runs::card_to_work` |
| Card task | A card task is the title and description captured for a card's run, with bot-written material identified as untrusted data. | `forged::context::card_task` |
| Card's run | A card's run is the run started for that card and named in its board status. | `runs.card`, `CardInfo.run` |
| Card story | A card story is the recorded work and discussion supplied to a routine looking back at a card. | ADR 25; `routines::story` |
| Trust label | A trust label identifies content as `you`, `factory`, `bot` or `external`. | spec §16.1; `forge_core::chat::Trust` |
| About (a project) | About is a bounded description of a project's purpose, supplied as context without changing permissions or scheduling work. | spec §4.4; `Project.about`, `forged::context::what_its_about` |
| Plan | A plan is a proposed project with initial cards and optional bots, created atomically only after your acceptance. | spec §10.1; `propose_project`, `forged::tools::projects` |
| Proposed bot | A proposed bot is a proposed worker or instruction change shown for your acceptance under the bot-proposal rules. | spec §10.1, ADR 51; `propose_bot`, `change_bot`, `forge_core::new_bot::NewBot` |
| Plant | A plant is command-created repository material that could steer privileged Git and must be quarantined or block further sandboxed commands. | spec §8.6; `forged::platform::sandbox::Plants` |
| Workflow | A workflow is a versioned factory definition of ordered bot, check and system steps. | spec §9.2; `forge_core::workflow::Workflow` |
| Workflow run | A workflow run is one execution retaining its starting definition, attempts, budget and workspace. | spec §9; `workflow_runs`, `forged::workflows` |
| Workflow input | Workflow input is the typed card, incident, commit, pull request or absence of input that a routine's trigger must supply. | ADR 16; `forge_core::workflow::Input` |
| Routine | A routine is a trusted factory definition that starts work from a specified event or schedule on its designated host. | spec §9.1; `forge_core::routine::Routine` |
| Routine action | A routine action specifies a bot or workflow to start without retriggering itself from its own workflow's work. | `forge_core::routine::Action` |
| Retro | A retro is a routine-triggered look back at completed work, written on its card by process-coach. | ADR 25; `forged/tests/scenarios/retros.rs` |
| Attempt | An attempt is one try at a workflow step, distinct from a run's saved step. | `workflow_steps`, `workflow_runs::Attempt` |
| Avoid list | An avoid list names words in a glossary table's optional `Avoid` column that the wording check rejects on added lines. | ADR 18; `forge_core::glossary::avoid_list` |
| Gate | A gate is an explicit workflow approval step that waits for your answer, proceeding on yes and pausing on no. | ADR 17; `System::Approve`, `forged::workflows::gate` |
| Round | A round is a workflow run's count of resumes, each restoring its steps' attempts. | `WorkflowRun::round`, `Tried::round` |
| Check (workflow step) | A workflow check is a daemon-run sandboxed command on the branch's commit, restoring the worktree afterward and marking failure output as untrusted. | spec §16.3; `forge_core::workflow::Check`, `forged::workflows::check` |
| Regression proof | A regression proof is a daemon-run check that the base passes, the base with the new test fails, and the fixed head passes. | spec §16.3, ADR 20; `Check::RegressionProof`, `workflows/check/proof.rs` |
| Backlog pick | A backlog pick is a trusted routine's transactional claim of an eligible Backlog card for an idle worker. | ADR 61 |
| Pool label | A pool label identifies cards offered to a group of interchangeable workers. | ADR 61 |
| Area | An area is a label reserving related work against simultaneous backlog picks in a shared folder. | ADR 61 |
