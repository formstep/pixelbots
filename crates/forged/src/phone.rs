//! A phone's way into forged (docs/spec-relay.md §5): what the rest of
//! forged calls to pair one, list them and remove one.
//!
//! forged connects out to the relay you named, and only while a phone is
//! paired or you're pairing one. A paired phone calls what the lists in
//! `forge_proto::phone` name, and nothing else. What it writes is done once
//! (`writes`), and of what waits on you it answers what `answers` lets it.

pub(crate) mod answers;
mod awake;
mod away;
mod calls;
mod channels;
mod follows;
mod handlers;
mod here;
mod keys;
mod leftover;
mod link;
mod owed;
mod paired;
mod pairing;
mod pass;
mod pieces;
pub(crate) mod results;
mod serving;
mod standing;
mod starting;
mod state;
#[cfg(test)]
mod tests;
mod tries;
mod writes;

use crate::daemon::{Daemon, DaemonConfig};
use answers::Signer;
use forge_proto::{
    PhonePairAsks, PhonePairConfirmed, PhonePairStarted, PhonePassNeeded, PhoneRemoved,
    PhoneStatus, RpcError, code,
};
use handlers::Handlers;
use paired::Refused;
use pairing::{AttemptId, NotOpen};
use serving::{Service, Within};
use starting::{Start, WontStart};
use state::{NotRemoved, Progress, Shared, State, errands};
use std::future::pending;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep_until, timeout};
use tokio_util::task::TaskTracker;

/// How long a removal's answer waits for the keys to go with the last phone:
/// a Keychain may ask you something first.
const KEYS_WITHIN: Duration = Duration::from_secs(10);

/// How long forged waits for the relay to be left as it stops: 2 seconds for
/// the phones, 2 for the socket, and a little.
const LEFT_WITHIN: Duration = Duration::from_secs(5);

/// The Mac's phones.
pub struct Phones {
    /// Or why `phone.toml` can't be used: then no phone is served.
    shared: Result<Arc<Shared>, String>,
    /// What serves them and the writes they began, for whoever waits until
    /// it has ended.
    serving: TaskTracker,
}

impl std::fmt::Debug for Phones {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Phones").finish_non_exhaustive()
    }
}

impl Phones {
    /// The phones `phone.toml` in forged's folder holds. One that can't be
    /// used keeps forged from serving phones, and from nothing else.
    pub fn open(cfg: &DaemonConfig) -> Self {
        let name = cfg.here.name.as_deref().unwrap_or("Mac");
        let mac = name.strip_suffix(".local").unwrap_or(name).to_string();
        let state = paired::Paired::open(&cfg.data_dir).map(|paired| State::new(paired, mac));
        let (secrets, clock) = (cfg.secrets.clone(), Arc::clone(&cfg.here.clock));
        let shared = state.map(|state| Arc::new(Shared::new(state, secrets, clock)));
        Self {
            shared: shared.map_err(|why| {
                tracing::error!("no phone is served: {why}");
                why.to_string()
            }),
            serving: TaskTracker::new(),
        }
    }

    /// forged stops: end each phone's connection as TLS does, so that the
    /// phone knows it wasn't cut, and leave the relay before the next forged
    /// comes. A relay that takes too long is left as it is.
    pub async fn leave(&self) {
        if let Ok(shared) = &self.shared {
            shared.leaving.cancel();
            self.serving.close();
            if timeout(LEFT_WITHIN, self.serving.wait()).await.is_err() {
                tracing::warn!("the relay wasn't left in time");
            }
        }
    }

    fn shared(&self) -> Result<&Arc<Shared>, RpcError> {
        self.shared.as_ref().map_err(conflict)
    }

    /// Open a pairing through `relay`, or the paired phones' one, in place
    /// of the pairing that's open. Nothing is sent to anyone before a relay
    /// is named and has room for the phone here.
    pub async fn start(
        &self,
        relay: Option<&str>,
        pass: Option<&str>,
    ) -> Result<PhonePairStarted, RpcError> {
        let shared = self.shared()?;
        let relay = relay.map(str::parse).transpose().map_err(invalid)?;
        let typed = pass.map(pass::typed).transpose().map_err(invalid)?;
        let may = shared.with(move |state, _| state.may_start(relay));
        let relay = may.await.map_err(not_started)?;
        if typed.is_none() {
            shared.has_pass(&relay).await.map_err(not_started)?;
        }
        link::is_a_relay(&relay).await.map_err(not_started)?;
        let (done, begun) = oneshot::channel();
        let start = Start { relay, typed, done };
        shared.with(move |state, _| state.ask_for(start)).await;
        let begun = begun.await.map_err(|_stopping| {
            RpcError::new(code::SHUTTING_DOWN, "forged is stopping; try again")
        })?;
        let begun = begun.map_err(not_started)?;
        Ok(PhonePairStarted {
            pairing: begun.id.to_string(),
            code: begun.code.to_string(),
            expires_ms: begun.until.as_millisecond(),
        })
    }

    /// Wait for a phone that asks in the pairing with this id.
    pub async fn asks(&self, pairing: &str) -> Result<PhonePairAsks, RpcError> {
        let shared = self.shared()?;
        let id = AttemptId::named(pairing).map_err(conflict)?;
        loop {
            let asks = shared.with(move |state, now| state.asks(id, now)).await;
            match asks.map_err(conflict)? {
                Ok(asks) => return Ok(asks),
                Err(progress) => went_on(progress).await?,
            }
        }
    }

