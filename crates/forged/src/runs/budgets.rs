//! Run budgets (spec §7.3): tokens, tool calls, time spent running and a
//! timeout per tool call. A run that reaches one waits (`waiting: budget`)
//! and asks you whether to go on; going on grants one more allotment of
//! what ran out.

use super::agent::{Agent, End};
use crate::host::post_approval_notice;
use forge_core::approval::{Ask, BudgetAsk, Notice};
use forge_core::budget::{Exhausted, Limits, Next, RunBudget, Used};
use forge_core::config::{Bot, Factory};
use forge_core::run::{RunMode, RunStatus, WaitReason};
use forge_store::runs::{self, Run};
use forge_store::{StoreError, approvals};

/// The budgets a new run of `bot` starts with, as stored with it.
pub fn starting(factory: &Factory, bot: &Bot) -> RunBudget {
    RunBudget::new(Limits::for_bot(factory, bot))
}

/// The budgets in force for a run: as stored, or for a run from before
/// budgets were kept, the bot's.
pub fn of_run(run: &Run, factory: &Factory, bot: &Bot) -> RunBudget {
    run.budget.unwrap_or_else(|| starting(factory, bot))
}

/// What a budget ask says.
pub fn ask(what: Exhausted, budget: &RunBudget) -> BudgetAsk {
    BudgetAsk {
        budget: what,
        reached: what.describe(&budget.limits),
        more: what.more(&budget.allotment),
    }
}

impl Agent {
    /// What the run has used so far.
    pub(super) fn used(&self) -> Used {
        let ran = self.drive_started.elapsed().saturating_sub(self.held);
        let this_drive = u64::try_from(ran.as_millis()).unwrap_or(u64::MAX);
        Used {
            tokens: self.tokens_used.saturating_add(self.asked_tokens),
            tool_calls: self.tool_calls,
            wall_time_ms: u64::try_from(self.running_before_ms)
                .unwrap_or_default()
                .saturating_add(this_drive),
        }
    }

    /// Stop before `next` if a budget it needs has run out, and ask you
    /// whether to go on; a roll call fails instead.
    pub(super) async fn check_budget(&self, next: Next) -> Result<Option<End>, StoreError> {
        let Some(what) = self.budget.limits.reached(&self.used(), next) else {
            return Ok(None);
        };
        let asked = ask(what, &self.budget);
        // A roll call asks you nothing: it ends here (spec §6.2).
        if self.run.mode == RunMode::RollCall {
            let why = format!("it reached {}", asked.reached);
            return Ok(Some(End::Failed { step: None, why }));
        }
        let (reached, more) = (asked.reached.clone(), asked.more.clone());
        let asked = Ask::Budget(asked);
        let (run_id, bot, channel, number) = (
            self.run.id.clone(),
            self.run.bot.clone(),
            self.run.channel.clone(),
            self.run.number,
        );
        let notice_id = self.daemon.ids.new_uuid().to_string();
        let approval = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                let approval = approvals::ask(
                    tx,
                    approvals::NewApproval {
                        ask: &asked,
                        run_id: Some(&run_id),
                        call_key: None,
                        requested_by: &bot,
                        channel: Some(&channel),
                    },
                )?;
                runs::set_status(
                    tx,
                    &run_id,
                    RunStatus::Waiting,
                    Some(WaitReason::Budget),
                    None,
                )?;
                let what = format!(
                    "Run #{number} of @{bot} reached {reached}. Continue with {more}, or stop it"
                );
                let text = format!("{what} (approval {}).", approval.id);
                let about = Notice::Asks {
                    id: approval.id,
                    what,
                };
                let run = Some(run_id.as_str());
                post_approval_notice(tx, &notice_id, &channel, &text, run, "factory", &about)?;
                Ok(approval)
            })
            .await?;
        tracing::info!(
            run = self.run.number,
            approval = approval.id,
            "run reached a budget"
        );
        Ok(Some(End::Waiting))
    }

    /// Count the time this drive ran towards the run's time budget.
    pub(super) async fn save_running_time(&self) -> Result<(), StoreError> {
        let ran = self.drive_started.elapsed().saturating_sub(self.held);
        let ms = i64::try_from(ran.as_millis()).unwrap_or(i64::MAX);
        let run_id = self.run.id.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                runs::add_running_ms(tx, &run_id, ms)
            })
            .await?;
        Ok(())
    }
}
