//! The lead's optional reports (ADR 62): queue durable batches, claim once
//! in the ordinary line, and publish only fresh, plain, read-only answers.
//! No report is retried and none of its failures asks or notifies anyone.

mod opening;

use crate::context::overview::leads;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::runs;
use crate::unasked::{plain, within_tokens};
use forge_core::authz::Authorization;
use forge_core::run::{RunMode, WorkspaceKind};
use forge_store::reports::{self, Batch};
use forge_store::runs::{NewRun, Run, StartedBy};
use forge_store::{StoreError, Tx};
use std::sync::Arc;

pub use opening::conversation;

/// Owned by the daemon's background set; shutdown cancels this task.
pub async fn keep_looking(daemon: Arc<Daemon>) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while !daemon.is_draining() {
        ticks.tick().await;
        for host in daemon.hosts() {
            if let Err(e) = look(&daemon, &host).await {
                tracing::error!(factory = %host.id, error = %e, "report batches can't be considered");
            }
        }
    }
}

async fn look(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>) -> Result<(), StoreError> {
    let loaded = host.loaded().ok();
    let ids = Arc::clone(&daemon.ids);
    let project = host.main_chat();
    let today = daemon.cfg.here.day_began(daemon.now_ms());
    let queued = host
        .write(daemon.now_ms(), move |tx| {
            let Some(loaded) = loaded.filter(|l| eligible(l)) else {
                reports::skip_pending(tx)?;
                return Ok(Vec::new());
            };
            if reports::started_today(tx.conn(), tx.now_ms())?
                >= loaded.factory.forge.chat.reports_per_day
                || !within_tokens(tx.conn(), &loaded, today)?
            {
                reports::skip_pending(tx)?;
                return Ok(Vec::new());
            }
            if reports::in_flight(tx.conn())? {
                return Ok(Vec::new());
            }
            let lead = loaded.factory.team().lead.as_str();
            let (budget, budget_tokens) = runs::budgets_for(&loaded.factory, lead);
            let mut queued = Vec::new();
            for batch in reports::ready(tx.conn(), tx.now_ms())?.into_iter().take(1) {
                let id = ids.new_uuid().to_string();
                if !reports::queue(tx, batch.id, &id)? {
                    continue;
                }
                let run = forge_store::runs::insert(
                    tx,
                    NewRun {
                        id: &id,
                        bot: lead,
                        channel: &batch.place,
                        authorization: Authorization::System,
                        mode: RunMode::RollCall,
                        workspace: WorkspaceKind::None,
                        started_by: StartedBy::Report,
                        config_snapshot: &loaded.snapshot,
                        budget_tokens,
                        budget: budget.as_ref(),
                        project: if batch.place == "all" {
                            &project
                        } else {
                            &batch.place
                        },
                        workspace_path: None,
                    },
                )?;
                queued.push(run);
            }
            Ok(queued)
        })
        .await?;
    for run in queued {
        runs::spawn(Arc::clone(daemon), Arc::clone(host), run);
    }
    Ok(())
}

fn eligible(loaded: &Loaded) -> bool {
    loaded.factory.forge.chat.has_reports()
        && loaded.factory.bots.contains_key(loaded.factory.team().lead)
}

/// Decided only after the queued run has its ordinary slot.
#[derive(Debug)]
pub enum Claim {
    NotReport,
    Ready(Batch),
    Skipped,
}

pub async fn claim(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    loaded: Option<&Arc<Loaded>>,
) -> Result<Claim, StoreError> {
    if !run.is_report() {
        return Ok(Claim::NotReport);
    }
    let id = run.id.clone();
    let loaded = loaded.filter(|l| eligible(l) && leads(&l.factory, run));
    let loaded = loaded.cloned();
    let today = daemon.cfg.here.day_began(daemon.now_ms());
    host.write(daemon.now_ms(), move |tx| {
        let Some(batch) = reports::for_run(tx.conn(), &id)? else {
            return Ok(Claim::NotReport);
        };
        let Some(loaded) = loaded else {
            reports::skip(tx, batch.id)?;
            return Ok(Claim::Skipped);
        };
        if !within_tokens(tx.conn(), &loaded, today)? {
            reports::skip_pending(tx)?;
            return Ok(Claim::Skipped);
        }
        Ok(match reports::start(tx, &id, &loaded.factory.forge.chat)? {
            Some(batch) => Claim::Ready(batch),
            None => Claim::Skipped,
        })
    })
    .await
}

/// Publish permission is checked in the completion transaction, too: an
/// ask may have ended, work reopened or reports been switched off meanwhile.
pub fn may_post(
    tx: &Tx<'_>,
    run: &Run,
    loaded: Option<&Loaded>,
    text: &str,
) -> Result<bool, StoreError> {
    let Some(batch) = reports::for_run(tx.conn(), &run.id)? else {
        return Ok(true); // A user-requested roll call keeps its own rules.
    };
    Ok(
        loaded.is_some_and(|l| eligible(l) && leads(&l.factory, run))
            && !batch.items.is_empty()
            && reports::unchanged(tx.conn(), &batch)?
            && plain(text),
    )
}
