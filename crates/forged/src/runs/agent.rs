//! The agent loop (spec §7.4): a model turn, then each tool it called, then
//! the next turn, until the bot answers without calling a tool.
//!
//! Every model call and every tool call is a journaled step: written as
//! started before it runs, and finished in the same transaction as the
//! message it adds to the run's conversation. So after a crash every call
//! the model made either has its result stored, or has a step left `unknown`
//! (it was running), or has no step (it never started). A resumed run runs
//! the last kind, and tells the model about the second instead of running
//! it again.

use super::{RunControl, StopKind, journal};
use crate::asks;
use crate::context;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_notice_as};
use crate::permits;
use crate::redaction;
use crate::tools::command::{Check, Prepared};
use crate::tools::{self, Access, Call, FileMemory, Outcome, Tool};
use crate::workspace::Workspace;
use forge_core::approval::{ApprovalKind, ApprovalStatus};
use forge_core::budget::{Next, RunBudget};
use forge_core::config::Bot;
use forge_core::permissions::{RuleSet, RuleSource, Verdict};
use forge_core::redact::Redactor;
use forge_core::run::{RunStatus, StepKind, StepStatus, WaitReason};
use forge_llm::{ChatMessage, Completion, LlmError, Provider, ToolCall, ToolSpec};
use forge_proto::{PermissionAsk, RunDelta};
use forge_store::file_changes::{self, NewFileChange};
use forge_store::messages::{self, NewMessage};
use forge_store::runs::{self, Run};
use forge_store::steps::{self, NewStep};
use forge_store::{StoreError, approvals, git_snapshots, permission_decisions};
use std::sync::Arc;
use tokio::sync::mpsc;

/// What the model is told about a call that was running when Forge stopped.
pub const UNKNOWN_OUTCOME: &str =
    "Forge stopped while this was running; check the state before retrying.";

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

/// What the gate decided for a call.
enum Gate {
    Go(Box<Go>),
    /// Refused; the text is what the model is told.
    Refuse {
        text: String,
        decision: Option<permission_decisions::Decision>,
    },
    /// Asked you; the run waits.
    Wait,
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
    /// A command, parsed and checked where it runs.
    prepared: Option<Prepared>,
    /// Whether you changed the command before allowing it.
    edited: bool,
    decision: permission_decisions::Decision,
    /// Whether git hooks may run for it.
    hooks: bool,
}

/// A call checked where it would act and decided by the rules.
struct Decided {
    check: Check,
    /// `command` or `files.<op>`, and the line or path.
    capability: String,
    target: String,
    rule: Option<String>,
    source: Option<RuleSource>,
    prepared: Option<Prepared>,
}

/// A run being driven.
pub struct Agent {
    pub daemon: Arc<Daemon>,
    pub host: Arc<FactoryHost>,
    pub run: Run,
    pub control: Arc<RunControl>,
    pub loaded: Arc<Loaded>,
    pub provider: Arc<dyn Provider>,
    /// Where the tools work; without one, no tools are offered.
    pub workspace: Option<Workspace>,
    /// The run's conversation, as stored: message `i` has number `i + 1`.
    pub conversation: Vec<ChatMessage>,
    pub memory: FileMemory,
    /// Tool calls taken so far.
    pub tool_calls: u32,
    /// The budgets in force (spec §7.3).
    pub budget: RunBudget,
    /// Tokens spent so far, in and out.
    pub tokens_used: u64,
    /// Time spent running before this drive.
    pub running_before_ms: i64,
    pub drive_started: std::time::Instant,
}

impl Agent {
    /// Drive the run to its end, or until it waits.
    pub async fn run(mut self) -> Result<End, StoreError> {
        let end = loop {
            match self.step().await {
                Ok(Some(end)) => break Ok(end),
                Ok(None) => {}
                Err(e) => break Err(e),
            }
        };
        self.save_running_time().await?;
        end
    }

    /// One step: settle the next call the model made, or take a model turn.
    async fn step(&mut self) -> Result<Option<End>, StoreError> {
        if self.control.is_stopped() {
            return Ok(Some(End::Stopped {
                kind: self.control.stop_kind(),
                step: None,
            }));
        }
        let next = self.next_unanswered();
        let spends = if next.is_some() {
            Next::ToolCall
        } else {
            Next::ModelTurn
        };
        if let Some(end) = self.check_budget(spends).await? {
            return Ok(Some(end));
        }
        match next {
            Some((key, call)) => self.settle(key, call).await,
            None => self.model_turn().await,
        }
    }

