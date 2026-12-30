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
    /// It had its turn. `None`: nobody had, or it's open, or nothing came of
    /// it.
    under_way: Option<UnderWay>,
}

struct UnderWay {
    step: Step,
    /// The last phone was removed since it had its turn, and the keys in its
    /// way with it.
    keys_gone: bool,
}

/// Who is to do something for it now.
enum Step {
    /// The secret store or the link, which has it.
    Theirs,
    /// Its way is there, for the link to go by.
    Ready(Start, Way),
    /// The relay took the pass that was typed for it, which is to be kept.
    PassToKeep(Start, Way),
}

impl Starts {
    /// `start` is next, in place of any that still waits.
    pub(super) fn want(&mut self, start: Start) {
        if let Some(before) = self.wanted.replace(start) {
            before.refuse(WontStart::StillOpen);
        }
    }

    pub(super) fn is_any(&self) -> bool {
        self.wanted.is_some() || self.is_under_way()
    }

    /// Whether one waits and nothing of the one before is left to do here.
    pub(super) fn waits(&self) -> bool {
        self.wanted.is_some() && !self.is_under_way()
    }

    /// Whether one had its turn and isn't open yet.
    pub(super) fn is_under_way(&self) -> bool {
        self.under_way.is_some()
    }

    /// It's the turn of the one that waits.
    pub(super) fn take_up(&mut self) -> Option<Start> {
        let start = self.wanted.take()?;
        self.under_way = Some(UnderWay {
            step: Step::Theirs,
            keys_gone: false,
        });
        Some(start)
    }

    /// The way for `start` is there.
    pub(super) fn ready(&mut self, start: Start, way: Way) {
        self.goes_on(Step::Ready(start, way));
    }

    pub(super) fn is_ready(&self) -> bool {
        matches!(self.step(), Some(Step::Ready(..)))
    }

    pub(super) fn take_ready(&mut self) -> Option<(Start, Way)> {
        self.is_ready().then(|| self.take_step()).flatten()
    }

    /// The relay took the pass that was typed for `start`.
    pub(super) fn pass_taken(&mut self, start: Start, way: Way) {
        self.goes_on(Step::PassToKeep(start, way));
    }

    pub(super) fn has_pass_to_keep(&self) -> bool {
        matches!(self.step(), Some(Step::PassToKeep(..)))
    }

    pub(super) fn take_pass_to_keep(&mut self) -> Option<(Start, Way)> {
        self.has_pass_to_keep().then(|| self.take_step()).flatten()
    }

    /// The Mac's keys go now: one that's under way has them no more.
    pub(super) fn lose_keys(&mut self) {
        if let Some(its) = &mut self.under_way {
            its.keys_gone = true;
        }
    }

    pub(super) fn are_keys_gone(&self) -> bool {
        self.under_way.as_ref().is_some_and(|its| its.keys_gone)
    }

    /// The one that was under way is open, or nothing came of it.
    pub(super) fn done(&mut self) {
        self.under_way = None;
    }

    fn step(&self) -> Option<&Step> {
        self.under_way.as_ref().map(|its| &its.step)
    }

    fn goes_on(&mut self, step: Step) {
        let keys_gone = self.are_keys_gone();
        self.under_way = Some(UnderWay { step, keys_gone });
    }

    /// Hand out what the step has.
    fn take_step(&mut self) -> Option<(Start, Way)> {
        let its = self.under_way.as_mut()?;
        match std::mem::replace(&mut its.step, Step::Theirs) {
            Step::Theirs => None,
            Step::Ready(start, way) | Step::PassToKeep(start, way) => Some((start, way)),
        }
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
