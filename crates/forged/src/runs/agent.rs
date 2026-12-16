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

mod board;
mod questions;

use super::{RunControl, StopKind, journal};
use crate::asks::{self, Asking};
use crate::context;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_approval_notice};
use crate::permits;
use crate::platform::login_env;
use crate::redaction;
use crate::rpc;
use crate::runner;
use crate::tools::command::{Check, Prepared};
use crate::tools::{
    self, Access, BoardCall, Call, CommandArgs, FileCall, FileMemory, Outcome, OwnCall, SkillCall,
    Tool, Write,
};
use crate::workspace::Workspace;
use forge_core::approval::{ApprovalStatus, Ask, AskTarget, Keep, Notice, PermissionAsk};
use forge_core::budget::RunBudget;
use forge_core::config::Bot;
use forge_core::permissions::{Action, Capability, DecidedBy, Hooks, RuleSet, RuleSource, Verdict};
use forge_core::redact::Redactor;
use forge_core::run::{RunMode, RunStatus, StepKind, StepStatus, WaitReason};
use forge_llm::{ChatMessage, ToolCall, ToolSpec};
use forge_proto::ToolCalled;
use forge_store::file_changes::{self, NewFileChange};
use forge_store::runs::{self, Run};
use forge_store::steps::{self, NewStep};
use forge_store::{StoreError, approvals, git_snapshots, permission_decisions};
use std::path::PathBuf;
use std::sync::Arc;

/// What the model is told about a call that was running when Forge stopped.
pub const UNKNOWN_OUTCOME: &str =
    "Forge stopped while this was running; check the state before retrying.";

/// What the model is told about a file or command call in a run without a
/// project folder.
const NO_PROJECT: &str =
    "This run has no project folder to work in; link one with `forge project link`.";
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
    /// It has its result: what the model is told, and whether it worked.
    Answered { text: String, ok: bool },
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

/// What the gate decided for a call: settled now, or the run waits.
enum Gate {
    /// Settled now, and journaled as the call's step.
    Now(Box<Settle>),
    /// Asked you; the run waits.
    Wait,
    /// A question whose run is going on; the run waits for it.
    Asking(String),
}

impl Gate {
    fn now(settle: Settle) -> Self {
        Self::Now(Box::new(settle))
    }
}

/// A call settled now.
enum Settle {
    Go(Box<Go>),
    /// Refused; the text is what the model is told.
    Refuse {
        text: String,
        decision: Option<permission_decisions::Decision>,
    },
    /// One of the bot's own tools, which need no permission (its skills
    /// and its memory).
    Own(OwnCall),
    /// Decided with its result: the answer to a question.
    Done(Outcome),
}

/// The most of a bot's reason shown with an ask.
const MAX_REASON: usize = 300;

/// A call to ask you about, with what decided it.
struct Asked<'a> {
    key: &'a str,
    call: &'a Call,
    decided: &'a Decided,
    asking: &'a [String],
    rules: &'a RuleSet,
}

/// A call allowed to run.
struct Go {
    call: Call,
    /// Its arguments as stored with its step: what actually runs.
    args: String,
    ready: Ready,
    /// Whether you changed the command before allowing it.
    edited: bool,
    decision: permission_decisions::Decision,
    /// Whether git hooks may run for it.
    hooks: Hooks,
}

/// A call checked where it would act and decided by the rules.
struct Decided {
    check: Check,
    /// What it needs permission for, and the line or path.
    capability: Capability,
    target: String,
    rule: Option<String>,
    source: Option<RuleSource>,
    ready: Ready,
}

/// A call checked where it would act, as it runs if it may.
#[derive(Debug, Clone)]
enum Ready {
    File(FileCall),
    /// A command, parsed and checked where it runs.
    Command(Prepared),
    /// A board call, checked against the run's board; it's checked there
    /// again as it's written.
    Board(BoardCall),
}