    fn bot(&self) -> Result<&Bot, StoreError> {
        self.loaded
            .factory
            .bots
            .get(self.run.bot.as_str())
            .ok_or_else(|| StoreError::Conflict(format!("the bot `{}` is gone", self.run.bot)))
    }

    /// The first call of the last model turn that has no result yet, with
    /// its idempotency key: the run, the turn's message number and the
    /// call's place in it. Forge makes the key, so a provider that reuses
    /// call ids can't make two calls look like one.
    fn next_unanswered(&self) -> Option<(String, ToolCall)> {
        let (i, turn) = self
            .conversation
            .iter()
            .enumerate()
            .rev()
            .find(|(_, m)| m.role == forge_llm::Role::Assistant)?;
        let answered = self.conversation.len() - i - 1;
        let call = turn.tool_calls.get(answered)?;
        let key = format!("{}/{}/{answered}", self.run.id, i + 1);
        Some((key, call.clone()))
    }

    /// Give one tool call its result: run it, refuse it, ask you about it,
    /// or after a crash, say what happened to it.
    async fn settle(&mut self, key: String, call: ToolCall) -> Result<Option<End>, StoreError> {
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
            self.answer(None, &call, Outcome::refused(text)).await?;
            return Ok(None);
        }

        let gate = match Call::parse(&call.name, &call.arguments) {
            Ok(parsed) => self.gate(&key, &call, parsed).await?,
            Err(why) => Gate::Refuse {
                text: why,
                decision: None,
            },
        };
        let (args, summary, side_effect, decision) = match &gate {
            Gate::Wait => return Ok(Some(End::Waiting)),
            Gate::Go(go) => (
                go.args.clone(),
                go.call.summary(),
                go.call.tool().side_effect(),
                Some(go.decision.clone()),
            ),
            Gate::Refuse { decision, .. } => (
                call.arguments.clone(),
                format!("{} (refused)", shorten(&call.name, 60)),
                false,
                decision.clone(),
            ),
        };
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
                steps::start(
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
                )
            })
            .await?;
        self.tool_calls += 1;

        let outcome = match gate {
            Gate::Go(go) => self.execute(*go, step).await,
            Gate::Refuse { text, .. } => Outcome::refused(text),
            Gate::Wait => unreachable!("returned above"),
        };
        self.answer(Some(step), &call, outcome).await?;
        Ok(None)
    }

    /// Decide a checked call: by the rules in force, or by your answer to
    /// this very call. An answer covers only the call it was asked for; a
    /// `never` refuses without asking, even after an answer.
    async fn gate(&self, key: &str, raw: &ToolCall, call: Call) -> Result<Gate, StoreError> {
        let Some(ws) = self.workspace.clone() else {
            return Ok(Gate::Refuse {
                text: "This run has no project folder to work in; link one with \
                       `forge project link`."
                    .into(),
                decision: None,
            });
        };
        let (approval, call, args, edited) = self.answered(key, raw, call).await?;
        let rules = permits::for_run(&self.host, &self.loaded.factory, &self.run).await?;
        let decided = match self.decide(&call, &ws, &rules).await {
            Ok(d) => d,
            Err(text) => {
                return Ok(Gate::Refuse {
                    text: if edited {
                        format!("You changed the command, and it can't run: {text}")
                    } else {
                        text
                    },
                    decision: None,
                });
            }
        };
        // The decision is shown in the log: no secrets in its target.
        let target = self.secrets().await.redact(&decided.target).into_owned();
        let mut decision = permission_decisions::Decision {
            run_id: self.run.id.clone(),
            call_key: key.to_string(),
            capability: decided.capability.clone(),
            target,
            outcome: String::new(),
            matched_rule: decided.rule.clone(),
            source: decided.source.map(|s| s.as_str().to_string()),
            approval_id: approval.as_ref().map(|a| a.id),
        };
        let go = |decision: permission_decisions::Decision| {
            Ok(Gate::Go(Box::new(Go {
                call: call.clone(),
                args: args.clone(),
                prepared: decided.prepared.clone(),
                edited,
                decision,
                hooks: rules.hooks_on(),
            })))
        };
        match &decided.check {
            Check::Allow => {
                decision.outcome = "allow".into();
                go(decision)
            }
            Check::Deny(text) => {
                decision.outcome = "deny".into();
                Ok(Gate::Refuse {
                    text: text.clone(),
                    decision: Some(decision),
                })
            }
            Check::Ask(asking) => match approval.map(|a| a.status) {
                None => {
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
                Some(ApprovalStatus::Pending) => Ok(Gate::Wait),
                Some(ApprovalStatus::Approved) => {
                    decision.outcome = "allow".into();
                    decision.source = Some("you".into());
                    decision.matched_rule = None;
                    go(decision)
                }
                Some(ApprovalStatus::Rejected) => {
                    decision.outcome = "deny".into();
                    decision.source = Some("you".into());
                    decision.matched_rule = None;
                    Ok(Gate::Refuse {
                        text: "You denied this; nothing was run. Don't try it another way; \
                               ask in the chat if you need it."
                            .into(),
                        decision: Some(decision),
                    })
                }
                Some(ApprovalStatus::Expired | ApprovalStatus::Superseded) => Ok(Gate::Refuse {
                    text: "This ask was closed without an answer; nothing was run.".into(),
                    decision: None,
                }),
            },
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
        let edit = match approved.and_then(|a| a.resolution.as_deref()) {
            Some(json) => {
                serde_json::from_str::<asks::Resolution>(json)
                    .map_err(|e| StoreError::Conflict(format!("a stored answer is bad: {e}")))?
                    .command
            }
            None => None,
        };
        Ok(match (call, edit) {
            (Call::RunCommand(mut a), Some(edited)) => {
                a.command = edited;
                let args = edited_args(&raw.arguments, &a.command);
                (approval, Call::RunCommand(a), args, true)
            }
            (call, _) => (approval, call, raw.arguments.clone(), false),
        })
    }

    /// Check a call where it would act (paths, redirects, the stale-write
    /// check) and decide it by the rules. The error refuses it outright,
    /// before any ask.
    async fn decide(
        &self,
        call: &Call,
        ws: &Workspace,
        rules: &RuleSet,
    ) -> Result<Decided, String> {
        let (call, ws, memory) = (call.clone(), ws.clone(), self.memory.clone());
        let rules = rules.clone();
        let checked =
            tokio::task::spawn_blocking(move || decide_call(&call, &ws, &memory, &rules)).await;
        checked.unwrap_or_else(|e| {
            tracing::error!(run = self.run.number, error = %e, "a check panicked");
            Err("The call can't be checked; Forge logged why.".into())
        })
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
        let file_op = match call.tool().access() {
            Access::Files(op) => Some(op),
            Access::Command => None,
        };
        let line = decided.prepared.as_ref().map(|p| &p.line);
        let secrets = self.secrets().await;
        let (kept, only_once) = match asks::keepable(line, file_op, asking, rules, &secrets) {
            Ok(kept) => (kept, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        let ask = PermissionAsk {
            tool: call.tool().name().to_string(),
            command: line.map(ToString::to_string),
            asking: asking.to_vec(),
            file_op: file_op.map(|op| op.as_str().to_string()),
            path: file_op.map(|_| decided.target.clone()),
            cwd: decided.prepared.as_ref().map_or_else(
                || {
                    self.workspace
                        .as_ref()
                        .map(|w| w.root().display().to_string())
                        .unwrap_or_default()
                },
                |p| p.cwd.display().to_string(),
            ),
            reason: match call {
                Call::RunCommand(a) => a.reason.as_deref().map(|r| shorten(r.trim(), MAX_REASON)),
                _ => None,
            },
            rules: kept,
            only_once,
        };
        let payload = serde_json::to_string(&ask)
            .map_err(|e| StoreError::Conflict(format!("the ask can't be stored: {e}")))?;
        decision.outcome = "ask".into();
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
                let approval = approvals::ask(
                    tx,
                    approvals::NewApproval {
                        kind: ApprovalKind::Permission,
                        run_id: Some(&run_id),
                        call_key: Some(&key),
                        requested_by: &bot,
                        channel: Some(&channel),
                        payload: &payload,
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
                let text = secrets
                    .redact(&asks::asked(&bot, approval.id, &ask))
                    .into_owned();
                post_notice_as(tx, &notice_id, &channel, &text, Some(&run_id), "bot")?;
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

    /// Run a call the gate let through.
    async fn execute(&self, go: Go, step: i64) -> Outcome {
        let Some(ws) = self.workspace.clone() else {
            return Outcome::refused("This run has no project folder to work in.");
        };
        let mut outcome = match (&go.call, &go.prepared) {
            (Call::RunCommand(_), Some(prepared)) => {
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
                tools::command::run(prepared, cx).await
            }
            (Call::RunCommand(_), None) => Outcome::refused("The command wasn't checked."),
            (call, _) => {
                let (call, memory) = (call.clone(), self.memory.clone());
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
        let listed = &bot.config.permissions.env;
        login
            .iter()
            .filter(|(name, _)| {
                tools::command::BASE_ENV.contains(&name.as_str()) || listed.contains(name)
            })
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    }

    /// Store a call's result: finish its step, record the file it touched,
    /// and add the result to the conversation, in one transaction. Every
    /// tool result reaches the model, the journal and the log through here.
    async fn answer(
        &mut self,
        step: Option<i64>,
        call: &ToolCall,
        outcome: Outcome,
    ) -> Result<(), StoreError> {
        // Nothing a tool returns reaches the model, the journal or the log
        // before secrets are removed from it (spec §16.2).
        let secrets = self.secrets().await;
        let result =
            ChatMessage::tool_result(call.id.clone(), secrets.redact(&outcome.text).into_owned());
        let number = self.run.number;
        let (run_id, subject, project) = (
            self.run.id.clone(),
            format!("run:{}", self.run.number),
            self.run.project.clone(),
        );
        let (message, change) = (result.clone(), outcome.change.clone());
        let snapshots = outcome.snapshots.clone();
        let status = if outcome.ok {
            StepStatus::Finished
        } else {
            StepStatus::Failed
        };
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                if let Some(n) = step {
                    steps::finish(tx, &run_id, n, status, Some(&message.content))?;
                    // The log's line for it (spec §10.4).
                    let done = steps::get(tx.conn(), &run_id, n)?;
                    let summary = done.as_ref().and_then(|s| s.summary.as_deref());
                    let data = serde_json::json!({
                        "run_id": run_id,
                        "run": number,
                        "step": n,
                        "tool": done.as_ref().and_then(|s| s.tool.as_deref()),
                        "summary": summary.map(|t| secrets.redact(t)),
                        "status": status.as_str(),
                    });
                    tx.event("tool.called", &subject, data)?;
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
                journal::append(tx, &run_id, &message)
            })
            .await?;
        if let Some(c) = &outcome.change {
            self.memory.remember(c);
        }
        self.conversation.push(result);
        Ok(())
    }

    /// What to remove from text this run shows: secrets forged knows and
    /// the project's `.env` values. Built again each time, since a command
    /// may have changed a `.env` file.
    async fn secrets(&self) -> Redactor {
        redaction::redactor(&self.daemon, self.workspace.as_ref().map(Workspace::root)).await
    }

    /// The tools offered: none without a workspace, and none the bot may
    /// never use.
    async fn tool_specs(&self) -> Result<Vec<ToolSpec>, StoreError> {
        if self.workspace.is_none() {
            return Ok(Vec::new());
        }
        let rules = permits::for_run(&self.host, &self.loaded.factory, &self.run).await?;
        Ok(Tool::ALL
            .into_iter()
            .filter(|t| match t.access() {
                Access::Files(op) => !rules.never_files(op),
                Access::Command => true,
            })
            .map(Tool::spec)
            .collect())
    }

    /// Ask the model for its next turn and store it.
    async fn model_turn(&mut self) -> Result<Option<End>, StoreError> {
        let tools = self.tool_specs().await?;
        let bot = self.bot()?;
        let request = context::request(&self.loaded.factory, bot, self.conversation.clone(), tools);
        let (run_id, model) = (self.run.id.clone(), request.model.clone());
        let step = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                steps::start(
                    tx,
                    NewStep {
                        run_id: &run_id,
                        kind: StepKind::ModelCall,
                        tool: None,
                        args: None,
                        side_effect: false,
                        idempotency_key: None,
                        summary: Some(&model),
                    },
                )
            })
            .await?;
        match self.stream(request).await {
            Turn::Done(completion) => self.record_turn(step, completion).await,
            Turn::Failed(e) => Ok(Some(End::Failed {
                step: Some(step),
                why: e.to_string(),
            })),
            Turn::Stopped(kind) => Ok(Some(End::Stopped {
                kind,
                step: Some(step),
            })),
        }
    }

    /// Store a model turn: its message, its usage and what it said in the
    /// channel. A turn without tool calls completes the run.
    async fn record_turn(
        &mut self,
        step: i64,
        completion: Completion,
    ) -> Result<Option<End>, StoreError> {
        let turn = ChatMessage::assistant_calling(completion.text.clone(), completion.tool_calls);
        let done = turn.tool_calls.is_empty();
        let summary = match turn.tool_calls.len() {
            0 => format!("{} characters", completion.text.chars().count()),
            n => format!(
                "{} characters, {n} tool call{}",
                completion.text.chars().count(),
                if n == 1 { "" } else { "s" }
            ),
        };
        self.tokens_used = self
            .tokens_used
            .saturating_add(completion.usage.input_tokens)
            .saturating_add(completion.usage.output_tokens);
        let usage = runs::Usage {
            tokens_in: count(completion.usage.input_tokens),
            tokens_cached: count(completion.usage.cached_tokens),
            tokens_out: count(completion.usage.output_tokens),
        };
        let said = completion.text.trim().to_string();
        let message_id = self.daemon.ids.new_uuid().to_string();
        let (run_id, bot, channel) = (
            self.run.id.clone(),
            self.run.bot.clone(),
            self.run.channel.clone(),
        );
        let stored = turn.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                steps::finish(tx, &run_id, step, StepStatus::Finished, Some(&summary))?;
                journal::append(tx, &run_id, &stored)?;
                runs::add_usage(tx, &run_id, usage)?;
                if !said.is_empty() {
                    messages::insert(
                        tx,
                        NewMessage {
                            id: &message_id,
                            channel: &channel,
                            author: &bot,
                            author_kind: "bot",
                            trust: "bot",
                            text: &said,
                            run_id: Some(&run_id),
                            visibility: messages::VISIBLE,
                        },
                    )?;
                }
                if done {
                    runs::set_status(tx, &run_id, RunStatus::Completed, None, None)?;
                }
                Ok(())
            })
            .await?;
        self.conversation.push(turn);
        tracing::debug!(run = self.run.number, done, "model turn stored");
        Ok(done.then_some(End::Completed))
    }

    /// Stream one model turn, forwarding deltas to subscribers as they arrive.
    async fn stream(&self, request: forge_llm::ChatRequest) -> Turn {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let host = &self.host;
        let run = &self.run;
        let forward = |text: String| {
            // No subscriber is fine: deltas are ephemeral; the reply is stored.
            let _ = host.deltas.send(RunDelta {
                factory: host.id.clone(),
                run: u64::try_from(run.number).unwrap_or_default(),
                run_id: run.id.clone(),
                bot: run.bot.clone(),
                channel: run.channel.clone(),
                text,
            });
        };
        let turn = self.provider.stream(request, tx);
        tokio::pin!(turn);
        loop {
            tokio::select! {
                biased;
                () = self.control.cancelled() => return Turn::Stopped(self.control.stop_kind()),
                Some(delta) = rx.recv() => forward(delta),
                result = &mut turn => {
                    while let Ok(delta) = rx.try_recv() {
                        forward(delta);
                    }
                    return match result {
                        Ok(c) => Turn::Done(c),
                        Err(e) => Turn::Failed(e),
                    };
                }
            }
        }
    }
}

/// How a model turn ended.
enum Turn {
    Done(Completion),
    Failed(LlmError),
    Stopped(StopKind),
}

/// Check and decide one call. Blocking: file system work.
fn decide_call(
    call: &Call,
    ws: &Workspace,
    memory: &FileMemory,
    rules: &RuleSet,
) -> Result<Decided, String> {
    match (call, call.tool().access()) {
        (Call::RunCommand(args), _) => {
            let prepared = tools::command::prepare(args, ws)?;
            let (check, decision) = tools::command::check(&prepared.line, rules);
            // The rule that decided: the refusing one, else the first.
            let deciding = decision
                .segments
                .iter()
                .find(|s| s.verdict == Verdict::Deny)
                .or_else(|| decision.segments.first());
            Ok(Decided {
                check,
                capability: "command".into(),
                target: prepared.line.to_string(),
                rule: deciding.and_then(|s| s.rule.clone()),
                source: deciding.and_then(|s| s.source),
                prepared: Some(prepared),
            })
        }
        (_, Access::Files(op)) => {
            let decision = rules.decide_file(op);
            let check = match decision.verdict {
                Verdict::Deny => Check::Deny(format!(
                    "This bot may never {op} files (set in {}).",
                    decision.source.map_or("its rules", RuleSource::place)
                )),
                verdict => {
                    tools::check_file_call(call, ws, memory)?;
                    if verdict == Verdict::Allow {
                        Check::Allow
                    } else {
                        Check::Ask(vec![format!("{op} {}", file_path(call))])
                    }
                }
            };
            Ok(Decided {
                check,
                capability: format!("files.{op}"),
                target: file_path(call).to_string(),
                rule: None,
                source: decision.source,
                prepared: None,
            })
        }
        (_, Access::Command) => Err("This tool isn't available.".into()),
    }
}

fn file_path(call: &Call) -> &str {
    match call {
        Call::ReadFile(a) => &a.path,
        Call::ListFiles(a) => &a.path,
        Call::WriteFile(a) => &a.path,
        Call::DeleteFile(a) => &a.path,
        Call::RunCommand(a) => &a.command,
    }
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

fn count(tokens: u64) -> i64 {
    i64::try_from(tokens).unwrap_or(i64::MAX)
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
