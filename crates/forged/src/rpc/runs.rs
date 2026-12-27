//! `run.*` and `event.query`: looking at runs, stopping, resuming and
//! discarding them, and reading the event log.

use super::{Failure, admitting, host, run_summary};
use crate::daemon::Daemon;
use crate::rpc::stored;
use forge_proto::{
    EventQueryParams, EventRecord, RunDetail, RunListParams, RunParams, RunSummary, StepInfo,
};
use forge_store::runs::{Run, at_limit};
use forge_store::{cards, events, messages, runs, steps};
use std::sync::Arc;

/// The newest runs, and the older ones that haven't ended: what a bot is
/// still at, or left for you, isn't lost behind what's newer.
pub async fn list(daemon: &Daemon, p: RunListParams) -> Result<Vec<RunSummary>, Failure> {
    /// What's enough of a message for a line about it.
    const BEGINNING: u32 = 400;
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.min(500);
    let (found, mut said, asked, titles, resets) = host
        .store
        .read(move |c| {
            let mut found = runs::list(c, limit)?;
            let oldest = found.last().map_or(i64::MAX, |r| r.number);
            let unfinished = runs::unfinished(c)?.into_iter().rev();
            found.extend(unfinished.filter(|r| r.number < oldest));
            let ids: Vec<&str> = found.iter().map(|r| r.id.as_str()).collect();
            let asks = found.iter().filter_map(|r| r.trigger_message.as_deref());
            let said = messages::last_said_by(c, &ids, BEGINNING)?;
            let asked = messages::beginnings_of(c, &asks.collect::<Vec<_>>(), BEGINNING)?;
            let on: Vec<i64> = found.iter().filter_map(|r| r.card).collect();
            let titles = cards::titles(c, &on)?;
            let resets = crate::runs::said_resets(c)?;
            Ok((found, said, asked, titles, resets))
        })
        .await?;
    let listed = found.iter().map(|run| RunSummary {
        // One message may ask several bots.
        asked: run
            .trigger_message
            .as_ref()
            .and_then(|id| asked.get(id).cloned()),
        said: said.remove(&run.id),
        card_title: run.card.and_then(|card| titles.get(&card).cloned()),
        limit_resets_at_ms: resets.get(&run.id).copied(),
        ..run_summary(run)
    });
    Ok(listed.collect())
}

pub async fn get(daemon: &Daemon, p: RunParams) -> Result<RunDetail, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let run = find(&host, p.run).await?;
    let id = run.id.clone();
    let read = move |c: &_| Ok((steps::list(c, &id)?, messages::last_said(c, &id)?));
    let (journal, said) = host.store.read(read).await?;
    Ok(RunDetail {
        run: run_summary(&run),
        steps: journal
            .into_iter()
            .map(|s| StepInfo {
                n: u32::try_from(s.n).unwrap_or_default(),
                kind: super::step_kind(s.kind),
                tool: s.tool,
                status: super::step_status(s.status),
                started_at_ms: s.started_at_ms,
                finished_at_ms: s.finished_at_ms,
                summary: s.summary.or(s.output),
                secrets: s.secrets,
            })
            .collect(),
        config_snapshot: run.config_snapshot,
        workspace: run.workspace_path,
        said,
    })
}

/// Stop a live run, or cancel one that hasn't started.
pub async fn cancel(daemon: &Daemon, p: RunParams) -> Result<RunSummary, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let run = find(&host, p.run).await?;
    let cancelled = crate::runs::cancel(daemon, &host, &run).await?;
    Ok(run_summary(&cancelled))
}

/// Queue an interrupted or suspended run again, or one that asks whether it
/// may go on after your limit; it continues from its journal.
pub async fn resume(daemon: &Arc<Daemon>, p: RunParams) -> Result<RunSummary, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let id = find(&host, p.run).await?.id;
    let model = crate::models::choice(daemon, &host.id, None)
        .await
        .map_err(|e| Failure::internal(e.to_string()))?;
    let queued = host
        .write(daemon.now_ms(), move |tx| {
            if crate::models::codex(model.as_deref()) {
                at_limit::resume_on_codex(tx, &id)
            } else {
                at_limit::resume(tx, &id)
            }
        })
        .await?;
    crate::runs::spawn(Arc::clone(daemon), Arc::clone(&host), queued.clone());
    Ok(run_summary(&queued))
}

/// Give up on an interrupted or suspended run: it's cancelled as a live
/// one is, so `run.discard` is `run.cancel` under the name the client
/// gives it for a run that isn't going on.
pub async fn discard(daemon: &Daemon, p: RunParams) -> Result<RunSummary, Failure> {
    cancel(daemon, p).await
}

pub async fn events(daemon: &Daemon, p: EventQueryParams) -> Result<Vec<EventRecord>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let found = host
        .store
        .read(move |c| {
            let find = events::Find {
                after: p.after_seq,
                before: p.before_seq,
                kind: p.kind.as_deref(),
                text: p.text.as_deref(),
                limit: p.limit.min(1000),
            };
            events::find(c, &find)
        })
        .await?;
    Ok(found
        .into_iter()
        .map(|e| crate::rpc::event_record(&host, e))
        .collect())
}

async fn find(host: &crate::host::FactoryHost, number: u64) -> Result<Run, Failure> {
    let n = stored(number);
    host.store
        .read(move |c| runs::by_number(c, n))
        .await?
        .ok_or_else(|| Failure::not_found(format!("there's no run #{number}")))
}
