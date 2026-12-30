//! What's known of the Mac's keys in the secret store once no phone needs
//! them (docs/spec-relay.md §4.6): whether some may be left there, and when
//! deleting them is tried again.
//!
//! Whether a phone or a pairing needs them is `state`'s to say, and deleting
//! them is one of its `errands`.

use super::paired::Paired;
use super::pairing::Wait;
use crate::platform::secrets::StoreError;
use jiff::{SignedDuration, Timestamp};

/// How soon it's tried again: a Keychain that refuses may do so for long.
const TRIED_AGAIN: SignedDuration = SignedDuration::from_secs(60);

pub(super) enum Leftover {
    Nothing,
    /// They go as soon as nobody needs them.
    Maybe {
        /// The log says already that they couldn't be deleted.
        is_said: bool,
    },
    /// They couldn't be deleted, and it isn't tried again before this is over.
    Stuck(Wait),
}

impl Leftover {
    /// As a forged that starts finds it. `phone.toml` stays when its last
    /// phone goes, so with it there may be keys that a forged before this
    /// one didn't get to delete.
    pub(super) fn of(paired: &Paired) -> Self {
        match paired.relay() {
            Some(_) => Self::Maybe { is_said: false },
            None => Self::Nothing,
        }
    }

    /// A pairing gets its keys now, and may make them.
    pub(super) fn may_be_made(&mut self) {
        *self = Self::Maybe { is_said: false };
    }

    /// Whether they're to be deleted now, if nobody needs them.
    pub(super) fn is_due(&self) -> bool {
        matches!(self, Self::Maybe { .. })
    }

    /// Whether there may be some, to be deleted now or later.
    pub(super) fn is_any(&self) -> bool {
        !matches!(self, Self::Nothing)
    }

    /// What came of deleting them.
    pub(super) fn tried(&mut self, deleted: Result<(), StoreError>, now: Timestamp) {
        let Err(why) = deleted else {
            *self = Self::Nothing;
            return;
        };
        if !matches!(self, Self::Maybe { is_said: true }) {
            tracing::warn!("this Mac's keys for its phones can't be deleted yet: {why}");
        }
        *self = Self::Stuck(Wait::new(now, TRIED_AGAIN));
    }

    /// The time is `now`.
    pub(super) fn tick(&mut self, now: Timestamp) {
        if matches!(self, Self::Stuck(wait) if wait.is_over(now)) {
            *self = Self::Maybe { is_said: true };
        }
    }

    /// When it's tried again.
    pub(super) fn until(&self) -> Option<Timestamp> {
        match self {
            Self::Stuck(wait) => Some(wait.until()),
            Self::Nothing | Self::Maybe { .. } => None,
        }
    }
}