/// A run being driven.
pub struct Agent {
    pub daemon: Arc<Daemon>,
    pub host: Arc<FactoryHost>,
    pub run: Run,
    pub control: Arc<RunControl>,
    pub loaded: Arc<Loaded>,
    /// `claude`, or a stand-in for it.
    pub claude: PathBuf,
    /// Whether the run's session was started before, so it's resumed.
    pub resumes: bool,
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
    /// The run's slots, given back while it waits for you.
    pub slots: Option<super::Slots>,
    /// Time this drive spent waiting for you, which isn't running time.
    pub held: std::time::Duration,
    /// Time spent running before this drive.
    pub running_before_ms: i64,
    pub drive_started: std::time::Instant,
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
                (forge_llm::Role::Assistant, _) => {
                    open.extend(m.tool_calls.iter().enumerate().map(|(j, c)| (i, j, c)));
                }
                (forge_llm::Role::Tool, Some(id)) => {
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
            return Ok(Settled::Answered { text, ok });
        }

        let settle = match self.gated(&key, &call).await? {
            Gate::Now(settle) => *settle,
            Gate::Wait => return Ok(Settled::Asked),
            Gate::Asking(child) => return Ok(Settled::Asking(child)),
        };
        let (args, summary, side_effect, decision) = match &settle {
            Settle::Done(outcome) => (
                call.arguments.clone(),
                tools::questions::summary(
                    &Call::parse(&call.name, &call.arguments)
                        .map_or_else(|_| call.name.clone(), |c| c.summary()),
                    outcome,
                ),
                true,
                None,
            ),
            Settle::Go(go) => (
                go.args.clone(),
                go.call.summary(),
                go.call.tool().side_effect(),
                Some(go.decision.clone()),
            ),
            Settle::Refuse { decision, .. } => (
                call.arguments.clone(),
                format!("{} (refused)", shorten(&call.name, 60)),
                false,
                decision.clone(),
            ),
            Settle::Own(own) => {
                let parsed = Call::Own(own.clone());
                (
                    call.arguments.clone(),
                    parsed.summary(),
                    parsed.tool().side_effect(),
                    None,
                )
            }
        };
        // A summary quotes the call (a memory's text, a card's title), so
        // it's kept and shown without secrets (spec §16.2), like a result.
        let summary = self.secrets().await.redact(&summary).into_owned();
        let (run_id, subject, tool) = (
            self.run.id.clone(),
            format!("run:{}", self.run.number),
            shorten(&call.name, 60),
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

        let outcome = match settle {
            Settle::Go(go) => self.execute(*go, step.n).await,
            Settle::Refuse { text, .. } => Outcome::refused(text),
            Settle::Own(own) => self.own(own).await,
            Settle::Done(outcome) => outcome,
        };
        let (text, ok) = self.answer(Some(step), &call, outcome).await?;
        Ok(Settled::Answered { text, ok })
    }

    /// What the gate decides for a call the model made: the bot's own
    /// tools need no permission, a question is settled by itself, and the
    /// rest are decided by the rules or your answer.
    async fn gated(&mut self, key: &str, call: &ToolCall) -> Result<Gate, StoreError> {
        Ok(match Call::parse(&call.name, &call.arguments) {
            // A run that answers a question only reads (spec §5.5).
            Ok(parsed)
                if self.run.mode == RunMode::Question
                    && !tools::questions::answer_only(parsed.tool()) =>
            {
                Gate::now(Settle::Refuse {
                    text: tools::questions::ANSWER_ONLY.into(),
                    decision: None,
                })
            }
            Ok(Call::Own(own)) => Gate::now(Settle::Own(own)),
            Ok(Call::Ask(args)) => self.question(key, &args).await?,
            Ok(parsed) => self.gate(key, call, parsed).await?,
            Err(why) => Gate::now(Settle::Refuse {
                text: why,
                decision: None,
            }),
        })
    }

