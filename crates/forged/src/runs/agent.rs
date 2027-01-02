//! A run's tool calls (spec §7.4): each one journaled, decided by the
//! rules, asked about, run and redacted. The model is Claude Code's, in the
//! run's session (see `session`); its calls arrive here.
//!
//! Every tool call is a journaled step: written as started before it runs,
//! and finished in the same transaction as the result it adds to the run's
//! journal. So after a crash every call the session made either has its
//! result stored, or has a step left `unknown` (it was running), or has no
//! step (it never started). The next drive runs the last kind, and tells the
//! session about the second instead of running it again.

mod asks_you;
mod board;
mod bots;
mod gate;
mod mcp;
mod memories;
mod project_files;
mod projects;
mod questions;
mod reading;
mod results;
mod steering;
pub(super) use questions::last_reply;

use super::{RunControl, StopKind, journal};
use crate::context;
use crate::daemon::Daemon;
use crate::git::Moves;
use crate::host::{FactoryHost, Loaded};
use crate::permits;
use crate::platform::login_env;
use crate::platform::sandbox::Sandbox;
use crate::reader::Reach;
use crate::redaction;
use crate::rpc;
use crate::tools::command::{Prepared, given};
use crate::tools::{
    self, Access, Call, Cleared, FileMemory, Outcome, OverviewArgs, OwnCall, SkillCall, Tool, Write,
};
use crate::workspace::Workspace;
use forge_core::browser::{BrowserCommand, BrowserLine};
use forge_core::budget::RunBudget;
use forge_core::config::Bot;
use forge_core::conversation::{ChatMessage, Role, ToolCall, ToolSpec};
use forge_core::permissions::{Action, DecidedBy};
use forge_core::redact::Redactor;
use forge_core::run::{RunMode, StepKind, StepStatus, WorkspaceKind};
use forge_proto::ToolCalled;
use forge_store::file_changes;
use forge_store::run_moves;
use forge_store::runs::{self, Run};
use forge_store::steps::{self, NewStep};
use forge_store::{StoreError, git_snapshots, permission_decisions};
use gate::{Decided, Gate, Go, Ready, Settle};
use std::path::PathBuf;
use std::sync::Arc;

/// What the model is told about a call that was running when Forge stopped.
pub const UNKNOWN_OUTCOME: &str =
    "Pixelbots stopped while this was running; check the state before retrying.";

/// What a call that would write with its result is told in a run that has
/// ended.
const RUN_ENDED: &str = "This run has ended; nothing was written.";

/// What the model is told about a file or command call in a run whose
/// project has no folder.
const NO_FOLDER: &str = "This run's project has no folder to work in; the person can link one \
     with `pixelbots folder link` and give it to the project with `pixelbots project change --folder`.";
/// Never told: a bot's own tools aren't decided by rules.
const NOT_DECIDED: &str = "This tool isn't decided by rules.";

/// How the loop ended, other than by completing.
#[derive(Debug)]
pub enum End {
    /// The run is done; its status was set with its last turn.
    Completed,
    /// You cancelled it, or forged is shutting down. `step` is a step to
    /// close as failed.
    Stopped {
        kind: StopKind,
        step: Option<i64>,
    },
    Failed {
        step: Option<i64>,
        why: String,
    },
    /// The run asked you something and waits; its status is set. Your
    /// answer starts it again.
    Waiting,
}

/// What became of a call.
pub enum Settled {
    /// It has its result: what the model is told, whether it worked, and
    /// a picture it sees with it, which isn't kept.
    Answered {
        text: String,
        ok: bool,
        image: Option<forge_proto::ToolImage>,
    },
    /// It waits for your answer.
    Asked,
    /// It waits for the answer of the run (its id) its question started.
    Asking(String),
}

/// A call's step, journaled as started, and its line in the log.
struct Started {
    n: i64,
    tool: String,
    summary: String,
}

