//! A run's questions to you (spec §5.5). One is settled at the gate, before
//! its step is journaled: the first time it's put in Waiting, keyed by its
//! call, and the run waits as it does for a permission; once you answered,
//! what you said is the call's result. So a run driven again finds what it
//! asked, and never asks it twice.

use super::{Agent, Gate, Settle};
use crate::asks;
use crate::host::post_approval_notice;
use crate::tools::Outcome;
use crate::tools::questions::you::{self, AskYouArgs};
use forge_core::approval::{ApprovalStatus, Ask, Notice, QuestionAsk};
use forge_core::run::{RunStatus, WaitReason};
use forge_store::approvals::{self, Approval, NewApproval};
use forge_store::{StoreError, runs};

/// What the bot is told of a question that was closed as nobody answered.
const NO_ANSWER: &str = "Your question was closed without an answer; go on without one.";

impl Agent {
    /// Settle a question to you: ask it unless it was `asked`, wait for
    /// your answer, or give it.
    pub(super) async fn ask_you(
        &self,
        key: &str,
        args: &AskYouArgs,
        asked: Option<Approval>,
    ) -> Result<Gate, StoreError> {
        let Some(asked) = asked else {
            return self.put_to_you(key, args).await;
        };
        if asked.status == ApprovalStatus::Pending {
            return Ok(Gate::Wait);
        }
        Ok(Gate::now(match you::told(&asked) {
            Some(answer) => Settle::Done(Box::new(Outcome::done(answer, None))),
            None => refused(NO_ANSWER.into()),
        }))
    }

    /// Ask: check the question against its limits and the run as it is now,
    /// put it in Waiting, set the run waiting and say so where it writes, in
    /// one transaction.
    async fn put_to_you(&self, key: &str, args: &AskYouArgs) -> Result<Gate, StoreError> {
        let secrets = self.secrets().await;
        let checked = QuestionAsk::checked(&args.about, &args.question, &args.choices, &secrets);
        let question = match checked {
            Ok(question) => question,
            Err(why) => return Ok(Gate::now(refused(format!("Nothing was asked: {why}.")))),
        };
        let (run_id, bot, channel, key) = (
            self.run.id.clone(),
            self.run.bot.clone(),
            self.run.channel.clone(),
            key.to_string(),
        );
        let notice_id = self.daemon.ids.new_uuid().to_string();
        let asked = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                if let Err(why) = you::may_ask(approvals::questions(tx.conn(), &run_id)?) {
                    return Ok(Err(why));
                }
                // Read here, where the ask is: you're warned of it.
                let tainted = runs::tainted(tx.conn(), &run_id)?;
                let question = QuestionAsk {
                    tainted,
                    ..question
                };
                let what = asks::question::asking(&bot, &question, &secrets);
                let choices = question.choices.len();
                let approval = approvals::ask(
                    tx,
                    NewApproval {
                        ask: &Ask::Question(question),
                        run_id: Some(&run_id),
                        call_key: Some(&key),
                        requested_by: &bot,
                        channel: Some(&channel),
                    },
                )?;
                let (id, why) = (approval.id, Some(WaitReason::You));
                runs::set_status(tx, &run_id, RunStatus::Waiting, why, None)?;
                let text = asks::question::asked(&what, id, choices);
                let about = Notice::Asks { id, what };
                let run = Some(run_id.as_str());
                // It quotes the bot: bot trust.
                post_approval_notice(tx, &notice_id, &channel, &text, run, "bot", &about)?;
                Ok(Ok(id))
            })
            .await?;
        Ok(match asked {
            Ok(approval) => {
                tracing::info!(run = self.run.number, approval, "run asks you a question");
                Gate::Wait
            }
            Err(why) => Gate::now(refused(why)),
        })
    }

    /// Whether a question of this run waits for your answer.
    pub(in crate::runs) async fn waits_for_you(&self) -> Result<bool, StoreError> {
        let run_id = self.run.id.clone();
        let questions = move |c: &forge_store::Connection| approvals::questions(c, &run_id);
        Ok(self.host.store.read(questions).await?.waits)
    }
}

fn refused(text: String) -> Settle {
    Settle::Refuse {
        text,
        decision: None,
    }
}
