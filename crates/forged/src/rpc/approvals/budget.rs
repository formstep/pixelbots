//! Answering a budget ask (spec §7.3): yes lets the run go on with one
//! more allotment of what ran out; no stops it.

use super::super::Failure;
use super::{info, redactor_for};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_notice};
use crate::runs::budgets;
use forge_core::approval::{BudgetAsk, Resolution, YesNo};
use forge_core::budget::RunBudget;
use forge_core::run::RunStatus;
use forge_proto::{ApprovalInfo, code};
use forge_store::approvals::{self, Approval};
use forge_store::runs;
use std::sync::Arc;

/// What the answer does to the run.
enum Then {
    /// Go on, with these budgets as JSON and their token limit.
    GoOn(String, i64),
    /// Stop, saying why.
    Stop(String),
}

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &BudgetAsk,
    run: &runs::Run,
    yes: YesNo,
) -> Result<ApprovalInfo, Failure> {
    let (then, notice) = match yes {
        YesNo::Yes => {
            let mut budget = current(host, run)?;
            budget.extend(ask.budget);
            let stored = serde_json::to_string(&budget)
                .map_err(|e| Failure::new(code::INTERNAL, e.to_string()))?;
            let tokens = i64::try_from(budget.limits.tokens).unwrap_or(i64::MAX);
            let text = format!("You let run #{} go on: {}.", run.number, ask.more);
            (Then::GoOn(stored, tokens), text)
        }
        YesNo::No => {
            let text = format!("You stopped run #{} at {}.", run.number, ask.reached);
            (Then::Stop(format!("stopped at {}", ask.reached)), text)
        }
    };
    let resolution = Resolution::yes_no(yes);
    let notice_id = daemon.ids.new_uuid().to_string();
    let (id, run_id, channel) = (approval.id, run.id.clone(), run.channel.clone());
    let (answered, waiting) = host
        .write(daemon.now_ms(), move |tx| {
            let waiting = runs::waiting(tx, &run_id)?;
            let answered = approvals::answer(tx, id, &resolution, "you")?;
            match &then {
                Then::GoOn(budget, tokens) => runs::set_budget(tx, &run_id, budget, *tokens)?,
                Then::Stop(why) => {
                    runs::set_status(tx, &run_id, RunStatus::Cancelled, None, Some(why))?;
                }
            }
            post_notice(tx, &notice_id, &channel, &notice, Some(&run_id))?;
            Ok((answered, waiting))
        })
        .await?;
    if yes == YesNo::Yes {
        crate::runs::spawn(Arc::clone(daemon), Arc::clone(host), waiting.clone());
    }
    let secrets = redactor_for(daemon, Some(&waiting)).await;
    Ok(info(&answered, Some(&waiting), &secrets))
}

/// The budgets in force for the run.
fn current(host: &FactoryHost, run: &runs::Run) -> Result<RunBudget, Failure> {
    if let Some(stored) = budgets::stored(run)? {
        return Ok(stored);
    }
    let loaded = host
        .loaded()
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))?;
    let bot =
        loaded.factory.bots.get(run.bot.as_str()).ok_or_else(|| {
            Failure::new(code::CONFLICT, format!("the bot `{}` is gone", run.bot))
        })?;
    Ok(budgets::starting(&loaded.factory, bot))
}
