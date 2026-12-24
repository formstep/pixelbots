//! `routine.*` (spec §9.1): the factory's routines and how each is on
//! this Mac, switching them on and off, starting one by hand, and the kill
//! switch.

use super::{Failure, admitting, host, loaded, run_status, run_summary, wire};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::routines::{self, ByHandError, Here, Started};
use forge_core::Slug;
use forge_core::routine::{self, Action, Routine, Switch, Trigger};
use forge_proto::{
    FactoryParams, FireOutcome, FiredRun, FiredWorkflowRun, RoutineAction, RoutineFire,
    RoutineHistoryParams, RoutineInfo, RoutineList, RoutineParams, RoutineStarted, RoutineSwitch,
    RoutinesPaused, TriggerKind,
};
use forge_store::routines::{Fire, State};
use forge_store::{StoreError, routines as store};
use std::sync::Arc;

/// How each routine is here: its switch, and what last happened to it.
type Now = (Routine, State, Option<Fire>);

pub async fn list(daemon: &Daemon, p: FactoryParams) -> Result<RoutineList, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let here = &daemon.cfg.here;
    let named = loaded.factory.forge.routines.host.as_deref();
    let all: Vec<Routine> = loaded.factory.routines.values().cloned().collect();
    let (paused, all) = host
        .store
        .read(move |c| {
            let now = |a: Routine| {
                let name = a.name.as_str();
                let state = store::state(c, name, a.first_switch())?;
                let mut last = store::fires(c, name, 1)?;
                Ok::<Now, StoreError>((a, state, last.pop()))
            };
            let all = all.into_iter().map(now).collect::<Result<Vec<Now>, _>>()?;
            Ok((store::paused_at(c)?, all))
        })
        .await?;
    let runs_here = here.is(named);
    let starts = |switch| runs_here && paused.is_none() && switch == Switch::On;
    Ok(RoutineList {
        host: named.map(Into::into),
        here: runs_here,
        this_mac: here.name.clone(),
        paused_at_ms: paused,
        routines: all
            .into_iter()
            .map(|(routine, state, last)| {
                let next = starts(state.switch)
                    .then(|| next(&routine, here, daemon.now_ms()))
                    .flatten();
                info(&routine, state.switch, last.as_ref(), next)
            })
            .collect(),
    })
}

pub async fn get(daemon: &Daemon, p: RoutineParams) -> Result<RoutineInfo, Failure> {
    let params = FactoryParams { factory: p.factory };
    let all = list(daemon, params).await?.routines;
    all.into_iter()
        .find(|a| a.name == p.name)
        .ok_or_else(|| unknown(&p.name))
}

pub async fn history(
    daemon: &Daemon,
    p: RoutineHistoryParams,
) -> Result<Vec<RoutineFire>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let name = named(&host, &p.name)?.name;
    let limit = p.limit.min(500);
    let fires = host
        .store
        .read(move |c| store::fires(c, name.as_str(), limit))
        .await?;
    Ok(fires.iter().map(fire).collect())
}

pub async fn enable(daemon: &Daemon, p: RoutineParams) -> Result<RoutineInfo, Failure> {
    switch(daemon, p, Switch::On).await
}

pub async fn disable(daemon: &Daemon, p: RoutineParams) -> Result<RoutineInfo, Failure> {
    switch(daemon, p, Switch::Off).await
}

async fn switch(daemon: &Daemon, p: RoutineParams, to: Switch) -> Result<RoutineInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let name = named(&host, &p.name)?.name;
    host.write(daemon.now_ms(), move |tx| {
        store::switch(tx, name.as_str(), to)
    })
    .await?;
    get(daemon, p).await
}

/// Start a routine's bot by hand, on the Mac that runs them.
pub async fn run_now(daemon: &Arc<Daemon>, p: RoutineParams) -> Result<RoutineStarted, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let routine = named(&host, &p.name)?;
    let loaded = loaded(&host)?;
    let here = &daemon.cfg.here;
    let runs_them = loaded.factory.forge.routines.host.as_deref();
    if !here.is(runs_them) {
        let why = match runs_them {
            Some(other) => format!("the factory's routines run on {other}, not on this Mac"),
            None => format!(
                "no Mac runs the factory's routines. Name one in forge.toml, with \
                 `[routines]` and `host = \"{}\"` for this one",
                here.name.as_deref().unwrap_or("its name")
            ),
        };
        return Err(Failure::conflict(why));
    }
    match routines::by_hand(daemon, &host, loaded, routine).await {
        Ok(Started::Run(run)) => Ok(RoutineStarted::Run {
            run: Box::new(run_summary(&run)),
        }),
        Ok(Started::Workflow(run)) => Ok(RoutineStarted::WorkflowRun {
            number: wire(run.number),
            workflow: run.workflow,
        }),
        Err(ByHandError::HeldBack(why)) => Err(Failure::conflict(why)),
        Err(ByHandError::Store(e)) => Err(e.into()),
    }
}

/// The kill switch: nothing starts by itself until you say so again. What
/// routines started already goes on, for you to cancel.
///
/// The pause is kept first, on its own: it holds whatever listing what's
/// under way does. If that can't be listed, the answer is the failure,
/// which says so: an empty list would say nothing goes on.
pub async fn pause_all(daemon: &Daemon, p: FactoryParams) -> Result<RoutinesPaused, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    host.write(daemon.now_ms(), store::pause_all).await?;
    let listed = host
        .store
        .read(|c| Ok((store::under_way(c)?, store::workflows_under_way(c)?)))
        .await;
    let (under_way, workflow_runs) = listed.map_err(|e| {
        let why = format!(
            "every routine is paused, but what they started that still goes on can't be \
             listed: {e}"
        );
        Failure::internal(why)
    })?;
    Ok(RoutinesPaused {
        under_way: under_way.into_iter().map(wire).collect(),
        workflow_runs: workflow_runs.into_iter().map(wire).collect(),
    })
}

