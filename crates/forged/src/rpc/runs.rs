//! `run.*` and `event.query`: looking at runs, stopping, resuming and
//! discarding them, and reading the event log.

use super::{Failure, admitting, host, run_summary};
use crate::daemon::Daemon;
use crate::runs::StopKind;
use forge_core::run::RunStatus;
use forge_proto::{
    EventQueryParams, EventRecord, RunDetail, RunListParams, RunParams, RunSummary, StepInfo, code,
};
use forge_store::runs::Run;
use forge_store::{events, runs, steps};
use std::sync::Arc;

pub async fn list(daemon: &Daemon, p: RunListParams) -> Result<Vec<RunSummary>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.min(500);
    let found = host.store.read(move |c| runs::list(c, limit)).await?;
    Ok(found.iter().map(run_summary).collect())
}

pub async fn get(daemon: &Daemon, p: RunParams) -> Result<RunDetail, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let run = find(&host, p.run).await?;
    let id = run.id.clone();
    let journal = host.store.read(move |c| steps::list(c, &id)).await?;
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
            })
            .collect(),
        config_snapshot: run.config_snapshot,
        workspace: run.workspace_path,
    })
}

/// Stop a live run, or cancel one that hasn't started.
pub async fn cancel(daemon: &Daemon, p: RunParams) -> Result<RunSummary, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let run = find(&host, p.run).await?;
    if run.status == RunStatus::Waiting {
        // No step is running: cancel it in the store, then stop any task
        // just handed the run by an answer (it sees the run has ended).
        let cancelled = set(daemon, &host, &run, RunStatus::Cancelled).await?;
        host.stop(&run.id, StopKind::Cancel);
        return Ok(cancelled);
    }
    if host.stop(&run.id, StopKind::Cancel) {
        return Ok(run_summary(&run));
    }
    set(daemon, &host, &run, RunStatus::Cancelled).await
}

/// Queue an interrupted or suspended run again; it continues from its journal.
pub async fn resume(daemon: &Arc<Daemon>, p: RunParams) -> Result<RunSummary, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let run = find(&host, p.run).await?;
    if !matches!(run.status, RunStatus::Interrupted | RunStatus::Suspended) {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "run #{} is {}; only interrupted or suspended runs can be resumed",
                p.run, run.status
            ),
        ));
    }
    let id = run.id.clone();
    let queued = host
        .write(daemon.now_ms(), move |tx| {
            runs::set_status(tx, &id, RunStatus::Queued, None, None)
        })
        .await?;
    crate::runs::spawn(Arc::clone(daemon), Arc::clone(&host), queued.clone());
    Ok(run_summary(&queued))
}

/// Give up on an interrupted or suspended run.
pub async fn discard(daemon: &Daemon, p: RunParams) -> Result<RunSummary, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let run = find(&host, p.run).await?;
    set(daemon, &host, &run, RunStatus::Cancelled).await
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
        .map(|e| EventRecord {
            seq: e.seq,
            factory: host.id.clone(),
            ts_ms: e.ts_ms,
            kind: e.kind,
            subject: e.subject,
            data: e.data,
        })
        .collect())
}

async fn find(host: &crate::host::FactoryHost, number: u64) -> Result<Run, Failure> {
    let n = i64::try_from(number).unwrap_or(i64::MAX);
    host.store
        .read(move |c| runs::by_number(c, n))
        .await?
        .ok_or_else(|| Failure::new(code::NOT_FOUND, format!("there's no run #{number}")))
}

async fn set(
    daemon: &Daemon,
    host: &crate::host::FactoryHost,
    run: &Run,
    to: RunStatus,
) -> Result<RunSummary, Failure> {
    let id = run.id.clone();
    let updated = host
        .write(daemon.now_ms(), move |tx| {
            runs::set_status(tx, &id, to, None, None)
        })
        .await?;
    Ok(run_summary(&updated))
}