/// A run being driven.
pub struct Agent {
    pub daemon: Arc<Daemon>,
    pub host: Arc<FactoryHost>,
    pub run: Run,
    pub control: Arc<RunControl>,
    pub loaded: Arc<Loaded>,
    /// The selected provider's executable.
    pub program: PathBuf,
    pub selected_model: Option<String>,
    /// How the run's next session starts: again, once one got going.
    pub start: super::claude::Start,
    /// The number of the reply the run is writing.
    pub replies: super::replies::Numbering,
    /// Where the tools work; without one, no tools are offered.
    pub workspace: Option<Workspace>,
    /// The run's journal, as stored: message `i` has number `i + 1`.
    pub conversation: Vec<ChatMessage>,
    pub memory: FileMemory,
    /// Tool calls taken so far.
    pub tool_calls: u32,
    /// The budgets in force (spec §7.3).
    pub budget: RunBudget,
    /// Tokens spent so far, in and out.
    pub tokens_used: u64,
    /// Tokens the runs its questions started have spent, which count
    /// against it too (spec §5.5).
    pub asked_tokens: u64,
    /// Whether its session's call is held for a question's answer: if
    /// the session ends meanwhile, the run waits on without it.
    pub asking: bool,
    /// Where it waits for its slots, each time it takes them.
    pub line: super::slots::Line,
    /// The run's slots, given back while it waits for you.
    pub slots: Option<super::slots::Slots>,
    /// Time this drive spent waiting for you, which isn't running time.
    pub held: std::time::Duration,
    /// Time spent running before this drive.
    pub running_before_ms: i64,
    pub drive_started: std::time::Instant,
    /// What was in the run's folder before its first sandboxed command.
    pub plants: std::sync::OnceLock<Arc<crate::platform::sandbox::Plants>>,
}

impl Agent {
    /// Drive the run to its end, or until it waits.
    pub async fn run(mut self) -> Result<End, StoreError> {
        let end = self.drive().await;
        self.save_running_time().await?;
        end
    }

    fn bot(&self) -> Result<&Bot, StoreError> {
        self.loaded
            .factory
            .bots
            .get(self.run.bot.as_str())
            .ok_or_else(|| StoreError::Conflict(format!("the bot `{}` is gone", self.run.bot)))
    }

    /// Its command line under way, until what it moved is written with its
    /// result, if it may move your repository's refs (ADR 13).
    fn under_way(&self, settle: &Settle) -> Option<crate::moving::UnderWay> {
        let command = matches!(settle, Settle::Go(go) if matches!(go.ready, Ready::Command(_)));
        (command && self.moves_refs()).then(|| self.daemon.moving.start(&self.run.id))
    }

    /// Whether the run's commands can move your repository's refs: not
    /// sandboxed in a worktree Forge made ([`Sandbox::moves_refs`]).
    fn moves_refs(&self) -> bool {
        let made = matches!(
            self.run.workspace,
            WorkspaceKind::Snapshot | WorkspaceKind::Branch
        );
        let sandboxed = |bot: &Bot| bot.config.permissions.sandbox.holds(self.run.mode);
        !(made && self.bot().is_ok_and(sandboxed))
    }

    /// What the run's commands run in, if `bot`'s setting says they do
    /// (spec §8.6).
    fn sandbox(&self, bot: &Bot, ws: &Workspace) -> Result<Option<Sandbox>, String> {
        if !bot.config.permissions.sandbox.holds(self.run.mode) {
            return Ok(None);
        }
        let folders = self.host.local.folders().into_iter().map(|f| f.path);
        ws.sandbox(&folders.collect::<Vec<_>>()).map(Some)
    }

