//! `workflow.*` (spec §9.2): the factory's workflows; start a run of one,
//! see runs with each attempt at their steps, and pause, resume or cancel
//! one.

use super::{Failure, admitting, host, stored, wire};
use crate::daemon::Daemon;
use crate::workflows::{self, Begin, Control, StartError};
use forge_core::Slug;
use forge_core::authz::Authorization;
use forge_core::chat::Place;
use forge_core::config::ALL_CHANNEL;
use forge_proto::{
    FactoryParams, WorkflowAttempt, WorkflowInfo, WorkflowRunInfo, WorkflowRunParams,
    WorkflowRunsParams, WorkflowStartParams,
};
use forge_store::workflow_runs::{self, WorkflowRun};
use forge_store::{StoreError, runs};

/// Start a run, as you asked: it has your authorization.
pub async fn start(daemon: &Daemon, p: WorkflowStartParams) -> Result<WorkflowRunInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let slug = |what: &str, text: String| {
        Slug::new(&text).map_err(|e| Failure::invalid(format!("{what}: {e}")))
    };
    let channel = p.channel.unwrap_or_else(|| ALL_CHANNEL.into());
    let card = p.card.map(stored);
    let project = if let Some(named) = p.project {
        named
    } else {
        let places = host.workplaces();
        let about = card.map_or(channel.clone(), |n| Place::Card(n).to_string());
        let read = move |c: &forge_store::Connection| places.asked_in(c, &about);
        host.store.read(read).await?
    };
    let begin = Begin {
        workflow: slug("workflow", p.workflow)?,
        project,
        commit: p.commit,
        channel,
        card,
        authorization: Authorization::YouConfirmed,
        chain: None,
        told: None,
        pull_request: None,
    };
    let run = workflows::start(daemon, &host, begin)
        .await
        .map_err(|e| match e {
            StartError::Refused(why) => Failure::conflict(why),
            StartError::Store(e) => e.into(),
        })?;
    let id = run.id.clone();
    let info = host.store.read(move |c| info(c, &id)).await?;
    Ok(info)
}

/// The factory's workflows, as the files you trust say.
pub fn list(daemon: &Daemon, p: &FactoryParams) -> Result<Vec<WorkflowInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = host
        .loaded()
        .map_err(|e| Failure::conflict(format!("the factory can't be read: {e}")))?;
    let all = loaded.factory.workflows.values();
    Ok(all
        .map(|w| WorkflowInfo {
            id: w.id.to_string(),
            version: w.version,
            input: w.input.to_string(),
            workspace: w.workspace.to_string(),
            steps: w.steps.iter().map(|s| s.key.to_string()).collect(),
        })
        .collect())
}

/// The newest workflow runs, newest first.
pub async fn runs(daemon: &Daemon, p: WorkflowRunsParams) -> Result<Vec<WorkflowRunInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.min(500);
    let all = host
        .store
        .read(move |c| {
            let listed = workflow_runs::list(c, limit)?;
            listed.iter().map(|r| info(c, &r.id)).collect()
        })
        .await?;
    Ok(all)
}

/// Pause, resume or cancel a workflow run: you do it, so a resumed run
/// goes on with the authorization it started with.
pub async fn control(
    daemon: &Daemon,
    p: WorkflowRunParams,
    what: Control,
) -> Result<WorkflowRunInfo, Failure> {
    if what == Control::Resume {
        admitting(daemon)?;
    }
    let host = host(daemon, p.factory.as_deref())?;
    let number = stored(p.number);
    let run = workflows::control(daemon, &host, number, what).await?;
    let info = host.store.read(move |c| info(c, &run.id)).await?;
    Ok(info)
}

pub async fn get_run(daemon: &Daemon, p: WorkflowRunParams) -> Result<WorkflowRunInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let number = stored(p.number);
    let info = host
        .store
        .read(move |c| {
            let run = workflow_runs::by_number(c, number)?.ok_or_else(|| {
                StoreError::NotFound(format!("there's no workflow run #{number}"))
            })?;
            info(c, &run.id)
        })
        .await?;
    Ok(info)
}

fn info(c: &forge_store::Connection, id: &str) -> Result<WorkflowRunInfo, StoreError> {
    let run: WorkflowRun = workflow_runs::get(c, id)?
        .ok_or_else(|| StoreError::NotFound(format!("there's no workflow run {id}")))?;
    let mut attempts = Vec::new();
    for a in workflow_runs::attempts(c, id)? {
        let number = a
            .run_id
            .as_deref()
            .map(|r| runs::get(c, r))
            .transpose()?
            .flatten();
        attempts.push(WorkflowAttempt {
            step: a.step,
            attempt: a.attempt,
            round: a.round,
            status: attempt_status(a.status),
            run: number.map(|r| wire(r.number)),
            error: a.error,
        });
    }
    let used = workflow_runs::tokens_used(c, id)?;
    Ok(WorkflowRunInfo {
        number: wire(run.number),
        workflow: run.workflow,
        version: run.version,
        status: status(run.status),
        error: run.error,
        channel: run.channel,
        project: run.project,
        card: run.card.map(wire),
        branch: run.branch,
        base_sha: run.base_sha,
        round: run.round,
        budget_tokens: wire(run.budget_tokens),
        tokens_used: wire(used),
        started_at_ms: run.started_at_ms,
        ended_at_ms: run.ended_at_ms,
        attempts,
    })
}

/// The wire form of a workflow run's status. Exhaustive, so a new state
/// can't reach the wire unmapped.
pub(super) fn status(s: forge_core::workflow::WorkflowStatus) -> forge_proto::WorkflowStatus {
    use forge_core::workflow::WorkflowStatus as D;
    use forge_proto::WorkflowStatus as W;
    match s {
        D::Running => W::Running,
        D::WaitingGate => W::WaitingGate,
        D::Paused => W::Paused,
        D::Completed => W::Completed,
        D::Failed => W::Failed,
        D::Cancelled => W::Cancelled,
    }
}

fn attempt_status(s: forge_core::workflow::AttemptStatus) -> forge_proto::AttemptStatus {
    use forge_core::workflow::AttemptStatus as D;
    use forge_proto::AttemptStatus as W;
    match s {
        D::Running => W::Running,
        D::Passed => W::Passed,
        D::Failed => W::Failed,
        D::Stopped => W::Stopped,
    }
}
