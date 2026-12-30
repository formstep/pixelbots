//! What the phones need of the secret store, done beside the lock and never
//! under it: a Keychain that hangs, as when it asks you something, holds up
//! what waits for that secret, and no phone and no channel.
//!
//! [`State`] says what's to do. One runner does it, one thing after another,
//! so no key is made while the ones before are deleted.

use super::{Lookup, Shared, State, blocking};
use crate::phone::keys::{self, Keys};
use crate::phone::paired::Phone;
use crate::phone::pass;
use crate::phone::starting::{Start, Way, WontStart};
use crate::platform::secrets::{Store, StoreError};
use forge_phone::relay::RelayAddress;
use jiff::Timestamp;
use std::sync::Arc;
use tokio::sync::oneshot;

/// One thing to do at the secret store. The phones are those paired when it
/// was given out.
pub(in crate::phone) enum Errand {
    /// Get the way for a pairing, with new keys for a first phone.
    Prepare(Start, Vec<Phone>),
    /// Keep the pass that was typed for a pairing.
    KeepPass(Start, Way),
    /// Get the paired phones' way.
    LookUp(RelayAddress),
    /// No phone is paired, and no pairing open: delete the keys.
    ForgetKeys(Vec<Phone>),
}

/// What came of an [`Errand`].
pub(in crate::phone) enum Done {
    Prepared(Start, Result<Way, WontStart>),
    PassKept(Start, Result<Way, WontStart>),
    LookedUp(Result<Way, WontStart>),
    KeysForgotten(Result<(), StoreError>),
}

impl Errand {
    pub(in crate::phone) fn run(self, store: &Store) -> Done {
        match self {
            Self::Prepare(start, phones) => {
                let way = prepare(store, &start, &phones);
                Done::Prepared(start, way)
            }
            Self::KeepPass(start, way) => {
                let kept = pass::keep(store, &way.relay, &way.pass);
                Done::PassKept(start, kept.map(|()| way).map_err(WontStart::from))
            }
            Self::LookUp(relay) => Done::LookedUp(look_up(store, relay)),
            Self::ForgetKeys(phones) => Done::KeysForgotten(keys::forget_unused(store, &phones)),
        }
    }
}

fn prepare(store: &Store, start: &Start, phones: &[Phone]) -> Result<Way, WontStart> {
    let pass = start.typed.map_or_else(|| kept(store, &start.relay), Ok)?;
    Ok(Way {
        relay: start.relay.clone(),
        pass,
        keys: Keys::for_pairing(store, phones)?,
    })
}

fn look_up(store: &Store, relay: RelayAddress) -> Result<Way, WontStart> {
    let pass = kept(store, &relay)?;
    let keys = Keys::read(store)?;
    Ok(Way { relay, pass, keys })
}

fn kept(store: &Store, relay: &RelayAddress) -> Result<forge_phone::relay::Pass, WontStart> {
    pass::read(store, relay)?.ok_or_else(|| WontStart::NeedsPass(relay.clone()))
}

/// Do what there's to do, until forged stops.
pub(in crate::phone) async fn run(shared: Arc<Shared>) {
    loop {
        let Some(errand) = shared.with(State::next_errand).await else {
            shared.errands.notified().await;
            continue;
        };
        let store = shared.store.clone();
        let done = blocking(move || errand.run(&store)).await;
        shared.with(move |state, now| state.done(done, now)).await;
    }
}

impl Shared {
    /// Whether a pass is kept for `relay`, before anything is sent there.
    pub(in crate::phone) async fn has_pass(&self, relay: &RelayAddress) -> Result<(), WontStart> {
        let (store, relay) = (self.store.clone(), relay.clone());
        blocking(move || kept(&store, &relay).map(drop)).await
    }
}

/// What's said once the keys are gone that nobody needs any more.
pub(super) enum Word {
    /// No pairing came of this.
    Refused(Start, WontStart),
    /// The open one is over, for this reason.
    Over(String),
    /// The phone you removed is, with all that goes with it.
    Removed(oneshot::Sender<()>),
}

