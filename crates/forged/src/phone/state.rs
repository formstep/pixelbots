//! The open pairing, the paired phones and the Mac's keys behind one lock,
//! and what follows from each thing that happens to them
//! (docs/spec-relay.md §4.5): who's told, which phone is removed again,
//! which doors the relay is to open.
//!
//! No phone is removed and no key made between a question and its answer.
//! Much of it blocks on the disk or the secret store, so all of it runs off
//! the async runtime ([`Shared::with`]). The socket is `link`'s.

use super::keys::{self, Keys};
use super::paired::{Paired, Refused};
use super::pairing::{Answer, AttemptId, NotOpen, NotStarted, Over, Pairing, Step, Wait, Who};
use super::pass;
use crate::platform::secrets::{Store, StoreError};
use forge_core::Clock;
use forge_phone::keys::{KeyError, PublicKey, Signs as _};
use forge_phone::pairing::{NoRandomness, PairingCode, PairingSecret};
use forge_phone::relay::{Id, Pass, RelayAddress, place_id};
use forge_proto::phone::{HelloResult, MIN_PHONE_VERSION, PHONE_VERSION};
use forge_proto::{PhonePairAsks, Response};
use jiff::{SignedDuration, Timestamp};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, oneshot, watch};

/// How soon removing a phone that didn't come back is tried again.
const TRIED_AGAIN: SignedDuration = SignedDuration::from_secs(1);

/// The [`State`], for whoever is on the async runtime.
pub(super) struct Shared {
    state: Mutex<State>,
    clock: Arc<dyn Clock>,
    /// Something changed that the link has to look at.
    pub(super) changed: Notify,
}

impl Shared {
    pub(super) fn new(state: State, clock: Arc<dyn Clock>) -> Self {
        Self {
            state: Mutex::new(state),
            clock,
            changed: Notify::new(),
        }
    }

