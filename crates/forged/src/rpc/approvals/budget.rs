//! Answering a budget ask (spec §7.3): yes lets the run go on with one
//! more allotment of what ran out; no stops it.

use super::super::Failure;
use super::{info, redactor_for};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_approval_notice};
use crate::runs::budgets;
use forge_core::approval::{BudgetAsk, Notice, Resolution, YesNo};
use forge_core::budget::RunBudget;
use forge_core::run::RunStatus;
use forge_proto::{ApprovalInfo, code};
use forge_store::approvals::{self, Approval};
use forge_store::runs;
use std::sync::Arc;

/// What the answer does to the run.
enum Then {
    /// Go on, with these budgets.
    GoOn(RunBudget),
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
            let text = format!("You let run #{} go on: {}.", run.number, ask.more);
            (Then::GoOn(budget), text)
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
                Then::GoOn(budget) => runs::set_budget(tx, &run_id, budget)?,
                Then::Stop(why) => {
                    runs::set_status(tx, &run_id, RunStatus::Cancelled, None, Some(why))?;
                }
            }
            let about = Notice::Answers { id };
            let run = Some(run_id.as_str());
            post_approval_notice(tx, &notice_id, &channel, &notice, run, "factory", &about)?;
            Ok((answered, waiting))
        })
        .await?;
    if yes == YesNo::Yes {
        if !host.deliver(&run.id) {
            crate::runs::spawn(Arc::clone(daemon), Arc::clone(host), waiting.clone());
        }
    } else {
        // A session holding its call open ends with the run.
        host.stop(&run.id, crate::runs::StopKind::Cancel);
    }
    let secrets = redactor_for(daemon, Some(&waiting)).await;
    Ok(info(&answered, Some(&waiting), &secrets))
}

/// The budgets in force for the run.
fn current(host: &FactoryHost, run: &runs::Run) -> Result<RunBudget, Failure> {
    if let Some(stored) = run.budget {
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