    /// Decide a checked call: by the rules in force, or by your answer to
    /// this very call. An answer covers only the call it was asked for; a
    /// `never` refuses without asking, even after an answer, and a denial
    /// refuses even if the rules now allow the call.
    async fn gate(&self, key: &str, raw: &ToolCall, call: Call) -> Result<Gate, StoreError> {
        let (approval, call, args, edited) = self.answered(key, raw, call).await?;
        let rules = permits::for_run(&self.host, &self.loaded.factory, &self.run).await?;
        let decided = match self.decide(&call, &rules).await? {
            Ok(d) => d,
            Err(text) => {
                return Ok(Gate::now(Settle::Refuse {
                    text: if edited {
                        format!("You changed the command, and it can't run: {text}")
                    } else {
                        text
                    },
                    decision: None,
                }));
            }
        };
        // The decision is shown in the log: no secrets in its target.
        let target = self.secrets().await.redact(&decided.target).into_owned();
        let mut decision = permission_decisions::Decision {
            run_id: self.run.id.clone(),
            call_key: key.to_string(),
            capability: decided.capability,
            target,
            // The rules' verdict; your answer, if any, replaces it below.
            outcome: match decided.check {
                Check::Allow => Verdict::Allow,
                Check::Deny(_) => Verdict::Deny,
                Check::Ask(_) => Verdict::Ask,
            },
            matched_rule: decided.rule.clone(),
            source: decided.source.map(DecidedBy::Rule),
            approval_id: approval.as_ref().map(|a| a.id),
        };
        let go = |decision: permission_decisions::Decision| {
            Ok(Gate::now(Settle::Go(Box::new(Go {
                call: call.clone(),
                args: args.clone(),
                ready: decided.ready.clone(),
                edited,
                decision,
                hooks: rules.hooks(),
            }))))
        };
        // A `never` refuses even after an answer, and your denial of this
        // call stands even if the rules came to allow it while it waited.
        match (&decided.check, approval.map(|a| a.status)) {
            (Check::Deny(text), _) => Ok(Gate::now(Settle::Refuse {
                text: text.clone(),
                decision: Some(decision),
            })),
            (_, Some(ApprovalStatus::Rejected)) => {
                decision.outcome = Verdict::Deny;
                decision.source = Some(DecidedBy::You);
                decision.matched_rule = None;
                Ok(Gate::now(Settle::Refuse {
                    text: "You denied this; nothing was run. Don't try it another way; \
                           ask in the chat if you need it."
                        .into(),
                    decision: Some(decision),
                }))
            }
            (Check::Allow, _) => go(decision),
            (Check::Ask(asking), None) => {
                let asked = Asked {
                    key,
                    call: &call,
                    decided: &decided,
                    asking,
                    rules: &rules,
                };
                self.ask(asked, decision).await?;
                Ok(Gate::Wait)
            }
            (Check::Ask(_), Some(ApprovalStatus::Pending)) => Ok(Gate::Wait),
            (Check::Ask(_), Some(ApprovalStatus::Approved)) => {
                decision.outcome = Verdict::Allow;
                decision.source = Some(DecidedBy::You);
                decision.matched_rule = None;
                go(decision)
            }
            (Check::Ask(_), Some(ApprovalStatus::Expired | ApprovalStatus::Superseded)) => {
                Ok(Gate::now(Settle::Refuse {
                    text: "This ask was closed without an answer; nothing was run.".into(),
                    decision: None,
                }))
            }
        }
    }

    /// Your answer to this call, if you gave one, and the call as it then
    /// runs: with your edited command in place of the bot's, checked like
    /// any other.
    async fn answered(
        &self,
        key: &str,
        raw: &ToolCall,
        call: Call,
    ) -> Result<(Option<approvals::Approval>, Call, String, bool), StoreError> {
        let k = key.to_string();
        let approval = self
            .host
            .store
            .read(move |c| approvals::by_call(c, &k))
            .await?;
        let approved = approval
            .as_ref()
            .filter(|a| a.status == ApprovalStatus::Approved);
        let edit = approved
            .and_then(|a| a.resolution.as_ref())
            .and_then(|r| r.command.clone());
        Ok(match (call, edit) {
            (Call::Command(mut a), Some(edited)) => {
                a.command = edited;
                let args = edited_args(&raw.arguments, &a.command);
                (approval, Call::Command(a), args, true)
            }
            (call, _) => (approval, call, raw.arguments.clone(), false),
        })
    }

