//! Your yes brings a card's work into the branch it goes back to (spec
//! §10.1, ADR 46): in the background, for each folder one card at a time
//! and in the order of your yeses. The steps are [`coming`]'s, and what
//! follows is the board's ([`crate::board`]).
//!
//! Only your yes to a card at a commit makes an arrival
//! ([`forge_store::card_arrivals`]); nothing here begins one. How far one
//! got is stored, and a forged stopped in between goes on from the merge
//! again.

mod checking;
mod coming;

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use forge_store::StoreError;
use forge_store::card_arrivals::{self, Arrival};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

/// The cards' work that comes in now, by the folder it comes into, which
/// may be one of several factories.
#[derive(Debug, Default)]
pub struct UnderWay {
    jobs: Mutex<HashMap<String, Job>>,
    woken: Notify,
}

#[derive(Debug)]
struct Job {
    factory: String,
    card: i64,
    turn: Option<i64>,
    stop: CancellationToken,
}

impl UnderWay {
    /// You said yes to a card, or took one back: look at once.
    pub fn wake(&self) {
        self.woken.notify_one();
    }

    /// Stop the commands of every check, as forged stops.
    pub fn stop_all(&self) {
        self.jobs().values().for_each(|job| job.stop.cancel());
    }

    pub fn is_empty(&self) -> bool {
        self.jobs().is_empty()
    }

    /// Stop what goes on for a yes that isn't among the `coming` of
    /// `factory` any more.
    fn stop_the_over(&self, factory: &str, coming: &[Arrival]) {
        for job in self.jobs().values().filter(|job| job.factory == factory) {
            let goes_on = |a: &Arrival| (a.card, a.turn) == (job.card, job.turn);
            if !coming.iter().any(goes_on) {
                job.stop.cancel();
            }
        }
    }

    fn has(&self, factory: &str, card: i64) -> bool {
        let is_it = |job: &Job| job.factory == factory && job.card == card;
        self.jobs().values().any(is_it)
    }

    fn jobs(&self) -> MutexGuard<'_, HashMap<String, Job>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The one card whose work comes into a folder now, until it's dropped.
struct Turn {
    daemon: Arc<Daemon>,
    repository: String,
    stop: CancellationToken,
}

impl Turn {
    /// `None` while another goes on there.
    fn take(daemon: &Arc<Daemon>, host: &FactoryHost, arrival: &Arrival) -> Option<Self> {
        let mut jobs = daemon.arriving.jobs();
        if jobs.contains_key(&arrival.repository) {
            return None;
        }
        let stop = CancellationToken::new();
        let job = Job {
            factory: host.id.clone(),
            card: arrival.card,
            turn: arrival.turn,
            stop: stop.clone(),
        };
        jobs.insert(arrival.repository.clone(), job);
        Some(Self {
            daemon: Arc::clone(daemon),
            repository: arrival.repository.clone(),
            stop,
        })
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.daemon.arriving.jobs().remove(&self.repository);
    }
}

/// Look in every factory, again and again and after each yes, until forged
/// stops.
pub async fn keep_looking(daemon: Arc<Daemon>) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while !daemon.is_draining() {
        tokio::select! {
            _ = ticks.tick() => {}
            () = daemon.arriving.woken.notified() => {}
        }
        for host in daemon.hosts() {
            if let Err(e) = look(&daemon, &host).await {
                tracing::error!(factory = %host.id, error = %e, "cards' work can't be looked at");
            }
        }
    }
}

/// Stop what you took back, put back the copies that leaves, and begin with
/// the first card of each folder where none is under way.
async fn look(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>) -> Result<(), StoreError> {
    let read =
        |c: &forge_store::Connection| Ok((card_arrivals::coming(c)?, card_arrivals::to_clean(c)?));
    let (coming, to_clean) = host.store.read(read).await?;
    daemon.arriving.stop_the_over(&host.id, &coming);
    for over in to_clean {
        if !daemon.arriving.has(&host.id, over.card) {
            checking::put_back(daemon, host, over.card).await?;
        }
    }
    let mut folders = HashSet::new();
    for arrival in coming {
        if !folders.insert(arrival.repository.clone()) {
            continue;
        }
        if let Some(turn) = Turn::take(daemon, host, &arrival) {
            daemon.in_background(work(turn, Arc::clone(host), arrival));
        }
    }
    Ok(())
}

/// Bring the work of `arrival` in, and have the next one begin if that came
/// to an end.
async fn work(turn: Turn, host: Arc<FactoryHost>, arrival: Arrival) {
    let (daemon, card) = (Arc::clone(&turn.daemon), arrival.card);
    let came = coming::come_in(&daemon, &host, arrival, &turn.stop).await;
    drop(turn);
    match came {
        Ok(true) => daemon.arriving.wake(),
        Ok(false) => {}
        Err(e) => tracing::error!(card, error = %e, "a card's work can't come in yet"),
    }
}
