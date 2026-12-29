//! Telling you, with a notification of macOS, that a run nobody sits in
//! front of waits for your answer, or that a card is finished and Forge asks
//! whether it's done (spec §8.4).
//!
//! The asks are read from the event log, whose place is kept once you were
//! told: an ask made as forged stopped is told of when it's back, if it's
//! still open. Runs that ask since your Claude limit has reset are told of
//! together, by `reset`.

mod reset;

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::platform::notify::Notice;
use forge_core::approval::{ApprovalStatus, Ask};
use forge_store::{StoreError, approvals, events, runs, workflow_runs};
use reset::Resets;
use std::sync::Arc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// The notifier's place in the event log.
const CONSUMER: &str = "notifier";

/// The kind of event an ask is logged as.
const ASKED: &str = "approval.requested";

/// The most asks read at once.
const ASKS: u32 = 1000;

/// Owned separately from the background work that shutdown aborts: a
/// displayed notice's receipt must finish before another forged reads it.
#[derive(Debug)]
pub struct Telling {
    stop: CancellationToken,
    work: JoinHandle<()>,
}

/// Look in every factory for asks to tell of, until forged stops.
pub fn start(daemon: Arc<Daemon>) -> Telling {
    let stop = CancellationToken::new();
    let resets = Resets::open(&daemon.cfg.data_dir);
    let work = tokio::spawn(keep_telling(daemon, stop.clone(), resets));
    Telling { stop, work }
}

impl Telling {
    /// Stop selecting new notices as draining begins. An admitted display
    /// and its receipt are left alive until `stop` joins them.
    pub fn cancel(&self) {
        self.stop.cancel();
    }

    /// Join the display and receipt, if any, before releasing the daemon lock.
    pub async fn stop(self) {
        self.cancel();
        if let Err(e) = self.work.await {
            tracing::error!(error = %e, "the notifier stopped unexpectedly");
        }
    }
}

async fn keep_telling(daemon: Arc<Daemon>, stop: CancellationToken, mut resets: Resets) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            () = stop.cancelled() => break,
            _ = ticks.tick() => {}
        }
        if daemon.is_draining() {
            break;
        }
        tell(&daemon, &stop, &mut resets).await;
    }
}

/// One look across the factories and the account-wide reset.
async fn tell(daemon: &Daemon, stop: &CancellationToken, resets: &mut Resets) {
    for host in daemon.hosts() {
        if stop.is_cancelled() {
            return;
        }
        if let Err(e) = look(daemon, &host, stop).await {
            tracing::error!(factory = %host.id, error = %e, "asks can't be told of");
        }
    }
    if let Err(e) = resets.look(daemon, stop).await {
        tracing::error!(error = %e, "a reset of your limit can't be told of");
    }
}

/// An ask nobody sits in front of.
#[derive(Debug)]
struct Waits {
    /// Who asks: a bot, or `forge`.
    bot: String,
    /// What the notification says of it when it's the only one: the
    /// routine or the workflow run that waits, or the card.
    says: String,
}

/// Tell of the asks made in `host`'s factory since the last look.
async fn look(
    daemon: &Daemon,
    host: &FactoryHost,
    stop: &CancellationToken,
) -> Result<(), StoreError> {
    let last = *host.seq.borrow();
    let selecting = host.store.read(move |c| {
        let from = events::offset(c, CONSUMER)?;
        (from < last).then(|| asks(c, from, last)).transpose()
    });
    let waits = tokio::select! {
        biased;
        () = stop.cancelled() => return Ok(()),
        waits = selecting => waits?,
    };
    let Some(waits) = waits.filter(|_| !stop.is_cancelled()) else {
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

/// The ask `event` logged, if it waits for you still and you're told of it:
/// whether a card is done, or one of a run that a routine or a workflow run
/// started.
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
    let ask = approvals::get(conn, id)?;
    let Some(ask) = ask.filter(|ask| ask.status == ApprovalStatus::Pending) else {
        return Ok(None);
    };
    if let Ask::Done(card) = &ask.ask {
        let ended = match &card.workflow {
            Some(workflow) => format!("has gone through {workflow}"),
            None => "is finished".into(),
        };
        return Ok(Some(Waits {
            bot: ask.requested_by,
            says: format!("#{} {ended}: done? Open Forge to answer.", card.card),
        }));
    }
    let Some(run) = ask.run_id else {
        return Ok(None);
    };
    let Some(run) = runs::get(conn, &run)? else {
        return Ok(None);
    };
    let started_by = match (run.routine, run.workflow_run) {
        (Some(routine), _) => routine,
        (None, Some(id)) => match workflow_runs::get(conn, &id)? {
            Some(w) => format!("{} #{}", w.workflow, w.number),
            None => return Ok(None),
        },
        (None, None) => return Ok(None),
    };
    Ok(Some(Waits {
        bot: run.bot,
        says: format!("{started_by} waits for your answer. Open Forge to see what it is."),
    }))
}

/// One notification for all that `waits` in `factory`, if anything does.
fn notice(factory: &str, waits: &[Waits]) -> Option<Notice> {
    let (title, body) = match waits {
        [] => return None,
        [one] => (format!("{} is asking you", one.bot), one.says.clone()),
        many => (
            format!("{} asks wait for you", many.len()),
            "Open Forge to see what they are.".into(),
        ),
    };
    Some(Notice {
        title,
        subtitle: factory.into(),
        body,
    })
}