    /// Check a call where it would act (on disk: paths, redirects, the
    /// stale-write check; on the board: its card and limits) and decide it
    /// by the rules. The inner error refuses it outright, before any ask.
    async fn decide(
        &self,
        call: &Call,
        rules: &RuleSet,
    ) -> Result<Result<Decided, String>, StoreError> {
        let (memory, rules) = (self.memory.clone(), rules.clone());
        let checked = match (call, self.workspace.clone()) {
            (Call::Board(b), _) => return self.decide_board(b, &rules).await,
            // Never decided by rules: `settle` runs them as the bot's own,
            // and settles questions itself.
            (Call::Own(_) | Call::Ask(_), _) => return Ok(Err(NOT_DECIDED.into())),
            (_, None) => return Ok(Err(NO_PROJECT.into())),
            (Call::Command(args), Some(ws)) => {
                let args = args.clone();
                let tainted = self.tainted().await?;
                tokio::task::spawn_blocking(move || {
                    decide_command(&args, &ws, &memory, &rules, tainted)
                })
                .await
            }
            (Call::File(file), Some(ws)) => {
                let file = file.clone();
                tokio::task::spawn_blocking(move || decide_file(&file, &ws, &memory, &rules)).await
            }
        };
        Ok(checked.unwrap_or_else(|e| {
            tracing::error!(run = self.run.number, error = %e, "a check panicked");
            Err("The call can't be checked; Forge logged why.".into())
        }))
    }

