//! Telling you, with a notification of macOS, that a run nobody sits in
//! front of waits for your answer, or that a card is finished and Forge asks
//! whether it's done (spec §8.4); and that the work of a card you put in
//! Done didn't come in, which nothing asks you about (§10.1).
//!
//! Both are read from the event log, whose place is kept once you were
//! told: an ask made as forged stopped is told of when it's back, if it's
//! still open. Runs that ask since your Claude limit has reset are told of
//! together, by `reset`.

mod reset;

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::platform::notify::Notice;
use forge_core::approval::{ApprovalStatus, Ask};
use forge_core::arrival::News;
use forge_core::board::Column;
use forge_core::chat::Place;
use forge_store::card_arrivals::{self, Step};
use forge_store::{Connection, StoreError, approvals, cards, events, runs, workflow_runs};
use reset::Resets;
use serde::Deserialize;
use std::sync::Arc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// The notifier's place in the event log.
const CONSUMER: &str = "notifier";

/// The kind of event an ask is logged as.
const ASKED: &str = "approval.requested";

/// The kind of event a message is logged as: Forge says on a card that its
/// work didn't come in.
const POSTED: &str = "message.posted";

/// The most events read at once.
const EVENTS: u32 = 1000;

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

/// Tell of the asks made in `host`'s factory since the last look, and of the
/// cards in Done whose work didn't come in since.
async fn look(
    daemon: &Daemon,
    host: &FactoryHost,
    stop: &CancellationToken,
) -> Result<(), StoreError> {
    let last = *host.seq.borrow();
    let selecting = host.store.read(move |c| {
        let from = events::offset(c, CONSUMER)?;
        let since = || {
            let waits = logged(c, ASKED, (from, last), open_ask)?;
            Ok((waits, logged(c, POSTED, (from, last), left_out)?))
        };
        (from < last).then(since).transpose()
    });
    let told = tokio::select! {
        biased;
        () = stop.cancelled() => return Ok(()),
        told = selecting => told?,
    };
    let Some((waits, left_out)) = told.filter(|_| !stop.is_cancelled()) else {
        return Ok(());
    };
    let notices = [notice(&host.id, &waits), without_work(&host.id, &left_out)];
    for notice in notices.into_iter().flatten() {
        if let Err(e) = daemon.cfg.notices.show(notice).await {
            tracing::warn!(factory = %host.id, error = %e, "a notification wasn't shown");
        }
    }
    host.write(daemon.now_ms(), move |tx| {
        events::set_offset(tx, CONSUMER, last)
    })
    .await
}

/// What `tells` says of the events of `kind` logged after `from`, up to
/// `last`: of all of them, however long the log, as only that kind is read
/// (by its index), not every event.
fn logged<T>(
    c: &Connection,
    kind: &str,
    (from, last): (i64, i64),
    tells: impl Fn(&Connection, &events::Event) -> Result<Option<T>, StoreError>,
) -> Result<Vec<T>, StoreError> {
    let (mut after, mut told) = (from, Vec::new());
    loop {
        let find = events::Find {
            after: Some(after),
            before: Some(last.saturating_add(1)),
            kind: Some(kind),
            limit: EVENTS,
            ..events::Find::default()
        };
        let logged = events::find(c, &find)?;
        for event in &logged {
            told.extend(tells(c, event)?);
        }
        match logged.last() {
            Some(end) if logged.len() == EVENTS as usize => after = end.seq,
            _ => return Ok(told),
        }
    }
}

/// The card that `event` logged Forge's word on that its work didn't come
/// in, if it's in Done without it: any other card's asks you, or its bot
/// works on.
fn left_out(conn: &Connection, event: &events::Event) -> Result<Option<i64>, StoreError> {
    let news = News::deserialize(&event.data["news"]);
    let Ok(News::DidntComeIn { at_ms: said_at, .. }) = news else {
        return Ok(None);
    };
    let on = event.data["channel"].as_str().and_then(Place::read);
    let Some(Place::Card(number)) = on else {
        return Ok(None);
    };
    let arrival = card_arrivals::of_card(conn, number)?;
    let missed = arrival.filter(|arrival| arrival.step == Step::Back);
    let missed = missed.and_then(|arrival| arrival.missed);
    // It may have come in since, or not have come in once more.
    if missed.is_none_or(|missed| missed.at_ms != said_at) {
        return Ok(None);
    }
    let card = cards::get(conn, number)?;
    Ok(card
        .filter(|card| card.column == Column::Done)
        .map(|card| card.number))
}

/// The ask `event` logged, if it waits for you still and you're told of it:
/// whether a card is done, or one of a run that a routine or a workflow run
/// started.
fn open_ask(conn: &Connection, event: &events::Event) -> Result<Option<Waits>, StoreError> {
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

/// One notification for the `cards` in Done without their work, if there
/// are any.
fn without_work(factory: &str, cards: &[i64]) -> Option<Notice> {
    let (title, body) = match cards {
        [] => return None,
        [one] => (
            format!("#{one} didn't come in"),
            "It's in Done without its work. Open Forge to see why.",
        ),
        many => (
            format!("{} cards didn't come in", many.len()),
            "They're in Done without their work. Open Forge to see why.",
        ),
    };
    Some(Notice {
        title,
        subtitle: factory.into(),
        body: body.into(),
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Starter;
    use crate::redaction;
    use crate::testing::forged_with_factory;
    use forge_core::arrival::Cause;
    use forge_store::Tx;
    use forge_store::cards::By;

    /// Its work didn't come in twice since the last look, and you're told
    /// once: not while it asks you, but once it's in Done, unless the work
    /// is on its way again.
    #[tokio::test]
    async fn a_card_in_done_without_its_work_is_told_of_once() {
        let (_home, daemon, host) = forged_with_factory().await;
        let secrets = redaction::for_factory(&daemon, &host).await;
        let starter = Arc::new(Starter::new(&daemon, &host, secrets).expect("a starter"));
        let agreed = |tx: &mut Tx<'_>| card_arrivals::agreed(tx, 1, "/shop", "aaa", 9);
        let told = async || {
            let read = |c: &Connection| logged(c, POSTED, (0, i64::MAX), left_out);
            host.store.read(read).await.expect("read")
        };

        let made = |tx: &mut Tx<'_>| crate::testing::card(tx);
        host.write(1, made).await.expect("made");
        for at in [2, 3] {
            let starter = Arc::clone(&starter);
            let misses = move |tx: &mut Tx<'_>| {
                let arrival = agreed(tx)?;
                let cause = Cause::Check {
                    command: "make test".into(),
                    ran_out_ms: None,
                    printed: String::new(),
                };
                starter.didnt_come_in(tx, &arrival, "main", cause).map(drop)
            };
            host.write(at, misses).await.expect("missed");
        }
        assert!(told().await.is_empty(), "it asks you");

        let moves = |tx: &mut Tx<'_>| {
            let version = cards::get(tx.conn(), 1)?.expect("it").version;
            cards::move_to(tx, 1, version, Column::Done, By::You).map(drop)
        };
        host.write(4, moves).await.expect("moved");
        assert_eq!(told().await, [1]);

        host.write(5, move |tx| agreed(tx).map(drop))
            .await
            .expect("agreed");
        assert!(told().await.is_empty(), "it comes in again");
    }
}
