//! Starting a pairing: who wants one, by which way to the relay, and why
//! none came of it (docs/spec-relay.md §4.5, §5.9).
//!
//! What's done about it, and in which order, is `state`'s.

use super::keys::{self, Keys};
use super::paired::Refused;
use super::pairing::{AttemptId, NotStarted};
use super::pass;
use crate::platform::secrets::StoreError;
use forge_phone::keys::KeyError;
use forge_phone::pairing::{NoRandomness, PairingCode};
use forge_phone::relay::{Pass, RelayAddress};
use jiff::Timestamp;
use tokio::sync::oneshot;

/// What opens this Mac's place at a relay, and proves it to a phone there.
#[derive(Clone)]
pub(super) struct Way {
    pub(super) relay: RelayAddress,
    pub(super) pass: Pass,
    pub(super) keys: Keys,
}

/// The same place, opened with the same pass.
impl PartialEq for Way {
    fn eq(&self, other: &Self) -> bool {
        let of = |way: &Self| (way.relay.clone(), way.pass, way.keys.place);
        of(self) == of(other)
    }
}

/// A pairing somebody wants to start.
pub(super) struct Start {
    pub(super) relay: RelayAddress,
    /// The pass that was typed for it. `None`: the one that's kept.
    pub(super) typed: Option<Pass>,
    pub(super) done: oneshot::Sender<Result<Begun, WontStart>>,
}

impl Start {
    pub(super) fn refuse(self, why: WontStart) {
        // Who asked may have gone.
        let _ = self.done.send(Err(why));
    }
}

/// The pairings that are to be started, one after another.
#[derive(Default)]
pub(super) struct Starts {
    /// It waits for its turn.
    wanted: Option<Start>,
    /// One had its turn and isn't open yet: the secret store has it, the
    /// link, or `ready` or `taken`.
    pub(super) is_under_way: bool,
    /// Its way is there, for the link to go by.
    pub(super) ready: Option<(Start, Way)>,
    /// The relay took the pass that was typed for it, which is to be kept.
    pub(super) taken: Option<(Start, Way)>,
    /// The last phone was removed since it had its turn, and the keys in its
    /// way with it.
    pub(super) keys_gone: bool,
}

impl Starts {
    /// `start` is next, in place of any that still waits.
    pub(super) fn want(&mut self, start: Start) {
        if let Some(before) = self.wanted.replace(start) {
            before.refuse(WontStart::StillOpen);
        }
    }

    pub(super) fn is_any(&self) -> bool {
        self.wanted.is_some() || self.is_under_way
    }

    /// Whether one waits and nothing of the one before is left to do here.
    pub(super) fn waits(&self) -> bool {
        self.wanted.is_some() && !self.is_under_way
    }

    /// It's the turn of the one that waits.
    pub(super) fn take_up(&mut self) -> Option<Start> {
        let start = self.wanted.take()?;
        self.is_under_way = true;
        self.keys_gone = false;
        Some(start)
    }
}

/// An open pairing, for whoever started it.
pub(super) struct Begun {
    pub(super) id: AttemptId,
    pub(super) code: PairingCode,
    pub(super) until: Timestamp,
}

/// Why no pairing was started.
#[derive(Debug, thiserror::Error)]
pub(super) enum WontStart {
    #[error("no relay yet; name one with forge phone pair --relay <address>")]
    NoRelay,
    #[error(transparent)]
    NoRoom(#[from] Refused),
    #[error("{0} takes a Mac by its pass, and none is kept for it here")]
    NeedsPass(RelayAddress),
    #[error("{0} refused the pass that's kept for it")]
    KeptPassRefused(RelayAddress),
    #[error("{0} refused the pass")]
    PassRefused(RelayAddress),
    /// With what went wrong, in the link's words.
    #[error("{0} doesn't answer as a relay: {1}")]
    NoAnswer(RelayAddress, String),
    #[error(transparent)]
    Keys(#[from] keys::Unusable),
    #[error(transparent)]
    Pass(#[from] pass::Unusable),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("the phone that didn't come back can't be removed yet; try again")]
    StillThere,
    #[error(transparent)]
    NoRandomness(#[from] NoRandomness),
    #[error(transparent)]
    NoId(#[from] KeyError),
    #[error("a pairing is still open; try again")]
    StillOpen,
    #[error("the last phone was removed, and this Mac's keys with it; start again")]
    KeysGone,
}

impl From<NotStarted> for WontStart {
    fn from(why: NotStarted) -> Self {
        match why {
            // Its id is for forged alone.
            NotStarted::Open(_) => Self::StillOpen,
            NotStarted::NoRoom(why) => Self::NoRoom(why),
        }
    }
}