    /// Ask you about a call: store the ask, set the run waiting and say so
    /// in its channel, in one transaction. The run's task then ends; your
    /// answer starts it again.
    async fn ask(
        &self,
        asked: Asked<'_>,
        mut decision: permission_decisions::Decision,
    ) -> Result<(), StoreError> {
        let Asked {
            key,
            call,
            decided,
            asking,
            rules,
        } = asked;
        let secrets = self.secrets().await;
        let (target, keep) = self.asked(decided, asking, rules, &secrets);
        let reason = match call {
            Call::Command(a) => a.reason.as_deref(),
            Call::Board(b) => b.reason(),
            Call::File(_) | Call::Own(_) | Call::Ask(_) => None,
        };
        let mut ask = PermissionAsk {
            tool: call.tool().name().to_string(),
            target,
            reason: reason.map(|r| shorten(r.trim(), MAX_REASON)),
            keep,
        };
        let (run_id, bot, channel, key) = (
            self.run.id.clone(),
            self.run.bot.clone(),
            self.run.channel.clone(),
            key.to_string(),
        );
        let subject = format!("run:{}", self.run.number);
        let notice_id = self.daemon.ids.new_uuid().to_string();
        let approval = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                // A run that has read untrusted content can't widen its
                // permissions (spec §16.1): read here, where the ask is.
                if runs::tainted(tx.conn(), &run_id)? {
                    ask.keep = Keep::OnlyOnce(asks::TAINTED.into());
                }
                let stored = Ask::Permission(ask.clone());
                let approval = approvals::ask(
                    tx,
                    approvals::NewApproval {
                        ask: &stored,
                        run_id: Some(&run_id),
                        call_key: Some(&key),
                        requested_by: &bot,
                        channel: Some(&channel),
                    },
                )?;
                decision.approval_id = Some(approval.id);
                permission_decisions::record(tx, &subject, &decision)?;
                runs::set_status(
                    tx,
                    &run_id,
                    RunStatus::Waiting,
                    Some(WaitReason::Permission),
                    None,
                )?;
                // It quotes the bot's command and reason: bot trust.
                let what = asks::asking(&bot, &ask);
                let text = secrets
                    .redact(&asks::asked(&what, approval.id, &ask))
                    .into_owned();
                let about = Notice::Asks {
                    id: approval.id,
                    what: secrets.redact(&what).into_owned(),
                };
                let run = Some(run_id.as_str());
                post_approval_notice(tx, &notice_id, &channel, &text, run, "bot", &about)?;
                Ok(approval)
            })
            .await?;
        tracing::info!(
            run = self.run.number,
            approval = approval.id,
            "run asks for permission"
        );
        Ok(())
    }

    /// What an ask is about, and what an `always` answer would keep.
    fn asked(
        &self,
        decided: &Decided,
        asking: &[String],
        rules: &RuleSet,
        secrets: &Redactor,
    ) -> (AskTarget, Keep) {
        match &decided.ready {
            Ready::File(f) => (
                AskTarget::File {
                    op: f.op(),
                    path: decided.target.clone(),
                },
                asks::keepable(Asking::Action(Action::File(f.op())), rules, secrets),
            ),
            Ready::Command(p) => (
                AskTarget::Command {
                    line: p.line.to_string(),
                    asking: asking.to_vec(),
                    cwd: p.cwd.display().to_string(),
                },
                asks::keepable(
                    Asking::Command {
                        line: &p.line,
                        asking,
                    },
                    rules,
                    secrets,
                ),
            ),
            Ready::Board(b) => (
                board::ask_target(b, self.run.project.as_deref(), secrets),
                asks::keepable(Asking::Action(Action::Board(b.action())), rules, secrets),
            ),
        }
    }

    /// Run a call the gate let through.
    async fn execute(&self, go: Go, step: i64) -> Outcome {
        let mut outcome = match (go.ready, self.workspace.clone()) {
            // Written with its result (see `answer`).
            (Ready::Board(call), _) => return self.board_write(call),
            (_, None) => return Outcome::refused(NO_PROJECT),
            (Ready::Command(prepared), Some(ws)) => {
                let env = match self.bot() {
                    Ok(bot) => self.command_env(bot).await,
                    Err(e) => return Outcome::refused(e.to_string()),
                };
                let cx = tools::command::Context {
                    workspace: &ws,
                    env,
                    timeout: std::time::Duration::from_millis(self.budget.limits.tool_timeout_ms),
                    stop: self.control.token.clone(),
                    hooks: go.hooks,
                    snapshot_prefix: format!("{}-{step}", self.run.id),
                    secrets: self.secrets().await,
                };
                tools::command::run(&prepared, cx).await
            }
            (Ready::File(call), Some(ws)) => {
                let memory = self.memory.clone();
                let secrets = self.secrets().await;
                match tokio::task::spawn_blocking(move || {
                    tools::run_file_tool(&call, &ws, &memory, &secrets)
                })
                .await
                {
                    Ok(outcome) => outcome,
                    Err(e) => {
                        tracing::error!(run = self.run.number, error = %e, "a tool panicked");
                        Outcome::refused("The tool failed unexpectedly; Forge logged it.")
                    }
                }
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

    /// The environment a command gets: the base variables and the ones its
    /// bot lists, taken from your login environment. Nothing else.
    async fn command_env(&self, bot: &Bot) -> Vec<(String, String)> {
        let login = self.daemon.login_env().await;
        login_env::for_command(&login, &bot.config.permissions.env)
    }

    /// Store a call's result: make its board write, finish its step, record
    /// the file it touched, and add the result to the conversation, in one
    /// transaction. Every tool result reaches the model, the journal and
    /// the log through here.
    async fn answer(
        &mut self,
        step: Option<Started>,
        call: &ToolCall,
        outcome: Outcome,
    ) -> Result<(String, bool), StoreError> {
        // Nothing a tool returns reaches the model, the journal or the log
        // before secrets are removed from it (spec §16.2).
        let secrets = self.secrets().await;
        let number = self.run.number;
        let (run_id, subject, project) = (
            self.run.id.clone(),
            format!("run:{}", self.run.number),
            self.run.project.clone(),
        );
        let (call_id, said, worked) = (call.id.clone(), outcome.text.clone(), outcome.ok);
        let (change, write) = (outcome.change.clone(), outcome.write.clone());
        let snapshots = outcome.snapshots.clone();
        let ids = Arc::clone(&self.daemon.ids);
        let (result, ok) = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                // Written with its result, so once or not at all (§16.4).
                let (said, ok) = match &write {
                    Some(Write::Board(w)) => tools::board::apply(tx, ids.as_ref(), w, &secrets)?,
                    Some(Write::SkillChange(p)) => tools::skills::put(tx, p)?,
                    Some(Write::Memory(m)) => tools::memory::put(tx, m)?,
                    Some(Write::Note(n)) => tools::notes::put(tx, n)?,
                    Some(Write::Answer(child)) => {
                        tools::questions::put(tx, &run_id, child)?;
                        (said, worked)
                    }
                    None => (said, worked),
                };
                let message = ChatMessage::tool_result(call_id, secrets.redact(&said).into_owned());
                let status = if ok {
                    StepStatus::Finished
                } else {
                    StepStatus::Failed
                };
                if let Some(step) = step {
                    steps::finish(tx, &run_id, step.n, status, Some(&message.content))?;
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
                    file_changes::record(
                        tx,
                        NewFileChange {
                            run_id: &run_id,
                            run_subject: &subject,
                            project: project.as_deref(),
                            path: &c.path,
                            op: c.op,
                            before_hash: c.before.as_deref(),
                            after_hash: c.after.as_deref(),
                        },
                    )?;
                }
                for snap in &snapshots {
                    let repo = snap.repo.display().to_string();
                    git_snapshots::record(
                        tx,
                        &snap.to_store(&repo, Some(&run_id), project.as_deref()),
                    )?;
                }
                journal::append(tx, &run_id, &message)?;
                Ok((message, ok))
            })
            .await?;
        if let Some(c) = &outcome.change {
            self.memory.remember(c);
        }
        let text = result.content.clone();
        self.conversation.push(result);
        Ok((text, ok))
    }

    /// What to remove from text this run shows: secrets forged knows and
    /// the project's `.env` values. Built again each time, since a command
    /// may have changed a `.env` file.
    /// Whether the run has read untrusted content by now (spec §16.1).
    async fn tainted(&self) -> Result<bool, StoreError> {
        let id = self.run.id.clone();
        self.host.store.read(move |c| runs::tainted(c, &id)).await
    }

    async fn secrets(&self) -> Redactor {
        redaction::redactor(&self.daemon, self.workspace.as_ref().map(Workspace::root)).await
    }

    /// The tools offered: the file and command tools only with a project
    /// folder, the board tools always (the factory's board has no folder),
    /// and none the bot may never use.
    pub(super) async fn tool_specs(&self) -> Result<Vec<ToolSpec>, StoreError> {
        let in_project = self.workspace.is_some();
        let has_skills = self.bot().is_ok_and(|b| !b.skills.is_empty());
        let rules = permits::for_run(&self.host, &self.loaded.factory, &self.run).await?;
        Ok(Tool::ALL
            .into_iter()
            .filter(|t| match t.access() {
                Access::Files(op) => in_project && !rules.never(Action::File(op)),
                Access::Command => in_project,
                Access::Board(action) => !rules.never(Action::Board(action)),
                Access::Skills => has_skills,
                Access::Own => true,
                Access::Ask => self.run.depth < tools::questions::MAX_DEPTH,
            })
            // A run that answers a question only reads (spec §5.5).
            .filter(|t| self.run.mode != RunMode::Question || tools::questions::answer_only(*t))
            .map(Tool::spec)
            .collect())
    }

    /// Run one of the bot's own tools: read one of its skills, from the
    /// factory folder as it is now, propose a change to it, or save a
    /// memory.
    async fn own(&self, call: OwnCall) -> Outcome {
        let call = match call {
            OwnCall::Skill(call) => call,
            OwnCall::SaveMemory(args) => {
                let secrets = self.secrets().await;
                return tools::memory::save(&args, &self.run.bot, &self.run.id, &secrets);
            }
            OwnCall::LeaveNote(args) => {
                let secrets = self.secrets().await;
                let by = tools::notes::Sender {
                    bot: &self.run.bot,
                    run_id: &self.run.id,
                    bots: self
                        .loaded
                        .factory
                        .bots
                        .keys()
                        .map(forge_core::Slug::as_str)
                        .collect(),
                };
                return tools::notes::leave(&args, &by, &secrets);
            }
        };
        let skills = match self.bot() {
            Ok(bot) => bot.skills.clone(),
            Err(e) => return Outcome::refused(e.to_string()),
        };
        let (root, secrets) = (self.host.path.clone(), self.secrets().await);
        let by = tools::skills::Proposer {
            bot: self.run.bot.clone(),
            run_id: self.run.id.clone(),
            channel: self.run.channel.clone(),
            notice_id: self.daemon.ids.new_uuid().to_string(),
        };
        tokio::task::spawn_blocking(move || match call {
            SkillCall::Read(args) => tools::skills::read(&root, &skills, &args, &secrets),
            SkillCall::Propose(args) => tools::skills::propose(&root, &skills, &args, by, &secrets),
        })
        .await
        .unwrap_or_else(|e| {
            tracing::error!(run = self.run.number, error = %e, "a tool panicked");
            Outcome::refused("The tool failed unexpectedly; Forge logged it.")
        })
    }

    /// The model the bot runs; `None` is Claude Code's default.
    pub(super) fn model(&self) -> Option<String> {
        let bot = self.bot().ok()?;
        context::model(&self.loaded.factory, bot)
    }
}

