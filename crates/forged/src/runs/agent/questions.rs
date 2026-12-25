//! A run's questions to other bots (spec §5.5). A question is settled at
//! the gate, before its step is journaled: the first time, it starts the
//! asked bot's answer-only run, linked to the call, and the run waits
//! without a slot; once that run has ended, its answer is the call's
//! result. So a run driven again finds the run its call started, and never
//! starts a second one.

use super::super::opening::Opening;
use super::{Agent, Gate, Settle};
use crate::context::{self, Work};
use crate::tools::questions::{self as tool, AskBotArgs};
use forge_core::authz::Authorization;
use forge_core::run::{MessageRole, RunMode, RunStatus, WaitReason};
use forge_llm::ChatMessage;
use forge_store::runs::{self, NewRun, Run};
use forge_store::{Connection, StoreError, questions, run_messages};
use std::sync::Arc;

impl Agent {
    /// Settle a question at the gate: refuse it, start the run that
    /// answers it, wait for that run, or give its answer.
    pub(super) async fn question(
        &mut self,
        key: &str,
        args: &AskBotArgs,
    ) -> Result<Gate, StoreError> {
        let (run_id, k) = (self.run.id.clone(), key.to_string());
        let found = self
            .host
            .store
            .read(move |c| questions::asked(c, &run_id, &k))
            .await?;
        match found {
            Some(child) if child.status.is_terminal() => self.its_answer(&child).await,
            Some(child) => {
                self.wait_for(&child).await?;
                Ok(Gate::Asking(child.id))
            }
            None => self.start_question(key, args).await,
        }
    }

    /// The answer of the run a question started, which has ended; what
    /// its questions used counts against this run from now on.
    async fn its_answer(&mut self, child: &Run) -> Result<Gate, StoreError> {
        let (id, run_id) = (child.id.clone(), self.run.id.clone());
        let (reply, asked) = self
            .host
            .store
            .read(move |c| Ok((last_reply(c, &id)?, questions::tokens(c, &run_id)?)))
            .await?;
        self.asked_tokens = u64::try_from(asked).unwrap_or_default();
        let secrets = self.secrets().await;
        Ok(Gate::now(Settle::Done(Box::new(tool::answered(
            child,
            reply.as_deref(),
            &secrets,
        )))))
    }

    /// While the run its question started goes on, this run waits for it.
    async fn wait_for(&self, child: &Run) -> Result<(), StoreError> {
        let run_id = self.run.id.clone();
        let number = child.number;
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                let run = runs::get(tx.conn(), &run_id)?;
                if run.is_some_and(|r| r.wait_reason != Some(WaitReason::Question)) {
                    runs::set_status(
                        tx,
                        &run_id,
                        RunStatus::Waiting,
                        Some(WaitReason::Question),
                        None,
                    )?;
                }
                Ok(())
            })
            .await?;
        tracing::info!(
            run = self.run.number,
            asked = number,
            "run waits for an answer"
        );
        Ok(())
    }

    /// Ask: check the question against this run as it is now, and start
    /// the asked bot's answer-only run with it, in one transaction.
    async fn start_question(&self, key: &str, args: &AskBotArgs) -> Result<Gate, StoreError> {
        let secrets = self.secrets().await;
        let loaded = Arc::clone(&self.loaded);
        let (you, projects) = (self.daemon.me.handle(), self.host.projects());
        let (asker_id, key, args) = (self.run.id.clone(), key.to_string(), args.clone());
        let child_id = self.daemon.ids.new_uuid().to_string();
        let asked = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                let asker = runs::get(tx.conn(), &asker_id)?
                    .ok_or_else(|| StoreError::NotFound(format!("run {asker_id}")))?;
                let factory = &loaded.factory;
                let bots: Vec<&str> = factory.bots.keys().map(forge_core::Slug::as_str).collect();
                let question = match tool::checked(&args, &asker, &bots, &secrets) {
                    Ok(q) => q,
                    Err(why) => return Ok(Err(why)),
                };
                let Some(bot) = factory.bots.get(question.bot.as_str()) else {
                    return Ok(Err(format!(
                        "Nothing was asked: `{}` is gone.",
                        question.bot
                    )));
                };
                let you = you.as_ref().map(forge_core::Slug::as_str);
                let work = Work::on(&projects, &asker.project, asker.workspace);
                // Its memories are found for the question.
                let seed = context::seed(factory, bot, &[], work, you);
                let (to, text) = (&question.bot, &question.text);
                let mode = RunMode::Question;
                let mut opening = Opening::new(tx.conn(), seed, to, text, mode, &secrets)?;
                opening.push(ChatMessage::user(context::question(
                    &asker.bot,
                    asker.number,
                    &question.text,
                )));
                let (budget, budget_tokens) = super::super::budgets_for(factory, &question.bot);
                let child = super::super::queue(
                    tx,
                    NewRun {
                        id: &child_id,
                        bot: &question.bot,
                        channel: &asker.channel,
                        authorization: Authorization::Question,
                        mode: RunMode::Question,
                        workspace: asker.workspace,
                        parent: Some(&asker),
                        trigger_message: None,
                        config_snapshot: &loaded.snapshot,
                        budget_tokens,
                        budget: budget.as_ref(),
                        project: &asker.project,
                        workspace_path: asker.workspace_path.as_deref(),
                        card: None,
                        routine: None,
                        at_commit: None,
                        workflow: None,
                    },
                    opening.messages(),
                )?;
                questions::link(tx, &child.id, &key)?;
                opening.opened(tx, &child.id, child.number)?;
                runs::set_status(
                    tx,
                    &asker.id,
                    RunStatus::Waiting,
                    Some(WaitReason::Question),
                    None,
                )?;
                Ok(Ok(child))
            })
            .await?;
        match asked {
            Ok(child) => {
                tracing::info!(run = self.run.number, asked = child.number, bot = %child.bot, "run asks a question");
                super::super::spawn(
                    Arc::clone(&self.daemon),
                    Arc::clone(&self.host),
                    child.clone(),
                );
                Ok(Gate::Asking(child.id))
            }
            Err(text) => Ok(Gate::now(Settle::Refuse {
                text,
                decision: None,
            })),
        }
    }

    /// Wait, without a slot, until the run `child` has ended. Each event
    /// the factory writes is a chance it did.
    pub(in crate::runs) async fn answer_of(&self, child: &str) -> Result<(), StoreError> {
        let mut seq = self.host.seq.subscribe();
        loop {
            let id = child.to_string();
            let ended = self
                .host
                .store
                .read(move |c| runs::get(c, &id))
                .await?
                .is_none_or(|r| r.status.is_terminal());
            if ended || seq.changed().await.is_err() {
                return Ok(());
            }
        }
    }
}

/// What a run said last: the answer of a run that answers a question.
pub(in crate::runs) fn last_reply(
    conn: &Connection,
    run_id: &str,
) -> Result<Option<String>, StoreError> {
    Ok(run_messages::list(conn, run_id)?
        .into_iter()
        .rev()
        .find(|m| m.role == MessageRole::Assistant && !m.content.trim().is_empty())
        .map(|m| m.content))
}
