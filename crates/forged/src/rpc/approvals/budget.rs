//! Answering a budget ask (spec §7.3): `once` lets the run go on with one
//! more allotment of what ran out; `deny` stops it.

use super::super::Failure;
use super::info;
use crate::asks::Resolution;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_notice};
use crate::redaction;
use crate::runs::budgets;
use forge_core::approval::ApprovalStatus;
use forge_core::budget::RunBudget;
use forge_core::run::RunStatus;
use forge_proto::{ApprovalInfo, ApprovalResolveParams, BudgetAsk, GrantScope, code};
use forge_store::approvals::{self, Approval};
use forge_store::runs;
use std::sync::Arc;

pub(super) async fn resolve(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    run: &runs::Run,
    p: &ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    let go_on = match p.answer {
        GrantScope::Once => true,
        GrantScope::Deny => false,
        _ => {
            return Err(Failure::new(
                code::CONFLICT,
                "a budget ask is answered `once` (go on) or `deny` (stop the run)",
            ));
        }
    };
    if p.command.is_some() {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            "a budget ask has no command to edit",
        ));
    }
    let ask: BudgetAsk = serde_json::from_str(&approval.payload)
        .map_err(|e| Failure::new(code::INTERNAL, format!("the ask can't be read: {e}")))?;
    let what = budgets::exhausted(&ask)
        .ok_or_else(|| Failure::new(code::INTERNAL, format!("no budget `{}`", ask.budget)))?;
    let mut budget = current(host, run)?;
    budget.extend(what);
    let stored_budget =
        serde_json::to_string(&budget).map_err(|e| Failure::new(code::INTERNAL, e.to_string()))?;
    let tokens = i64::try_from(budget.limits.tokens).unwrap_or(i64::MAX);
    let resolution = Resolution {
        answer: p.answer,
        command: None,
        rules: Vec::new(),
    };
    let stored = serde_json::to_string(&resolution)
        .map_err(|e| Failure::new(code::INTERNAL, e.to_string()))?;
    let (status, notice) = if go_on {
        let text = format!("You let run #{} go on: {}.", run.number, ask.more);
        (ApprovalStatus::Approved, text)
    } else {
        let text = format!("You stopped run #{} at {}.", run.number, ask.reached);
        (ApprovalStatus::Rejected, text)
    };
    let stopped = format!("stopped at {}", ask.reached);
    let notice_id = daemon.ids.new_uuid().to_string();
    let (id, run_id, channel) = (approval.id, run.id.clone(), run.channel.clone());
    let (answered, waiting) = host
        .write(daemon.now_ms(), move |tx| {
            // The run may have been cancelled since it asked.
            let waiting = runs::get(tx.conn(), &run_id)?
                .filter(|r| r.status == RunStatus::Waiting)
                .ok_or_else(|| {
                    forge_store::StoreError::Conflict(
                        "the run that asked isn't waiting anymore".into(),
                    )
                })?;
            let answered = approvals::resolve(tx, id, status, &stored, "you")?;
            if go_on {
                runs::set_budget(tx, &run_id, &stored_budget, tokens)?;
            } else {
                runs::set_status(tx, &run_id, RunStatus::Cancelled, None, Some(&stopped))?;
            }
            post_notice(tx, &notice_id, &channel, &notice, Some(&run_id))?;
            Ok((answered, waiting))
        })
        .await?;
    if go_on {
        crate::runs::spawn(Arc::clone(daemon), Arc::clone(host), waiting.clone());
    }
    let secrets = redaction::redactor(daemon, None).await;
    Ok(info(&answered, Some(waiting.number), &secrets))
}

/// The budgets in force for the run.
fn current(host: &FactoryHost, run: &runs::Run) -> Result<RunBudget, Failure> {
    if let Some(stored) = run
        .budget
        .as_deref()
        .and_then(|b| serde_json::from_str(b).ok())
    {
        return Ok(stored);
    }
    let loaded = host
        .loaded()
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))?;
    let bot =
        loaded.factory.bots.get(run.bot.as_str()).ok_or_else(|| {
            Failure::new(code::CONFLICT, format!("the bot `{}` is gone", run.bot))
        })?;
    Ok(budgets::of_run(run, &loaded.factory, bot))
}