/// Check and decide a command line. Blocking: file system work.
fn decide_command(
    args: &CommandArgs,
    ws: &Workspace,
    memory: &FileMemory,
    rules: &RuleSet,
    tainted: bool,
) -> Result<Decided, String> {
    let prepared = tools::command::prepare(args, ws)?;
    let (check, decision) = tools::command::check(&prepared.line, rules);
    // A run that has read untrusted content asks before it sends anything
    // outside (spec §16.1).
    let check = if tainted {
        tools::command::tainted_check(check, &prepared.line)
    } else {
        check
    };
    // Like a file tool: a `never` first, then the stale-write check.
    if !matches!(check, Check::Deny(_)) {
        tools::command::check_redirect_writes(&prepared.line, ws, memory)?;
        // Before any ask; the runner checks them again.
        runner::check_git_files(&prepared.line, ws, &prepared.cwd)
            .map_err(|why| format!("{why}; nothing was run."))?;
    }
    // The rule that decided: the refusing one, else the first.
    let deciding = decision
        .segments
        .iter()
        .find(|s| s.verdict == Verdict::Deny)
        .or_else(|| decision.segments.first());
    Ok(Decided {
        check,
        capability: Capability::Command,
        target: prepared.line.to_string(),
        rule: deciding.and_then(|s| s.rule.clone()),
        source: deciding.and_then(|s| s.source),
        ready: Ready::Command(prepared),
    })
}