    /// Your answer to the phone that asks. A yes is done once the phone came
    /// back by its own door and that's saved.
    pub async fn confirm(&self, pairing: &str, yes: bool) -> Result<PhonePairConfirmed, RpcError> {
        let shared = self.shared()?;
        let id = AttemptId::named(pairing).map_err(conflict)?;
        let confirm = move |state: &mut State, now| state.confirm(id, yes, now);
        let progress = shared.with(confirm).await.map_err(conflict)?;
        if !yes {
            return Ok(PhonePairConfirmed { number: None });
        }
        let number = paired(progress).await?;
        Ok(PhonePairConfirmed {
            number: Some(number),
        })
    }

    /// End the pairing with this id. A phone that asks is told.
    pub async fn cancel(&self, pairing: &str) -> Result<(), RpcError> {
        self.confirm(pairing, false).await.map(drop)
    }

    /// The paired phones, and how it stands with their relay.
    pub async fn listed(&self) -> Result<PhoneStatus, RpcError> {
        let shared = self.shared()?;
        let here = shared.here.clone();
        let status = shared.with(move |state, now| state.status(&here, now));
        Ok(status.await)
    }

    /// Remove phone `number` for good. An error doesn't mean that it's still
    /// let in: only that it isn't out of `phone.toml`.
    pub async fn remove(&self, number: u32) -> Result<PhoneRemoved, RpcError> {
        let shared = self.shared()?;
        let (done, keys_went) = oneshot::channel();
        let remove = move |state: &mut State, now| state.remove(number, done, now);
        let name = shared.with(remove).await.map_err(not_removed)?;
        // Whether they went, or are still being deleted, is said below.
        let _ = timeout(KEYS_WITHIN, keys_went).await;
        let unfinished = shared.with(|state, _| state.unfinished()).await;
        Ok(PhoneRemoved { name, unfinished })
    }

    /// Whether phones may give signed answers from now on.
    pub async fn take_signed_answers(&self, are_taken: bool) -> Result<(), RpcError> {
        let take = move |state: &mut State, _| state.take_signed_answers(are_taken);
        let taken = self.shared()?.with(take).await;
        taken.map_err(|why| match why {
            Refused::Io(_) => RpcError::new(code::INTERNAL, why.to_string()),
            _ => conflict(why),
        })
    }

    /// What a signed answer of phone `number` is held against.
    async fn signer(&self, number: u32) -> Result<Signer, RpcError> {
        let shared = self.shared()?;
        Ok(shared.with(move |state, _| state.signer(number)).await)
    }
}

/// Wait until something happened in an open pairing since `progress` was
/// taken: a phone may ask now. An error if the pairing is over.
async fn went_on(mut progress: watch::Receiver<Progress>) -> Result<(), RpcError> {
    // Not marked as seen: a phone may have asked since.
    let is_open = *progress.borrow() == Progress::Open;
    if is_open {
        let changed = progress.changed().await;
        changed.map_err(|_over| conflict(NotOpen))?;
    }
    match &*progress.borrow() {
        Progress::Open => Ok(()),
        Progress::Paired(_) => Err(conflict(NotOpen)),
        Progress::Over(why) => Err(conflict(why)),
    }
}

/// The number of the phone, once it's paired.
async fn paired(mut progress: watch::Receiver<Progress>) -> Result<u32, RpcError> {
    let is_over = |stands: &Progress| *stands != Progress::Open;
    let stands = progress.wait_for(is_over).await;
    match &*stands.map_err(|_over| conflict(NotOpen))? {
        Progress::Paired(number) => Ok(*number),
        Progress::Over(why) => Err(conflict(why)),
        Progress::Open => unreachable!("it was waited for"),
    }
}

/// Serve the phones until forged stops.
pub async fn keep_connected(daemon: Arc<Daemon>) {
    if let Ok(shared) = &daemon.phones.shared {
        let shared = Arc::clone(shared);
        let service = Service {
            within: Within::default(),
            late: awake::LATE,
            calls: Arc::new(Handlers::new(Arc::clone(&daemon))),
        };
        serve(daemon, shared, service).await;
    }
}

/// Neither waits for the other: a secret store that hangs doesn't hold up
/// the connection, nor forged as it stops.
async fn serve(daemon: Arc<Daemon>, shared: Arc<Shared>, service: Service) {
    let errands = errands::run(Arc::clone(&shared));
    let keeps = link::keep(Arc::clone(&daemon), shared, service);
    let serves = async {
        tokio::select! {
            () = errands => {}
            () = keeps => {}
        }
    };
    daemon.phones.serving.track_future(serves).await;
}

/// Wait until then; without a time, for ever.
async fn until(at: Option<Instant>) {
    match at {
        Some(at) => sleep_until(at).await,
        None => pending().await,
    }
}

#[expect(clippy::needless_pass_by_value, reason = "it's what `map_err` gives")]
fn conflict(why: impl ToString) -> RpcError {
    RpcError::new(code::CONFLICT, why.to_string())
}

#[expect(clippy::needless_pass_by_value, reason = "it's what `map_err` gives")]
fn invalid(why: impl ToString) -> RpcError {
    RpcError::new(code::INVALID_PARAMS, why.to_string())
}

#[expect(clippy::needless_pass_by_value, reason = "it's what `map_err` gives")]
fn not_removed(why: NotRemoved) -> RpcError {
    let code = match why {
        NotRemoved::NotPaired(_) => code::NOT_FOUND,
        NotRemoved::StillThere(..) => code::INTERNAL,
    };
    RpcError::new(code, why.to_string())
}

fn not_started(why: WontStart) -> RpcError {
    let said = conflict(&why);
    match why {
        WontStart::NeedsPass(relay) | WontStart::KeptPassRefused(relay) => {
            said.with_data(PhonePassNeeded {
                needs_pass_for: relay.to_string(),
            })
        }
        _ => said,
    }
}
