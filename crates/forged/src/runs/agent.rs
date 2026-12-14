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
use crate::context;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::permits;
use crate::runner;
use crate::tools::{self, Access, Call, FileMemory, Outcome, Tool};
use crate::workspace::Workspace;
use forge_core::config::Bot;
use forge_core::permissions::{FileDecision, RuleSource, Verdict};
use forge_core::run::{FileOp, RunStatus, StepKind, StepStatus};
use forge_llm::{ChatMessage, Completion, LlmError, Provider, ToolCall, ToolSpec};
use forge_proto::RunDelta;
use forge_store::StoreError;
use forge_store::file_changes::{self, NewFileChange};
use forge_store::messages::{self, NewMessage};
use forge_store::runs::{self, Run};
use forge_store::steps::{self, NewStep};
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
}

impl Agent {
    /// Drive the run to its end.
    pub async fn run(mut self) -> Result<End, StoreError> {
        loop {
            if let Some(end) = self.step().await? {
                return Ok(end);
            }
        }
    }

    /// One step: settle the next call the model made, or take a model turn.
    async fn step(&mut self) -> Result<Option<End>, StoreError> {
        if self.control.is_stopped() {
            return Ok(Some(End::Stopped {
                kind: self.control.stop_kind(),
                step: None,
            }));
        }
        match self.next_unanswered() {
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

    /// Give one tool call its result: run it, or after a crash, say what
    /// happened to it.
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

        let limit = self.loaded.factory.forge.budgets.run_tool_calls;
        if self.tool_calls >= limit {
            return Ok(Some(End::Failed {
                step: None,
                why: format!("it reached its budget of {limit} tool calls"),
            }));
        }

        let parsed = Call::parse(&call.name, &call.arguments);
        let summary = match &parsed {
            Ok(c) => c.summary(),
            Err(_) => format!("{} (refused)", shorten(&call.name, 60)),
        };
        let side_effect = parsed.as_ref().is_ok_and(|c| c.tool().side_effect());
        let (run_id, tool, args) = (
            self.run.id.clone(),
            shorten(&call.name, 60),
            call.arguments.clone(),
        );
        let step = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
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

        let outcome = match parsed {
            Ok(c) => self.execute(c).await,
            Err(why) => Outcome::refused(why),
        };
        self.answer(Some(step), &call, outcome).await?;
        Ok(None)
    }

    /// Run a checked call, if the bot may.
    async fn execute(&self, call: Call) -> Outcome {
        let Some(ws) = self.workspace.clone() else {
            return Outcome::refused(
                "This run has no project folder to work in; link one with `forge project link`.",
            );
        };
        let bot = match self.bot() {
            Ok(bot) => bot,
            Err(e) => return Outcome::refused(e.to_string()),
        };
        let rules = match permits::for_run(&self.host, &self.loaded.factory, &self.run).await {
            Ok(rules) => rules,
            Err(e) => return Outcome::refused(format!("The permission rules can't be read: {e}.")),
        };
        if let Call::RunCommand(args) = &call {
            let cx = tools::command::Context {
                workspace: &ws,
                rules: &rules.commands,
                env: self.command_env(bot).await,
                timeout: runner::DEFAULT_TIMEOUT,
                stop: self.control.token.clone(),
            };
            return tools::command::run(args, cx).await;
        }
        let Access::Files(access) = call.tool().access() else {
            return Outcome::refused("This tool isn't available.");
        };
        if let Some(why) = file_refusal(call.tool(), access, rules.decide_file(access)) {
            return Outcome::refused(why);
        }
        let memory = self.memory.clone();
        match tokio::task::spawn_blocking(move || tools::run_file_tool(&call, &ws, &memory)).await {
            Ok(outcome) => outcome,
            Err(e) => {
                tracing::error!(run = self.run.number, error = %e, "a tool panicked");
                Outcome::refused("The tool failed unexpectedly; Forge logged it.")
            }
        }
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
        let result = ChatMessage::tool_result(call.id.clone(), outcome.text.clone());
        let (run_id, subject, project) = (
            self.run.id.clone(),
            format!("run:{}", self.run.number),
            self.run.project.clone(),
        );
        let (message, change) = (result.clone(), outcome.change.clone());
        let status = if outcome.ok {
            StepStatus::Finished
        } else {
            StepStatus::Failed
        };
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                if let Some(n) = step {
                    steps::finish(tx, &run_id, n, status, Some(&message.content))?;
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
                journal::append(tx, &run_id, &message)
            })
            .await?;
        if let Some(c) = &outcome.change {
            self.memory.remember(c);
        }
        self.conversation.push(result);
        Ok(())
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

/// Why a call needing `access` is refused, if it is. Asking arrives with
/// permission asks; until then `ask` refuses too.
fn file_refusal(tool: Tool, access: FileOp, decision: FileDecision) -> Option<String> {
    let verb = match access {
        FileOp::Read => "read",
        FileOp::Write => "write",
        FileOp::Delete => "delete",
    };
    match decision.verdict {
        Verdict::Allow => None,
        Verdict::Ask => Some(format!(
            "`{}` needs permission to {verb} files, which this bot hasn't been given.",
            tool.name()
        )),
        Verdict::Deny => Some(format!(
            "This bot may never {verb} files (set in {}).",
            decision.source.map_or("its rules", RuleSource::place)
        )),
    }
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

    fn decided(verdict: Verdict, source: Option<RuleSource>) -> FileDecision {
        FileDecision { verdict, source }
    }

    #[test]
    fn only_an_allow_lets_a_file_call_through() {
        let allow = decided(Verdict::Allow, Some(RuleSource::Bot));
        assert_eq!(file_refusal(Tool::ReadFile, FileOp::Read, allow), None);
        let ask =
            file_refusal(Tool::WriteFile, FileOp::Write, decided(Verdict::Ask, None)).unwrap();
        assert_eq!(
            ask,
            "`write_file` needs permission to write files, which this bot hasn't been given."
        );
        let never = decided(Verdict::Deny, Some(RuleSource::FactoryPolicy));
        assert_eq!(
            file_refusal(Tool::DeleteFile, FileOp::Delete, never).unwrap(),
            "This bot may never delete files (set in a factory policy)."
        );
    }
}