    /// The first call in the run's journal that has no result yet, with its
    /// idempotency key: the run, the number of the message that made the
    /// call and the call's place in it. A call is matched to the first
    /// result with its id after it, not by position: the model may speak
    /// while a call waits for you. Forge makes the key, so a provider that
    /// reuses call ids can't make two calls look like one.
    pub(super) fn next_unanswered(&self) -> Option<(String, ToolCall)> {
        let mut open: Vec<(usize, usize, &ToolCall)> = Vec::new();
        for (i, m) in self.conversation.iter().enumerate() {
            match (&m.role, &m.tool_call_id) {
                (Role::Assistant, _) => {
                    open.extend(m.tool_calls.iter().enumerate().map(|(j, c)| (i, j, c)));
                }
                (Role::Tool, Some(id)) => {
                    if let Some(at) = open.iter().position(|(_, _, c)| c.id == *id) {
                        open.remove(at);
                    }
                }
                _ => {}
            }
        }
        let (i, j, call) = open.first()?;
        Some((format!("{}/{}/{j}", self.run.id, i + 1), (*call).clone()))
    }

    /// Give one tool call its result: run it, refuse it, ask you about it,
    /// or after a crash, say what happened to it.
    pub(super) async fn settle(
        &mut self,
        key: String,
        call: ToolCall,
    ) -> Result<Settled, StoreError> {
        let (run_id, k) = (self.run.id.clone(), key.clone());
        let journaled = self
            .host
            .store
            .read(move |c| steps::by_key(c, &run_id, &k))
            .await?;
        if let Some(step) = journaled {
            // Started before Forge stopped. Never run it again by itself.
            let text = match step.status {
                StepStatus::Started | StepStatus::Unknown => UNKNOWN_OUTCOME.to_string(),
                StepStatus::Finished | StepStatus::Failed => step.output.unwrap_or_default(),
            };
            let (text, ok) = self.answer(None, &call, Outcome::refused(text)).await?;
            return Ok(Settled::Answered {
                text,
                ok,
                image: None,
            });
        }

        let settle = match self.gated(&key, &call).await? {
            Gate::Now(settle) => *settle,
            Gate::Wait => return Ok(Settled::Asked),
            Gate::Asking(child) => return Ok(Settled::Asking(child)),
        };
        let secrets = self.secrets().await;
        // A model may write anything as a tool's name: cleared before it's cut.
        let name = shorten(&secrets.redact(&call.name), 60);
        let (args, summary, side_effect, decision) = match &settle {
            Settle::Done(outcome) => (
                call.arguments.clone(),
                tools::questions::summary(
                    &Call::parse(&call.name, &call.arguments)
                        .map_or_else(|_| name.clone(), |c| c.summary(&secrets)),
                    outcome,
                ),
                true,
                None,
            ),
            Settle::Go(go) => (
                go.args.clone(),
                go.call.summary(&secrets),
                go.call.side_effect(),
                Some(go.decision.clone()),
            ),
            Settle::Refuse { decision, .. } => (
                call.arguments.clone(),
                format!("{name} (refused)"),
                false,
                decision.clone(),
            ),
            Settle::Own(own) => {
                let parsed = Call::Own(own.clone());
                (
                    call.arguments.clone(),
                    parsed.summary(&secrets),
                    parsed.side_effect(),
                    None,
                )
            }
        };
        // A summary quotes the call (a memory's text, a card's title), so
        // it's kept and shown without secrets (spec §16.2), like a result.
        let summary = secrets.redact(&summary).into_owned();
        let (run_id, subject, tool) = (
            self.run.id.clone(),
            format!("run:{}", self.run.number),
            name,
        );
        let step = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                if let Some(d) = &decision {
                    permission_decisions::record(tx, &subject, d)?;
                }
                let n = steps::start(
                    tx,
                    NewStep {
                        run_id: &run_id,
                        kind: StepKind::ToolCall,
                        tool: Some(&tool),
                        args: Some(&args),
                        side_effect,
                        idempotency_key: Some(&key),
                        summary: Some(&summary),
                    },
                )?;
                Ok(Started { n, tool, summary })
            })
            .await?;
        self.tool_calls += 1;

        let under_way = self.under_way(&settle);
        let mut outcome = match settle {
            Settle::Go(go) => self.execute(*go, step.n).await,
            Settle::Refuse { text, .. } => Outcome::refused(text),
            Settle::Own(own) => self.own(own).await,
            Settle::Done(outcome) => *outcome,
        };
        let image = outcome.image.take();
        let (text, ok) = self.answer(Some(step), &call, outcome).await?;
        drop(under_way);
        Ok(Settled::Answered { text, ok, image })
    }

    /// Run a call the gate let through.
    async fn execute(&self, go: Go, step: i64) -> Outcome {
        let mut outcome = match (go.ready, self.workspace.clone()) {
            // Written with its result (see `answer`).
            (Ready::Board { call, board, would }, _) => {
                return self.board_write(call, board, would, go.decision.approval_id);
            }
            (Ready::Mcp(call), _) => return self.call_mcp(call).await,
            (Ready::Knowledge(proposed), _) => return self.propose(proposed).await,
            (Ready::Ask(asks), _) => return Outcome::writing(Write::Ask(asks)),
            (Ready::Told(text), _) => return Outcome::done(text, None),
            (Ready::Refused, _) => return Outcome::refused(NOT_DECIDED),
            (_, None) => return Outcome::refused(NO_FOLDER),
            (Ready::Browser(call), Some(ws)) => match &call.asked {
                BrowserLine::Own(command) => {
                    // Its screenshot's path was checked as a redirect's.
                    let from = ws.starting_at(&call.prepared.cwd);
                    self.browse(command, from).await
                }
                BrowserLine::Read(urls) => self.read_pages(urls).await,
                BrowserLine::Chrome(command) => {
                    let yours = go.decision.source == Some(DecidedBy::You);
                    let reach = if yours {
                        Reach::Listed
                    } else {
                        Reach::SwitchedOn
                    };
                    self.steer(command, reach).await
                }
            },
            (Ready::Command(prepared), Some(ws)) => {
                let bot = match self.bot() {
                    Ok(bot) => bot,
                    Err(e) => return Outcome::refused(e.to_string()),
                };
                let sandbox = match self.sandbox(bot, &ws) {
                    Ok(sandbox) => sandbox.map(|sandbox| {
                        let plants = self.plants.get_or_init(|| sandbox.plants_of(&self.run.id));
                        sandbox.keeping(Arc::clone(plants))
                    }),
                    Err(why) => return Outcome::refused(format!("{why}; nothing was run.")),
                };
                let env = self.command_env(bot).await;
                // Read before the redactor is made, so it knows the values.
                let granted = match self.give(&prepared, step).await {
                    Ok(granted) => granted,
                    Err(text) => return Outcome::refused(text),
                };
                let cx = tools::command::Context {
                    workspace: &ws,
                    env,
                    sandbox,
                    timeout: std::time::Duration::from_millis(self.budget.limits.tool_timeout_ms),
                    stop: self.control.stopping().clone(),
                    hooks: go.hooks,
                    snapshot_prefix: format!("{}-{step}", self.run.id),
                    secrets: self.secrets().await,
                    granted,
                };
                tools::command::run(&prepared, cx).await
            }
            (Ready::File(call), Some(ws)) => {
                let (memory, secrets) = (self.memory.clone(), go.secrets);
                self.blocking(move || tools::run_file_tool(&call, &ws, &memory, &secrets))
                    .await
            }
        };
        if go.edited {
            outcome.text = format!(
                "You changed the command before allowing it.\n{}",
                outcome.text
            );
        }
        outcome
    }

    /// Run a `forge browser` command in the run's browser (spec §11). A
    /// screenshot is written to the workspace as a file tool writes; the
    /// hosts outside this Mac a page loaded from taint the run with the
    /// result.
    async fn browse(&self, command: &BrowserCommand, ws: Workspace) -> Outcome {
        let tainted = match self.tainted().await {
            Ok(tainted) => tainted,
            Err(e) => return Outcome::refused(format!("Forge can't tell what this run read: {e}")),
        };
        let profile = self.daemon.cfg.data_dir.join("browsers").join(&self.run.id);
        let secrets = self.secrets().await;
        let order = crate::browser::Order {
            run_id: &self.run.id,
            profile: &profile,
            command,
            tainted,
            secrets: &secrets,
            limit: std::time::Duration::from_millis(self.budget.limits.tool_timeout_ms),
            stop: self.control.stopping(),
        };
        let done = self
            .daemon
            .browsers
            .run(&self.daemon.cfg.browser, order)
            .await;
        let mut outcome = match (done.png, command.writes()) {
            (Some(png), Some(path)) => {
                let (memory, path) = (self.memory.clone(), path.to_string());
                let said = done.text.clone();
                tokio::task::spawn_blocking(move || {
                    tools::files::put_screenshot(&ws, &memory, &path, &png, &said)
                })
                .await
                .unwrap_or_else(|e| Outcome::refused(format!("The screenshot wasn't saved: {e}")))
            }
            _ if done.ok => Outcome::done(done.text, None),
            _ => Outcome::refused(done.text),
        };
        outcome.taints = tools::command::browser::taints(&done.outside, &secrets);
        outcome
    }

    /// The secrets a command line is given, read from the store, with
    /// their names journaled on its step before it runs (spec §16.2). The
    /// error, a secret not set here or not readable, is what the bot is told.
    async fn give(&self, prepared: &Prepared, step: i64) -> Result<given::Values, String> {
        if prepared.given.is_empty() {
            return Ok(Vec::new());
        }
        let (store, factory) = (
            self.daemon.cfg.secrets.clone(),
            self.loaded.factory.id().clone(),
        );
        let (given, line) = (prepared.given.clone(), prepared.line.clone());
        let values = tokio::task::spawn_blocking(move || given.values(&store, &factory, &line))
            .await
            .map_err(|e| format!("The secrets can't be read ({e}); nothing was run."))??;
        let names: Vec<String> = prepared
            .given
            .names()
            .iter()
            .map(ToString::to_string)
            .collect();
        let run_id = self.run.id.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                steps::gave_secrets(tx, &run_id, step, &names)
            })
            .await
            .map_err(|e| format!("Forge couldn't journal the secrets ({e}); nothing was run."))?;
        Ok(values)
    }

    /// The environment a command gets: the base variables and the ones its
    /// bot lists, taken from your login environment. Nothing else.
    async fn command_env(&self, bot: &Bot) -> Vec<(String, String)> {
        let login = self.daemon.login_env().await;
        login_env::for_command(&login, &bot.config.permissions.env)
    }

    /// Store a call's result: make its board write, finish its step, record
    /// the file it touched, and add the result to the conversation, in one
    /// transaction. Every tool result reaches the model, the journal and
    /// the log through here. A run that has ended by then writes nothing
    /// more.
    async fn answer(
        &mut self,
        step: Option<Started>,
        call: &ToolCall,
        outcome: Outcome,
    ) -> Result<(String, bool), StoreError> {
        // Nothing a tool returns reaches the model, the journal or the log
        // before secrets are removed from it (spec §16.2): here, or by the
        // tool from what it read, before Forge's words went around that.
        let secrets = self.secrets().await;
        let cleared = outcome.cleared;
        let (run, number) = (self.run.clone(), self.run.number);
        let (run_id, subject, project) = (
            self.run.id.clone(),
            format!("run:{}", self.run.number),
            self.run.project.clone(),
        );
        let (call_id, said, worked) = (call.id.clone(), outcome.text.clone(), outcome.ok);
        let (change, write) = (outcome.change.clone(), outcome.write.clone());
        let taints = outcome.taints.clone();
        let snapshots = outcome.snapshots.clone();
        let moves = outcome.moves.clone();
        let ids = Arc::clone(&self.daemon.ids);
        // The cards it starts start in the same transaction (ADR 15).
        let cards = self.card_starter(write.as_ref()).await;
        let readies = cards.is_some();
        let ((result, ok, tainted), queued) = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                let mut queued = Vec::new();
                // Your cancel may have ended the run since the call was let
                // through. What the call did already is still recorded below.
                let ended = runs::get(tx.conn(), &run_id)?.is_none_or(|r| r.status.is_terminal());
                // Written with its result, so once or not at all (§16.4).
                let (said, ok) = match &write {
                    Some(_) if ended => (RUN_ENDED.to_string(), false),
                    Some(Write::Board(w)) => {
                        let applied =
                            tools::board::apply(tx, ids.as_ref(), w, &secrets, cards.as_ref())?;
                        queued = applied.started;
                        (applied.said, applied.ok)
                    }
                    Some(Write::Proposal(p)) => tools::proposals::put(tx, p)?,
                    Some(Write::Ask(asks)) => tools::asking::put(tx, asks)?,
                    Some(Write::Memory(m)) => tools::memory::put(tx, m)?,
                    Some(Write::DropMemory(m)) => tools::memory::put_drop(tx, m)?,
                    Some(Write::JudgeMemories(m)) => tools::memory::judge::put(tx, m)?,
                    Some(Write::Note(n)) => tools::notes::put(tx, n)?,
                    Some(Write::ProjectFile(f)) => tools::project_files::put(tx, f)?,
                    Some(Write::Result(r)) => tools::results::put(tx, r)?,
                    Some(Write::Answer(child)) => {
                        tools::questions::put(tx, &run_id, child)?;
                        (said, worked)
                    }
                    None => (said, worked),
                };
                // What it read taints the run as the result reaches it.
                super::trust::taint(tx, &run_id, &taints)?;
                let said = match cleared {
                    Cleared::WhenStored => secrets.redact(&said).into_owned(),
                    Cleared::BeforeWrapped => said,
                };
                // What came of a write is Forge's own word.
                let said = match &write {
                    Some(_) => said,
                    None => crate::unasked::read_result(&run, said),
                };
                let message = ChatMessage::tool_result(call_id, said);
                let status = if ok {
                    StepStatus::Finished
                } else {
                    StepStatus::Failed
                };
                let result = journal::append(tx, &run_id, &message)?;
                if let Some(step) = step {
                    steps::answered(tx, &run_id, step.n, status, result)?;
                    // The log's line for it (spec §10.4), and chat's under
                    // the bot's message.
                    let called = ToolCalled {
                        run_id: run_id.clone(),
                        run: u64::try_from(number).unwrap_or_default(),
                        step: u32::try_from(step.n).unwrap_or(u32::MAX),
                        tool: step.tool,
                        summary: step.summary,
                        status: rpc::step_status(status),
                    };
                    tx.event(ToolCalled::KIND, &subject, serde_json::json!(called))?;
                }
                if let Some(c) = &change {
                    file_changes::record(tx, c.of_run(&run_id, &subject, &project))?;
                }
                // Which refs it moved, or that it can't be known (ADR 13).
                match &moves {
                    Moves::Known(refs) => run_moves::put(tx, &run_id, refs)?,
                    Moves::Unknown => run_moves::unsettle(tx, &run_id)?,
                }
                for snap in &snapshots {
                    let repo = snap.repo.display().to_string();
                    git_snapshots::record(tx, &snap.to_store(&repo, Some(&run_id), &project))?;
                }
                // Whatever tainted it: what it read, or a question's answer.
                let tainted = runs::tainted(tx.conn(), &run_id)?;
                Ok(((message, ok, tainted), queued))
            })
            .await?;
        if readies && ok {
            crate::board::drive(&self.daemon, &self.host, queued);
        }
        if tainted {
            // Its browser reaches only this Mac from now, not from its next
            // command on.
            self.daemon.browsers.taint(&self.run.id);
        }
        if let Some(c) = &outcome.change {
            self.memory.remember(c);
        }
        let text = result.content.clone();
        self.conversation.push(result);
        Ok((text, ok))
    }

    /// Whether the run has read untrusted content by now (spec §16.1).
    async fn tainted(&self) -> Result<bool, StoreError> {
        let id = self.run.id.clone();
        self.host.store.read(move |c| runs::tainted(c, &id)).await
    }

    /// What to remove from text this run shows: secrets forged knows and
    /// the project's `.env` values. Built again each time, since a command
    /// may have changed a `.env` file. The lead's reports and its runs that
    /// pass findings on have no triggering message or workspace, and tell of
    /// any project; user roll calls retain the workspace redactor, including
    /// other factories' checkouts of the same repository.
    async fn secrets(&self) -> Redactor {
        if self.run.unasked() {
            redaction::for_factory(&self.daemon, &self.host).await
        } else {
            redaction::redactor(&self.daemon, self.workspace.as_ref().map(Workspace::root)).await
        }
    }

    /// [`Self::secrets`], and those of every folder of the factory: for what
    /// this run is shown that others wrote.
    async fn factory_secrets(&self) -> Redactor {
        let root = self.workspace.as_ref().map(Workspace::root);
        redaction::for_factory_in(&self.daemon, &self.host, root).await
    }

    /// The tools offered: the file and command tools only with a project
    /// folder, the board tools always (a project may have no folder),
    /// the MCP servers' tools you OK'd, and none the bot may never use.
    pub(super) async fn tool_specs(&self) -> Result<Vec<ToolSpec>, StoreError> {
        let in_project = self.workspace.is_some();
        let has_skills = self.bot().is_ok_and(|b| !b.skills.is_empty());
        let rules = permits::for_run(&self.host, &self.loaded.factory, &self.run).await?;
        let projects_are_open = self.projects_are_open(&rules).await?;
        let bots_are_open = self.bots_are_open(&rules).await?;
        let projects = self.host.projects();
        let columns = projects.columns(&self.run.project);
        let mut specs: Vec<ToolSpec> = Tool::ALL
            .into_iter()
            .filter(|t| match t.access() {
                Access::Files(op) => in_project && !rules.never(Action::File(op)),
                Access::Command => in_project,
                Access::Board(action) => !rules.never(Action::Board(action)),
                Access::Skills => has_skills,
                Access::Knowledge | Access::Own | Access::ProjectFiles | Access::You => true,
                Access::CurrentCard => self.run.card.is_some(),
                Access::Ask => self.run.depth < forge_core::run::MAX_DEPTH,
                Access::Lead => context::overview::leads(&self.loaded.factory, &self.run),
                Access::Projects => projects_are_open,
                Access::Bots => bots_are_open,
                Access::AnyBoard(action) => {
                    projects_are_open && !rules.never(Action::Board(action))
                }
            })
            .filter(|t| tools::answering::kept_from(&self.run, Some(*t)).is_none())
            .map(|t| {
                let mut spec = t.spec(columns);
                if t == Tool::ProposeProject && !bots_are_open {
                    tools::projects::without_new_bots(&mut spec);
                }
                spec
            })
            .collect();
        // A roll call asks you nothing, not about a server either.
        if self.run.mode != RunMode::RollCall {
            self.ask_new_servers().await?;
        }
        if !self.run.mode.only_answers() {
            let (offered, secrets) = (self.offered().await?, self.secrets().await);
            specs.extend(
                offered
                    .iter()
                    .filter(|o| !rules.never_tool(o.server.id.as_str(), &o.tool))
                    .map(|o| o.spec(&secrets)),
            );
        }
        Ok(specs)
    }

    /// Run one of the bot's own tools: read one of its skills, from the
    /// factory folder as it is now, propose a change to it, look up the
    /// factory's knowledge, save, drop, judge or find memories, read or
    /// write its project's files, or look over the factory it leads.
    async fn own(&self, call: OwnCall) -> Outcome {
        let call = match call {
            OwnCall::Skill(call) => call,
            OwnCall::ReadKnowledge(args) => {
                let (loaded, secrets) = (Arc::clone(&self.loaded), self.factory_secrets().await);
                return self
                    .blocking(move || {
                        tools::knowledge::reading::read(&loaded.factory, &args, &secrets)
                    })
                    .await;
            }
            OwnCall::SaveMemory(args) => return self.save_memory(args).await,
            OwnCall::DropMemory(args) => return self.drop_memory(args).await,
            OwnCall::JudgeMemories(args) => return self.judge_memories(args),
            OwnCall::FindMemories(args) => return self.find_memories(args).await,
            OwnCall::LeaveNote(args) => {
                let secrets = self.secrets().await;
                let factory = &self.loaded.factory;
                let by = tools::notes::Sender {
                    bot: &self.run.bot,
                    run_id: &self.run.id,
                    bots: factory.bots.keys().map(forge_core::Slug::as_str).collect(),
                    finds_for: self.run.card.map(|_| factory.team().lead.as_str()),
                };
                return tools::notes::leave(&args, &by, &secrets);
            }
            OwnCall::ProjectFile(call) => return self.project_file(call).await,
            OwnCall::Result(args) => return self.show_result(args).await,
            OwnCall::Overview(args) => return self.overview(args).await,
            OwnCall::CardComments(args) => {
                let secrets = self.factory_secrets().await;
                let run = self.run.clone();
                let read = self
                    .host
                    .store
                    .read(move |conn| tools::card_comments::read(conn, &run, &args, &secrets));
                return read.await.unwrap_or_else(|e| {
                    tracing::error!(run = self.run.number, error = %e, "card comments can't be read");
                    Outcome::refused("The card comments can't be read now; Forge logged why.")
                });
            }
        };
        let skills = match self.bot() {
            Ok(bot) => bot.skills.clone(),
            Err(e) => return Outcome::refused(e.to_string()),
        };
        let (root, secrets, by) = (
            self.host.path.clone(),
            self.secrets().await,
            self.proposer(),
        );
        self.blocking(move || match call {
            SkillCall::Read(args) => tools::skills::read(&root, &skills, &args, &secrets),
            SkillCall::Create(args) => tools::skills::creation::propose(&root, args, by, &secrets),
            SkillCall::Propose(args) => tools::skills::propose(&root, &skills, &args, by, &secrets),
        })
        .await
    }

    /// How the factory is now, for its lead (ADR 48). It may be about any
    /// project, so it's without the secrets of each.
    async fn overview(&self, args: OverviewArgs) -> Outcome {
        let (daemon, host, factory) = (&self.daemon, &self.host, &self.loaded.factory);
        let secrets = self.factory_secrets().await;
        let told =
            context::overview::overview(daemon, host, factory, &self.run, args.part, &secrets);
        match told.await {
            Ok(text) => Outcome::wrapped(text),
            Err(e) => {
                tracing::error!(run = self.run.number, error = %e, "no overview could be made");
                Outcome::refused("The overview can't be made now; Forge logged why.")
            }
        }
    }

    /// Propose checked knowledge its rule let the bot propose (ADR 19,
    /// ADR 24).
    async fn propose(&self, proposed: tools::knowledge::Knowledge) -> Outcome {
        let (root, by) = (self.host.path.clone(), self.proposer());
        self.blocking(move || proposed.propose(&root, by)).await
    }

    /// This run, as the maker of a proposal.
    fn proposer(&self) -> tools::proposals::Proposer {
        tools::proposals::Proposer {
            bot: self.run.bot.clone(),
            run_id: self.run.id.clone(),
            channel: self.run.channel.clone(),
            notice_id: self.daemon.ids.new_uuid().to_string(),
        }
    }

    /// Run a tool's file system work off the async threads; a panic is
    /// logged and the model told the tool failed.
    async fn blocking(&self, work: impl FnOnce() -> Outcome + Send + 'static) -> Outcome {
        tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| {
            tracing::error!(run = self.run.number, error = %e, "a tool panicked");
            Outcome::refused("The tool failed unexpectedly; Forge logged it.")
        })
    }

    /// The model the bot runs; `None` is Claude Code's default.
    pub(super) fn model(&self) -> Option<String> {
        self.selected_model.clone()
    }
}

/// At most `max` characters of a name the model gave.
fn shorten(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[cfg(test)]
pub(super) mod tests;