/// Check and decide a file call. Blocking: file system work.
fn decide_file(
    file: &FileCall,
    ws: &Workspace,
    memory: &FileMemory,
    rules: &RuleSet,
) -> Result<Decided, String> {
    let op = file.op();
    let decision = rules.decide(Action::File(op));
    let check = match decision.verdict {
        Verdict::Deny => Check::Deny(format!(
            "This bot may never {op} files (set in {}).",
            decision.source.map_or("its rules", RuleSource::place)
        )),
        verdict => {
            tools::check_file_call(file, ws, memory)?;
            if verdict == Verdict::Allow {
                Check::Allow
            } else {
                Check::Ask(vec![format!("{op} {}", file.path())])
            }
        }
    };
    Ok(Decided {
        check,
        capability: Capability::Files(op),
        target: file.path().to_string(),
        rule: None,
        source: decision.source,
        ready: Ready::File(file.clone()),
    })
}

/// The call's arguments with your edited command in place, as stored with
/// its step.
fn edited_args(original: &str, command: &str) -> String {
    let mut args: serde_json::Value =
        serde_json::from_str(original).unwrap_or_else(|_| serde_json::json!({}));
    args["command"] = serde_json::Value::String(command.to_string());
    args["edited_by_you"] = serde_json::Value::Bool(true);
    args.to_string()
}

/// At most `max` characters of a name the model gave.
fn shorten(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_is_stored_as_what_ran() {
        let args = edited_args(
            r#"{"command":"cargo test","reason":"r"}"#,
            "cargo test -p a",
        );
        let v: serde_json::Value = serde_json::from_str(&args).unwrap();
        assert_eq!(v["command"], "cargo test -p a");
        assert_eq!(v["reason"], "r");
        assert_eq!(v["edited_by_you"], true);
    }
}