    /// Do `what` with the lock held, and have the link look if it finds
    /// something else then. It's done to the end, also when nobody waits for
    /// it any more.
    pub(super) async fn with<T: Send + 'static>(
        self: &Arc<Self>,
        what: impl FnOnce(&mut State, Timestamp) -> T + Send + 'static,
    ) -> T {
        let shared = Arc::clone(self);
        blocking(move || {
            let (done, is_changed) = shared.locked(|state, now| {
                let before = state.for_the_link();
                let done = what(state, now);
                (done, state.for_the_link() != before)
            });
            if is_changed {
                shared.changed.notify_one();
            }
            done
        })
        .await
    }

    /// What the link has to do now.
    pub(super) async fn look(self: &Arc<Self>) -> Look {
        let shared = Arc::clone(self);
        blocking(move || shared.locked(State::look)).await
    }

    fn locked<T>(&self, what: impl FnOnce(&mut State, Timestamp) -> T) -> T {
        let mut state = self.state.lock().expect("the phones' lock");
        // Not before the lock is held: to a wait that began meanwhile, the
        // clock would seem set back, and it would end.
        let now = self.now();
        what(&mut state, now)
    }

    pub(super) fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.clock.now_ms()).expect("the clock's time is a time")
    }
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    match tokio::task::spawn_blocking(work).await {
        Ok(done) => done,
        Err(why) => match why.try_into_panic() {
            Ok(panic) => std::panic::resume_unwind(panic),
            // The runtime is stopping, and this with it.
            Err(_) => std::future::pending().await,
        },
    }
}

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
    fn refuse(self, why: WontStart) {
        // Who asked may have gone.
        let _ = self.done.send(Err(why));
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

/// Why your answer did nothing.
#[derive(Debug, thiserror::Error)]
pub(super) enum NotTaken {
    #[error(transparent)]
    NotOpen(#[from] NotOpen),
    #[error("no phone asks to be paired yet")]
    NobodyAsks,
    #[error("you said yes already; the phone has 30 seconds to come back")]
    Answered,
    #[error(transparent)]
    NoDoor(#[from] KeyError),
}

/// How a pairing stands, for those that wait on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Progress {
    Open,
    /// The phone is back, and that's saved.
    Paired(u32),
    /// Why, in the Mac's words.
    Over(String),
}

/// The pairing that was started last.
struct Open {
    id: AttemptId,
    progress: watch::Sender<Progress>,
    /// You said yes.
    answered: bool,
}

/// Who may come in on a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Expected {
    /// That phone, by its key.
    Phone(u32, PublicKey),
    /// Whoever has the code.
    Pairing,
}

/// What the link has to do now.
pub(super) struct Look {
    /// The doors the relay is to have open.
    pub(super) doors: Vec<Id>,
    /// The last line for each of these channels.
    pub(super) answers: Vec<(u32, Response)>,
    /// The phones that are paired since the last look.
    pub(super) paired: Vec<u32>,
    /// Somebody wants to start a pairing.
    pub(super) starts: bool,
    /// When to look again at the latest.
    pub(super) until: Option<Timestamp>,
}

pub(super) struct State {
    store: Store,
    /// This Mac's name, as a phone shows it.
    mac: String,
    paired: Paired,
    pairing: Pairing,
    open: Option<Open>,
    start: Option<Start>,
    way: Option<Way>,
    /// What the pairing's channels are still to be answered.
    answers: Vec<Answer>,
    /// The phones that are paired since the last [`Self::look`].
    new: Vec<u32>,
    /// Paired by a forged that stopped before they came back, each with its
    /// wait once its door is open.
    unseen: BTreeMap<u32, Option<Wait>>,
    /// Didn't come back, and nobody lets them in any more. Each stays here
    /// until it's out of the file, with whether the log says why it isn't.
    leaving: BTreeMap<u32, bool>,
    /// The one of them whose pairing is told so once it's removed.
    not_back: Option<u32>,
}

impl State {
    pub(super) fn new(store: Store, paired: Paired, mac: String) -> Self {
        let unseen = paired.phones().iter().filter(|phone| phone.seen.is_none());
        Self {
            unseen: unseen.map(|phone| (phone.number, None)).collect(),
            store,
            mac,
            paired,
            pairing: Pairing::default(),
            open: None,
            start: None,
            way: None,
            answers: Vec::new(),
            new: Vec::new(),
            leaving: BTreeMap::new(),
            not_back: None,
        }
    }

    // ------------------------------------------------------- starting one

    /// The relay a pairing would go through, if one could start now. It's
    /// asked before anything is sent anywhere.
    pub(super) fn may_start(
        &self,
        relay: Option<RelayAddress>,
        is_typed: bool,
    ) -> Result<RelayAddress, WontStart> {
        let relay = relay.or_else(|| self.paired.relay().cloned());
        let relay = relay.ok_or(WontStart::NoRelay)?;
        self.paired.room(&relay)?;
        if !is_typed && pass::read(&self.store, &relay)?.is_none() {
            return Err(WontStart::NeedsPass(relay));
        }
        Ok(relay)
    }

    /// Have the link start this pairing, in place of any that waits for that.
    pub(super) fn ask_for(&mut self, start: Start) {
        if let Some(before) = self.start.replace(start) {
            before.refuse(WontStart::StillOpen);
        }
    }

    /// The pairing to start now, and the way to the relay for it. The one
    /// before is over then, and a phone of it that didn't come back is
    /// removed. `None`: there's none, or an answer of the one before is
    /// still on its way to its phone.
    pub(super) fn next_start(&mut self, now: Timestamp) -> Option<(Start, Way)> {
        self.tick(now);
        if self.start.is_none() || self.pairing.is_only_delivering() {
            return None;
        }
        if let Some(open) = &self.open
            && let Ok(Some(over)) = self.pairing.stop(open.id)
        {
            self.ended(over);
        }
        // A phone from before a restart is one of the pairing before, too.
        let unseen = std::mem::take(&mut self.unseen);
        self.leaving.extend(unseen.into_keys().map(|n| (n, false)));
        self.remove_leaving(now);
        let start = self.start.take()?;
        match self.way_for(&start) {
            Ok(way) => Some((start, way)),
            Err(why) => {
                self.failed(start, why);
                None
            }
        }
    }

    fn way_for(&self, start: &Start) -> Result<Way, WontStart> {
        if !self.leaving.is_empty() {
            return Err(WontStart::StillThere);
        }
        // Before a pass is kept: the paired phones need theirs.
        self.paired.room(&start.relay)?;
        let kept = || pass::read(&self.store, &start.relay);
        let pass = start.typed.map_or_else(kept, |pass| Ok(Some(pass)))?;
        Ok(Way {
            relay: start.relay.clone(),
            pass: pass.ok_or_else(|| WontStart::NeedsPass(start.relay.clone()))?,
            keys: Keys::for_pairing(&self.store, &self.paired)?,
        })
    }

    /// The relay took `way`: open the pairing and give its code.
    pub(super) fn begin(&mut self, start: Start, way: Way, now: Timestamp) {
        match self.begun(&start, way, now) {
            Ok(begun) => {
                let id = begun.id;
                // Nobody has the code then.
                if start.done.send(Ok(begun)).is_err()
                    && let Ok(Some(over)) = self.pairing.stop(id)
                {
                    self.ended(over);
                }
            }
            Err(why) => self.failed(start, why),
        }
    }

    fn begun(&mut self, start: &Start, way: Way, now: Timestamp) -> Result<Begun, WontStart> {
        if let Some(typed) = &start.typed {
            pass::keep(&self.store, &way.relay, typed)?;
        }
        let (id, secret) = (AttemptId::generate()?, PairingSecret::generate()?);
        let mac = way.keys.mac.public_key();
        let relay = way.relay.clone();
        let code = PairingCode {
            place: place_id(&way.keys.place),
            mac: mac.hash(),
            secret,
            relay: relay.clone(),
        };
        self.pairing
            .start(id, secret, mac, relay, &self.paired, now)?;
        self.way = Some(way);
        self.open = Some(Open {
            id,
            progress: watch::Sender::new(Progress::Open),
            answered: false,
        });
        let until = self.pairing.until().expect("an open pairing has an end");
        Ok(Begun { id, code, until })
    }

    /// No pairing came of `start`.
    pub(super) fn failed(&mut self, start: Start, why: WontStart) {
        self.forget_unused();
        start.refuse(why);
    }

    // ------------------------------------------------------ yours to call

    /// The phone that asks in the pairing `id`. Without one, what tells how
    /// the pairing goes on.
    pub(super) fn asks(
        &mut self,
        id: AttemptId,
        now: Timestamp,
    ) -> Result<Result<PhonePairAsks, watch::Receiver<Progress>>, NotOpen> {
        self.tick(now);
        Ok(match self.pairing.asks(id)? {
            Some(asks) => Ok(PhonePairAsks {
                name: asks.name().as_str().to_string(),
                digits: asks.digits().to_string(),
            }),
            None => Err(self.progress(id)?),
        })
    }

    fn progress(&self, id: AttemptId) -> Result<watch::Receiver<Progress>, NotOpen> {
        let open = self.open.as_ref().filter(|open| open.id == id);
        Ok(open.ok_or(NotOpen)?.progress.subscribe())
    }

    /// Your answer in the pairing `id`, and what tells what comes of it.
    pub(super) fn confirm(
        &mut self,
        id: AttemptId,
        yes: bool,
        now: Timestamp,
    ) -> Result<watch::Receiver<Progress>, NotTaken> {
        self.tick(now);
        let nobody_asks = self.pairing.asks(id)?.is_none();
        let progress = self.progress(id)?;
        if nobody_asks && *progress.borrow() == Progress::Open {
            if self.open.as_ref().is_some_and(|open| open.answered) {
                return Err(NotTaken::Answered);
            }
            if yes {
                return Err(NotTaken::NobodyAsks);
            }
        }
        let step = if yes {
            let door = Id::generate()?;
            let paired = &mut self.paired;
            let keep = |relay: &RelayAddress, new| paired.add(relay, new, now);
            self.pairing.yes(id, door, now, keep)?
        } else {
            self.pairing.no(id, now)?
        };
        if let Some(open) = &mut self.open {
            open.answered = yes;
        }
        self.after(step);
        Ok(progress)
    }

    // ------------------------------------------------------- the link's

    /// The way to the relay, while some door is to be open there.
    pub(super) fn way(&mut self) -> Result<Option<Way>, WontStart> {
        if self.way.is_none()
            && !self.doors().is_empty()
            && let Some(relay) = self.paired.relay()
        {
            let pass = pass::read(&self.store, relay)?;
            self.way = Some(Way {
                relay: relay.clone(),
                pass: pass.ok_or_else(|| WontStart::NeedsPass(relay.clone()))?,
                keys: Keys::read(&self.store)?,
            });
        }
        Ok(self.way.clone())
    }

    fn look(&mut self, now: Timestamp) -> Look {
        self.tick(now);
        let doors = self.doors();
        if doors.is_empty() && self.way.take().is_some() {
            self.forget_unused();
        }
        let retry = (!self.leaving.is_empty()).then(|| now.checked_add(TRIED_AGAIN).ok());
        let until = self.until().into_iter().chain(retry.flatten());
        Look {
            until: until.min(),
            doors,
            answers: std::mem::take(&mut self.answers)
                .into_iter()
                .map(|answer| (answer.ch, self.response(answer)))
                .collect(),
            paired: std::mem::take(&mut self.new),
            starts: self.start.is_some(),
        }
    }

    /// What [`Self::look`] would find, to see whether it's something else
    /// than before. Answers and new phones only get more until a look takes
    /// them, so their number says it.
    fn for_the_link(&self) -> impl PartialEq + use<> {
        (
            self.doors(),
            self.answers.len(),
            self.new.len(),
            self.start.is_some(),
            self.until(),
        )
    }

    /// When the first wait ends.
    fn until(&self) -> Option<Timestamp> {
        let unseen = self.unseen.values().flatten().map(|wait| wait.until());
        unseen.chain(self.pairing.until()).min()
    }

    fn doors(&self) -> Vec<Id> {
        let mut doors = self.pairing.doors(&self.paired);
        doors.retain(|door| !self.is_leaving(*door));
        doors
    }

    /// Whether `door` is one of a phone that didn't come back in time.
    fn is_leaving(&self, door: Id) -> bool {
        let mut phones = self.paired.phones().iter();
        phones.any(|phone| phone.door == door && self.leaving.contains_key(&phone.number))
    }

    fn response(&self, answer: Answer) -> Response {
        match answer.said {
            Ok(paired) => {
                let mut hello = self.hello(paired.number);
                hello.paired = Some(paired);
                Response::ok(answer.id.expect("a yes answers a hello"), hello)
            }
            Err(why) => Response::err(answer.id, why),
        }
    }

    /// The answer to phone `number`'s hello.
    pub(super) fn hello(&self, number: u32) -> HelloResult {
        let relay = self.paired.relay().map(ToString::to_string);
        HelloResult {
            daemon_version: env!("CARGO_PKG_VERSION").into(),
            phone: PHONE_VERSION,
            min_phone: MIN_PHONE_VERSION,
            mac: self.mac.clone(),
            relay: relay.expect("a phone was paired through a relay"),
            signed_answers: self.paired.signed_answers(),
            number,
            push: false,
            paired: None,
        }
    }

    /// The relay has the doors open now: the phones that have to come back
    /// can.
    pub(super) fn doors_are_open(&mut self, now: Timestamp) {
        for wait in self.unseen.values_mut() {
            wait.get_or_insert(Wait::for_a_phone(now));
        }
    }

    /// Whether phone `number` has its 30 seconds now, after a restart.
    #[cfg(test)]
    pub(super) fn is_waited_for(&self, number: u32) -> bool {
        self.unseen.get(&number).is_some_and(Option::is_some)
    }

    /// Whether somebody waits for what comes of the pairing.
    #[cfg(test)]
    pub(super) fn is_waited_on(&self) -> bool {
        let open = self.open.as_ref();
        open.is_some_and(|open| open.progress.receiver_count() > 0)
    }

    /// The relay says channel `ch` came in by `door`: whom to expect there.
    /// `None`: answer it with `close`, and make no `Channel`.
    pub(super) fn opened(&mut self, ch: u32, door: Id, now: Timestamp) -> Option<Expected> {
        self.tick(now);
        if self.is_leaving(door) {
            return None;
        }
        let who = self.pairing.opened(ch, door, &self.paired, now)?;
        Some(match who {
            Who::Paired(phone) => Expected::Phone(phone.number, phone.key.0),
            Who::Pairing => Expected::Pairing,
        })
    }

    /// Phone `number` proved its key at its own door. Whether it may stay:
    /// not when it came too late, or when that it came can't be saved. Then
    /// a forged that starts again would remove it, and it may try again.
    pub(super) fn came_in(&mut self, number: u32, now: Timestamp) -> bool {
        self.tick(now);
        let phone = self.paired.phones().iter().find(|p| p.number == number);
        let Some(phone) = phone.filter(|_| !self.leaving.contains_key(&number)) else {
            return false;
        };
        let (is_new, name) = (phone.seen.is_none(), phone.name.clone());
        if let Err(why) = self.paired.saw(number, now) {
            tracing::warn!(number, "can't save that a phone came in: {why}");
            if is_new {
                return false;
            }
        }
        self.unseen.remove(&number);
        if is_new {
            tracing::info!(number, name = name.as_str(), "a phone was paired");
            self.new.push(number);
        }
        let step = self.pairing.came_in(number, now);
        self.after(step);
        true
    }

    /// `line` came on the pairing's channel `ch`, whose handshake proved
    /// `key`.
    pub(super) fn line(&mut self, ch: u32, line: &str, key: PublicKey, now: Timestamp) {
        let step = self.pairing.line(ch, line, key, now);
        self.after(step);
        // Whoever waits for a phone to ask looks again.
        if let Some(open) = &self.open {
            open.progress.send_modify(|_| {});
        }
    }

    pub(super) fn closed(&mut self, ch: u32) {
        let step = self.pairing.closed(ch);
        self.after(step);
    }

    /// The connection to the relay is gone.
    pub(super) fn cut(&mut self) {
        self.answers.clear();
        let step = self.pairing.cut();
        self.after(step);
    }

    // ------------------------------------------------------ what follows

    /// The time is `now`: end what waited long enough.
    fn tick(&mut self, now: Timestamp) {
        let step = self.pairing.tick(now);
        self.after(step);
        let leaving = &mut self.leaving;
        self.unseen.retain(|number, wait| {
            let is_late = wait.is_some_and(|wait| wait.is_over(now));
            if is_late {
                leaving.insert(*number, false);
            }
            !is_late
        });
        self.remove_leaving(now);
    }

    fn after(&mut self, step: Step) {
        self.answers.extend(step.answer);
        if let Some(over) = step.over {
            self.ended(over);
        }
    }

    fn ended(&mut self, over: Over) {
        match over {
            // Said once it's removed, and not before.
            Over::NotBack(number) => {
                self.leaving.insert(number, false);
                self.not_back = Some(number);
            }
            Over::Paired(number) => self.tell(Progress::Paired(number)),
            over => {
                let why = over.to_string();
                tracing::info!("a pairing ended: {why}");
                self.tell(Progress::Over(why));
            }
        }
    }

    fn tell(&self, progress: Progress) {
        if let Some(open) = &self.open {
            open.progress.send_replace(progress);
        }
    }

    /// Take the phones that didn't come back out of the file. One that can't
    /// be stays shut out, and is tried again.
    fn remove_leaving(&mut self, now: Timestamp) {
        let numbers: Vec<u32> = self.leaving.keys().copied().collect();
        for number in numbers {
            match self.paired.remove(number) {
                Ok(phone) => {
                    let name = phone.name.as_str();
                    tracing::info!(number, name, "a phone that didn't come back was removed");
                }
                Err(Refused::NotPaired(_)) => {}
                Err(why) => {
                    let is_said = self.leaving.insert(number, true);
                    if is_said != Some(true) {
                        tracing::warn!(number, "a phone can't be removed yet: {why}");
                    }
                    continue;
                }
            }
            self.leaving.remove(&number);
            let step = self.pairing.removed(number, &self.paired, now);
            self.after(step);
            self.forget_unused();
            if self.not_back.take_if(|its| *its == number).is_some() {
                self.tell(Progress::Over(Over::NotBack(number).to_string()));
            }
        }
    }

    /// Without a paired phone, and with no pairing open, the Mac has no keys.
    fn forget_unused(&self) {
        if let Err(why) = keys::forget_unused(&self.store, &self.paired) {
            tracing::warn!("this Mac's keys for its phones can't be deleted: {why}");
        }
    }
}

#[cfg(test)]
mod tests;
