//! Run budgets (spec §7.3): tokens, tool calls, time spent running and a
//! timeout per tool call. A run that reaches one waits (`waiting: budget`)
//! and asks you whether to go on; going on grants one more allotment of
//! what ran out.

use super::agent::{Agent, End};
use crate::host::post_notice;
use forge_core::approval::ApprovalKind;
use forge_core::budget::{Exhausted, Limits, Next, RunBudget, Used};
use forge_core::config::{Bot, Factory};
use forge_core::run::{RunStatus, WaitReason};
use forge_proto::BudgetAsk;
use forge_store::runs::{self, Run};
use forge_store::{StoreError, approvals};

/// The budgets a new run of `bot` starts with, as stored with it.
pub fn starting(factory: &Factory, bot: &Bot) -> RunBudget {
    RunBudget::new(Limits::for_bot(factory, bot))
}

/// The budgets in force for a run: as stored, or for a run from before
/// budgets were kept, the bot's.
pub fn of_run(run: &Run, factory: &Factory, bot: &Bot) -> RunBudget {
    run.budget
        .as_deref()
        .and_then(|b| serde_json::from_str(b).ok())
        .unwrap_or_else(|| starting(factory, bot))
}

/// What a budget ask says.
pub fn ask(what: Exhausted, budget: &RunBudget) -> BudgetAsk {
    let budget_name = serde_json::to_value(what)
        .ok()
        .and_then(|v| v.as_str().map(ToString::to_string))
        .unwrap_or_default();
    BudgetAsk {
        budget: budget_name,
        reached: what.describe(&budget.limits),
        more: what.more(&budget.allotment),
    }
}

/// Which budget an ask is about.
pub fn exhausted(ask: &BudgetAsk) -> Option<Exhausted> {
    serde_json::from_value(serde_json::Value::String(ask.budget.clone())).ok()
}

impl Agent {
    /// What the run has used so far.
    pub(super) fn used(&self) -> Used {
        let this_drive =
            u64::try_from(self.drive_started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Used {
            tokens: self.tokens_used,
            tool_calls: self.tool_calls,
            wall_time_ms: u64::try_from(self.running_before_ms)
                .unwrap_or_default()
                .saturating_add(this_drive),
        }
    }

    /// Stop before `next` if a budget it needs has run out, and ask you
    /// whether to go on.
    pub(super) async fn check_budget(&self, next: Next) -> Result<Option<End>, StoreError> {
        let Some(what) = self.budget.limits.reached(&self.used(), next) else {
            return Ok(None);
        };
        let asked = ask(what, &self.budget);
        let payload = serde_json::to_string(&asked)
            .map_err(|e| StoreError::Conflict(format!("the ask can't be stored: {e}")))?;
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
                        kind: ApprovalKind::Budget,
                        run_id: Some(&run_id),
                        call_key: None,
                        requested_by: &bot,
                        channel: Some(&channel),
                        payload: &payload,
                    },
                )?;
                runs::set_status(
                    tx,
                    &run_id,
                    RunStatus::Waiting,
                    Some(WaitReason::Budget),
                    None,
                )?;
                let text = format!(
                    "Run #{number} of @{bot} reached {}. Continue with {}, or stop it \
                     (approval {}).",
                    asked.reached, asked.more, approval.id
                );
                post_notice(tx, &notice_id, &channel, &text, Some(&run_id))?;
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
        let ms = i64::try_from(self.drive_started.elapsed().as_millis()).unwrap_or(i64::MAX);
        let run_id = self.run.id.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                runs::add_running_ms(tx, &run_id, ms)
            })
            .await?;
        Ok(())
    }
}