pub async fn resume_all(daemon: &Daemon, p: FactoryParams) -> Result<(), Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    host.write(daemon.now_ms(), store::resume_all).await?;
    Ok(())
}

/// The routine called `name`, of those in force.
fn named(host: &FactoryHost, name: &str) -> Result<Routine, Failure> {
    let loaded = loaded(host)?;
    Slug::new(name)
        .ok()
        .and_then(|name| loaded.factory.routines.get(&name).cloned())
        .ok_or_else(|| unknown(name))
}

fn unknown(name: &str) -> Failure {
    Failure::not_found(format!(
        "there's no routine `{name}` in force. `forge routine list` shows those there are"
    ))
}

fn next(routine: &Routine, here: &Here, now_ms: i64) -> Option<i64> {
    let Trigger::Schedule(schedule) = &routine.trigger else {
        return None;
    };
    let now = jiff::Timestamp::from_millisecond(now_ms).ok()?;
    let next = schedule.next(now, &here.zone)?;
    Some(next.timestamp().as_millisecond())
}

fn info(
    routine: &Routine,
    switch: Switch,
    last: Option<&Fire>,
    next_ms: Option<i64>,
) -> RoutineInfo {
    RoutineInfo {
        name: routine.name.to_string(),
        on: kind(&routine.trigger),
        when: routine.trigger.words(),
        project: routine.project.as_ref().map(ToString::to_string),
        action: match &routine.action {
            Action::Bot(bot) => RoutineAction::Bot {
                bot: bot.to_string(),
            },
            Action::Workflow(workflow) => RoutineAction::Workflow {
                workflow: workflow.to_string(),
            },
        },
        channel: routine.channel.as_ref().map(ToString::to_string),
        instruction: routine.instruction.clone(),
        guards: routine.guards.words(&routine.action),
        switch: match switch {
            Switch::On => RoutineSwitch::On,
            Switch::Off => RoutineSwitch::Off,
            Switch::Tripped => RoutineSwitch::Tripped,
        },
        last: last.map(fire),
        next_ms,
    }
}

fn kind(trigger: &Trigger) -> TriggerKind {
    match trigger {
        Trigger::Commit { .. } => TriggerKind::Commit,
        Trigger::PullRequest { .. } => TriggerKind::PullRequest,
        Trigger::Schedule(_) => TriggerKind::Schedule,
        Trigger::ErrorSource { .. } => TriggerKind::ErrorSource,
        Trigger::Card { .. } => TriggerKind::Card,
        Trigger::RunFinished { .. } => TriggerKind::RunFinished,
    }
}

fn fire(f: &Fire) -> RoutineFire {
    use forge_core::routine::FireOutcome as D;
    RoutineFire {
        event: routine::happened(&f.event_key),
        outcome: match f.outcome {
            D::Started => FireOutcome::Started,
            D::OverBudget => FireOutcome::OverBudget,
            D::TooDeep => FireOutcome::TooDeep,
            D::FactoryOverBudget => FireOutcome::FactoryOverBudget,
            D::NoProject => FireOutcome::NoProject,
            D::Refused => FireOutcome::Refused,
        },
        run: f.run.map(|(number, status)| FiredRun {
            number: wire(number),
            status: run_status(status),
        }),
        workflow_run: f.workflow_run.map(|(number, status)| FiredWorkflowRun {
            number: wire(number),
            status: super::workflows::status(status),
        }),
        fired_at_ms: f.fired_at_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{forged_with_factory, new_run};
    use forge_store::runs::{self, NewRun};

    /// A run a routine started, its status set to the SQL `status`.
    async fn a_run_in_status(host: &FactoryHost, status: &'static str) {
        let made = host.write(1, move |tx| {
            forge_store::snapshots::put(tx, "snap", "{}")?;
            forge_store::channels::ensure(tx, "all", "factory")?;
            let run = NewRun {
                routine: Some("nightly"),
                ..new_run("r", "developer", "all")
            };
            runs::insert(tx, run)?;
            tx.conn()
                .execute_batch(&format!("UPDATE runs SET status = {status} WHERE id = 'r'"))?;
            Ok(())
        });
        made.await.expect("the run is made");
    }

    /// The kill switch holds though what's under way can't be listed: a
    /// run a routine started has a status that isn't text, or one a
    /// later Forge wrote, which this one can't tell from a run that ended.
    /// The answer is the failure, which says that everything is paused.
    #[tokio::test]
    async fn everything_is_paused_though_whats_under_way_cant_be_listed() {
        for status in ["X'00'", "'a-status-of-later'"] {
            let (_home, daemon, host) = forged_with_factory().await;
            a_run_in_status(&host, status).await;

            let answer = pause_all(&daemon, FactoryParams { factory: None }).await;

            let failed = answer.expect_err("the list can't be read").into_rpc();
            assert!(
                failed.message.starts_with("every routine is paused"),
                "{status}: {}",
                failed.message
            );
            let paused = host.store.read(store::paused_at).await;
            assert!(
                paused.expect("read").is_some(),
                "{status}: the pause was kept"
            );
        }
    }
}
