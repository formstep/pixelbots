//! Telling you, with a notification of macOS, that a run nobody sits in
//! front of waits for your answer (spec §8.4).
//!
//! The asks are read from the event log, whose place is kept once you were
//! told: an ask made as forged stopped is told of when it's back, if it's
//! still open.

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::platform::notify::Notice;
use forge_core::approval::ApprovalStatus;
use forge_store::{StoreError, approvals, events, runs, workflow_runs};
use std::sync::Arc;

/// The notifier's place in the event log.
const CONSUMER: &str = "notifier";

/// The kind of event an ask is logged as.
const ASKED: &str = "approval.requested";

/// The most asks read at once.
const ASKS: u32 = 1000;

/// Look in every factory for asks to tell of, until forged stops.
pub async fn keep_telling(daemon: Arc<Daemon>) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while !daemon.is_draining() {
        ticks.tick().await;
        for host in daemon.hosts() {
            if let Err(e) = look(&daemon, &host).await {
                tracing::error!(factory = %host.id, error = %e, "asks can't be told of");
            }
        }
    }
}

/// An ask of a run nobody sits in front of.
#[derive(Debug)]
struct Waits {
    bot: String,
    /// The automation, or the workflow run, that started its run.
    started_by: String,
}

/// Tell of the asks made in `host`'s factory since the last look.
async fn look(daemon: &Daemon, host: &FactoryHost) -> Result<(), StoreError> {
    let last = *host.seq.borrow();
    let waits = host
        .store
        .read(move |c| {
            let from = events::offset(c, CONSUMER)?;
            (from < last).then(|| asks(c, from, last)).transpose()
        })
        .await?;
    let Some(waits) = waits else {
        return Ok(());
    };
    if let Some(notice) = notice(&host.id, &waits)
        && let Err(e) = daemon.cfg.notices.show(notice).await
    {
        tracing::warn!(factory = %host.id, error = %e, "a notification wasn't shown");
    }
    host.write(daemon.now_ms(), move |tx| {
        events::set_offset(tx, CONSUMER, last)
    })
    .await
}

/// The asks logged after `from`, up to `last`, that wait for you: all of
/// them, however long the log, as only asks are read (by their kind's
/// index), not every event.
fn asks(c: &forge_store::Connection, from: i64, last: i64) -> Result<Vec<Waits>, StoreError> {
    let (mut after, mut waits) = (from, Vec::new());
    loop {
        let find = events::Find {
            after: Some(after),
            before: Some(last.saturating_add(1)),
            kind: Some(ASKED),
            limit: ASKS,
            ..events::Find::default()
        };
        let logged = events::find(c, &find)?;
        for event in &logged {
            waits.extend(open_ask(c, event)?);
        }
        match logged.last() {
            Some(end) if logged.len() == ASKS as usize => after = end.seq,
            _ => return Ok(waits),
        }
    }
}

/// The ask `event` logged, if it waits for you still and the run that asks
/// was started by an automation or a workflow run.
fn open_ask(
    conn: &forge_store::Connection,
    event: &events::Event,
) -> Result<Option<Waits>, StoreError> {
    if event.kind != ASKED {
        return Ok(None);
    }
    let Some(id) = event.data["id"].as_i64() else {
        return Ok(None);
    };
    let Some(ask) = approvals::get(conn, id)? else {
        return Ok(None);
    };
    let Some(run) = ask.run_id.filter(|_| ask.status == ApprovalStatus::Pending) else {
        return Ok(None);
    };
    let Some(run) = runs::get(conn, &run)? else {
        return Ok(None);
    };
    let started_by = match (run.automation, run.workflow_run) {
        (Some(automation), _) => automation,
        (None, Some(id)) => match workflow_runs::get(conn, &id)? {
            Some(w) => format!("{} #{}", w.workflow, w.number),
            None => return Ok(None),
        },
        (None, None) => return Ok(None),
    };
    Ok(Some(Waits {
        bot: run.bot,
        started_by,
    }))
}

/// One notification for all that `waits` in `factory`, if anything does.
fn notice(factory: &str, waits: &[Waits]) -> Option<Notice> {
    let (title, body) = match waits {
        [] => return None,
        [one] => (
            format!("{} is asking you", one.bot),
            format!("{} waits for your answer.", one.started_by),
        ),
        many => (
            format!("{} asks wait for you", many.len()),
            "Automated runs wait for your answers.".into(),
        ),
    };
    Some(Notice {
        title,
        subtitle: factory.into(),
        body: format!("{body} Open Forge to see what it is."),
    })
}