impl State {
    /// Whether [`Self::next_errand`] has one.
    pub(super) fn has_errand(&self) -> bool {
        let may_start = self.starts.waits() && !self.pairing.is_only_delivering();
        let is_asked = matches!(self.lookup, Lookup::Asked);
        may_start || is_asked || self.starts.has_pass_to_keep() || self.has_keys_to_forget()
    }

    /// What's to do at the secret store next.
    pub(in crate::phone) fn next_errand(&mut self, now: Timestamp) -> Option<Errand> {
        if let Some((start, way)) = self.starts.take_pass_to_keep() {
            return Some(Errand::KeepPass(start, way));
        }
        let phones = |state: &Self| state.paired.phones().to_vec();
        self.leftover.tick(now);
        if self.has_keys_to_forget() {
            return Some(Errand::ForgetKeys(phones(self)));
        }
        if let Some(start) = self.next_start(now) {
            self.leftover.may_be_made();
            return Some(Errand::Prepare(start, phones(self)));
        }
        if !matches!(self.lookup, Lookup::Asked) {
            return None;
        }
        let relay = self.paired.relay().cloned();
        if relay.is_none() {
            self.lookup = Lookup::Idle;
        }
        relay.map(Errand::LookUp)
    }

    pub(in crate::phone) fn done(&mut self, done: Done, now: Timestamp) {
        match done {
            Done::Prepared(start, Ok(way)) => self.starts.ready(start, way),
            Done::PassKept(start, Ok(way)) => self.open_up(start, way, now),
            Done::Prepared(start, Err(why)) | Done::PassKept(start, Err(why)) => {
                self.failed(start, why);
            }
            Done::LookedUp(way) => {
                self.lookup = Lookup::Idle;
                match way {
                    // The last phone may have gone meanwhile.
                    Ok(way) if !self.doors().is_empty() => self.way = Some(way),
                    Ok(_) => {}
                    Err(why) => self.lookup = Lookup::Failed(why),
                }
            }
            Done::KeysForgotten(deleted) => self.leftover.tried(deleted, now),
        }
        self.speak();
    }

    /// Without a paired phone, and with no pairing open or on its way, the
    /// Mac has no keys. True until they're deleted, or couldn't be.
    fn has_keys_to_forget(&self) -> bool {
        self.leftover.is_due() && self.needs_no_keys()
    }

    /// Whether there may be keys that nobody needs any more. A pairing that
    /// starts and lost them holds up their deletion, and doesn't need them.
    pub(super) fn has_keys_left(&self) -> bool {
        let is_kept_up = self.paired.phones().is_empty() && self.starts.are_keys_gone();
        self.leftover.is_any() && (self.needs_no_keys() || is_kept_up)
    }

    /// Whether the last phone's keys are still to go, also if a pairing holds
    /// that up: one whose phone is being refused, or one that starts.
    fn has_last_keys_to_forget(&self) -> bool {
        self.leftover.is_due() && self.paired.phones().is_empty()
    }

    fn needs_no_keys(&self) -> bool {
        self.paired.phones().is_empty() && !self.starts.is_under_way() && self.doors().is_empty()
    }

    /// Say `word`, but not before the keys are gone.
    pub(super) fn say(&mut self, word: Word) {
        self.words.push(word);
        self.speak();
    }

    fn speak(&mut self) {
        if self.has_keys_to_forget() {
            return;
        }
        let is_held_back = self.has_last_keys_to_forget();
        for word in std::mem::take(&mut self.words) {
            match word {
                // Who removed it waits for so long and no longer.
                Word::Removed(_) if is_held_back => self.words.push(word),
                Word::Refused(start, why) => start.refuse(why),
                Word::Over(why) => self.tell(super::Progress::Over(why)),
                // Who asked may have gone.
                Word::Removed(done) => drop(done.send(())),
            }
        }
    }
}
