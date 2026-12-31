//! The open pairing and the paired phones behind one lock, and what follows
//! from each thing that happens to them (docs/spec-relay.md §4.5): who's
//! told, which phone is removed again, which doors the relay is to open.
//!
//! No phone is removed between a question and its answer. Some of it blocks
//! on the disk, so all of it runs off the async runtime ([`Shared::with`]).
//! The Mac's keys and the relay's pass are fetched and kept by [`errands`],
//! never with the lock held. The socket is `link`'s.

pub(super) mod errands;
mod removal;
mod status;

use super::answers::Signer;
use super::away::Away;
use super::here::Here;
use super::leftover::Leftover;
use super::paired::{Paired, Refused};
use super::pairing::{Answer, AttemptId, NotOpen, Over, Pairing, Step, Who};
use super::standing::Standing;
use super::starting::{Begun, Start, Starts, Way, WontStart};
use super::tries::Tries;
use crate::platform::secrets::Store;
use errands::Word;
use forge_core::Clock;
use forge_phone::keys::{KeyError, PublicKey, Signs as _};
use forge_phone::link::LinkError;
use forge_phone::pairing::{PairingCode, PairingSecret};
use forge_phone::relay::{Id, RelayAddress, place_id};
use forge_proto::phone::{HelloResult, MIN_PHONE_VERSION, PHONE_VERSION};
use forge_proto::{PhonePairAsks, Response};
use jiff::{SignedDuration, Timestamp};
pub(super) use removal::NotRemoved;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, watch};
use tokio_util::sync::CancellationToken;

/// How soon removing a phone that didn't come back is tried again.
const TRIED_AGAIN: SignedDuration = SignedDuration::from_secs(1);

/// The [`State`], for whoever is on the async runtime.
pub(super) struct Shared {
    state: Mutex<State>,
    clock: Arc<dyn Clock>,
    /// For the [`errands`] alone: nothing done with the lock held asks it.
    store: Store,
    /// Something changed that the link has to look at.
    pub(super) changed: Notify,
    /// There's an errand.
    errands: Notify,
    channels: AtomicU32,
    pub(super) here: Here,
    /// forged stops: each channel is ended as TLS does, and then the link.
    pub(super) leaving: CancellationToken,
}

impl Shared {
    pub(super) fn new(state: State, store: Store, clock: Arc<dyn Clock>) -> Self {
        Self {
            state: Mutex::new(state),
            clock,
            store,
            changed: Notify::new(),
            errands: Notify::new(),
            channels: AtomicU32::new(0),
            here: Here::default(),
            leaving: CancellationToken::new(),
        }
    }

    /// A number for a channel that none had since forged started. What a
    /// channel's task still had to say when it was ended comes late, and by
    /// the relay's number it could be taken for a later channel's.
    pub(super) fn next_channel(&self) -> u32 {
        self.channels.fetch_add(1, Ordering::Relaxed)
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
            let (done, is_changed) = shared.act(|state, now| {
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
        blocking(move || shared.act(State::look)).await
    }

    /// Do `what` with the lock held, and have an errand run if there's one.
    fn act<T>(&self, what: impl FnOnce(&mut State, Timestamp) -> T) -> T {
        let (done, has_errand) = self.locked(|state, now| {
            let done = what(state, now);
            (done, state.has_errand())
        });
        if has_errand {
            self.errands.notify_one();
        }
        done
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

/// What the link has to do now. Whatever is added here belongs in
/// [`State::for_the_link`] too, or the link sleeps through it.
pub(super) struct Look {
    /// The doors the relay is to have open.
    pub(super) doors: Vec<Id>,
    /// The last line for each of these channels.
    pub(super) answers: Vec<(u32, Response)>,
    /// The phones that are paired since the last look.
    pub(super) paired: Vec<u32>,
    /// Somebody wants to start a pairing.
    pub(super) starts: bool,
    /// The way for it is there: see [`State::take_ready`].
    pub(super) is_ready: bool,
    /// The paired phones' way is being looked up: see [`State::way`].
    pub(super) is_looked_up: bool,
    /// When to look again at the latest.
    pub(super) until: Option<Timestamp>,
}

/// How it stands with looking up the paired phones' way.
enum Lookup {
    Idle,
    Asked,
    /// Not said to the link yet.
    Failed(WontStart),
}

pub(super) struct State {
    /// This Mac's name, as a phone shows it.
    mac: String,
    paired: Paired,
    pairing: Pairing,
    open: Option<Open>,
    starts: Starts,
    way: Option<Way>,
    lookup: Lookup,
    leftover: Leftover,
    /// What's said once nothing is left to forget.
    words: Vec<Word>,
    /// What the pairing's channels are still to be answered.
    answers: Vec<Answer>,
    /// The phones that are paired since the last [`Self::look`].
    new: Vec<u32>,
    away: Away,
    standing: Standing,
    tries: Tries,
}

impl State {
    pub(super) fn new(paired: Paired, mac: String) -> Self {
        Self {
            away: Away::of(&paired),
            leftover: Leftover::of(&paired),
            mac,
            paired,
            pairing: Pairing::default(),
            open: None,
            starts: Starts::default(),
            way: None,
            lookup: Lookup::Idle,
            words: Vec::new(),
            answers: Vec::new(),
            new: Vec::new(),
            standing: Standing::default(),
            tries: Tries::default(),
        }
    }

    // ------------------------------------------------------- starting one

    /// The relay a pairing would go through, if one could start now. It's
    /// asked before anything is sent anywhere.
    pub(super) fn may_start(&self, relay: Option<RelayAddress>) -> Result<RelayAddress, WontStart> {
        let relay = relay.or_else(|| self.paired.relay().cloned());
        let relay = relay.ok_or(WontStart::NoRelay)?;
        self.paired.room(&relay)?;
        Ok(relay)
    }

    /// Start this pairing next, in place of any that waits for that.
    pub(super) fn ask_for(&mut self, start: Start) {
        self.starts.want(start);
    }

    /// The pairing to start now. The one before is over then, and a phone of
    /// it that didn't come back is removed. `None`: there's none, one is
    /// being started, or an answer of the one before is still on its way to
    /// its phone.
    pub(super) fn next_start(&mut self, now: Timestamp) -> Option<Start> {
        self.tick(now);
        if !self.starts.waits() || self.pairing.is_only_delivering() {
            return None;
        }
        if let Some(open) = &self.open
            && let Ok(Some(over)) = self.pairing.stop(open.id)
        {
            self.ended(over);
        }
        // A phone from before a restart is one of the pairing before, too.
        self.away.give_up_unseen();
        self.remove_leaving(now);
        let start = self.starts.take_up()?;
        // Before a pass is kept: the paired phones need theirs.
        let has_room = self.paired.room(&start.relay).map_err(WontStart::from);
        let why = match has_room {
            _ if self.away.is_any_leaving() => WontStart::StillThere,
            Ok(()) => return Some(start),
            Err(why) => why,
        };
        self.failed(start, why);
        None
    }

    /// The pairing whose way is there, for the link to go by.
    pub(super) fn take_ready(&mut self) -> Option<(Start, Way)> {
        self.starts.take_ready()
    }

    /// The relay took `way`: open the pairing and give its code. A pass that
    /// was typed for it is kept first.
    pub(super) fn begin(&mut self, start: Start, way: Way, now: Timestamp) {
        if start.typed.is_some() {
            self.starts.pass_taken(start, way);
        } else {
            self.open_up(start, way, now);
        }
    }

    fn open_up(&mut self, start: Start, way: Way, now: Timestamp) {
        // Its keys went with the last phone: the next ones are others.
        if self.starts.are_keys_gone() {
            return self.failed(start, WontStart::KeysGone);
        }
        self.starts.done();
        match self.begun(way, now) {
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

    fn begun(&mut self, way: Way, now: Timestamp) -> Result<Begun, WontStart> {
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
        self.starts.done();
        self.say(Word::Refused(start, why));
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

    /// The way to the relay, while some door is to be open there. `None`:
    /// none is, or it's looked up first, and the link rung once it's there.
    pub(super) fn way(&mut self) -> Result<Option<Way>, WontStart> {
        if self.way.is_none() && !self.doors().is_empty() {
            let before = std::mem::replace(&mut self.lookup, Lookup::Asked);
            if let Lookup::Failed(why) = before {
                self.lookup = Lookup::Idle;
                return Err(why);
            }
        }
        Ok(self.way.clone())
    }

    fn look(&mut self, now: Timestamp) -> Look {
        self.tick(now);
        let doors = self.doors();
        if doors.is_empty() {
            self.way = None;
        }
        let retry = self.away.is_any_leaving();
        let retry = retry.then(|| now.checked_add(TRIED_AGAIN).ok());
        let until = self.until().into_iter().chain(retry.flatten());
        Look {
            until: until.min(),
            doors,
            answers: std::mem::take(&mut self.answers)
                .into_iter()
                .map(|answer| (answer.ch, self.response(answer)))
                .collect(),
            paired: std::mem::take(&mut self.new),
            starts: self.starts.is_any(),
            is_ready: self.starts.is_ready(),
            is_looked_up: matches!(self.lookup, Lookup::Asked),
        }
    }

    /// What [`Self::look`] would find, to see whether it's something else
    /// than before. Answers and new phones only get more until a look takes
    /// them all, or [`Self::cut`] clears the answers, so their number says it.
    fn for_the_link(&self) -> impl PartialEq + use<> {
        (
            self.doors(),
            self.answers.len(),
            self.new.len(),
            (self.starts.is_any(), self.starts.is_ready()),
            matches!(self.lookup, Lookup::Asked),
            self.until(),
        )
    }

    /// When the first wait ends.
    fn until(&self) -> Option<Timestamp> {
        let (away, pairing) = (self.away.until(), self.pairing.until());
        let waits = [away, pairing, self.leftover.until()];
        waits.into_iter().flatten().min()
    }

    fn doors(&self) -> Vec<Id> {
        let mut doors = self.pairing.doors(&self.paired);
        doors.retain(|door| !self.is_leaving(*door));
        doors
    }

    /// Whether `door` is one of a phone that didn't come back in time.
    fn is_leaving(&self, door: Id) -> bool {
        let mut phones = self.paired.phones().iter();
        phones.any(|phone| phone.door == door && self.away.is_leaving(phone.number))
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

    /// Whether phone `number` may still be answered: not once it was removed,
    /// or is to be.
    pub(super) fn is_paired(&self, number: u32) -> bool {
        let mut phones = self.paired.phones().iter();
        phones.any(|phone| phone.number == number) && !self.away.is_leaving(number)
    }

    /// What a signed answer of phone `number` is held against.
    pub(super) fn signer(&self, number: u32) -> Signer {
        let mut phones = self.paired.phones().iter();
        let phone = phones.find(|phone| phone.number == number);
        let phone = phone.filter(|_| self.is_paired(number));
        let way = self.way.as_ref();
        Signer {
            is_taken: self.paired.signed_answers(),
            key: phone.and_then(|phone| phone.answer_key).map(|key| key.0),
            mac: way.map(|way| way.keys.mac.public_key().hash()),
        }
    }

    /// Take signed answers from now on, or none.
    pub(super) fn take_signed_answers(&mut self, are_taken: bool) -> Result<(), Refused> {
        self.paired.take_signed_answers(are_taken)
    }

    /// The relay answers, and nobody is in yet.
    pub(super) fn connected(&mut self, now: Timestamp) {
        self.standing.connected(now);
    }

    /// The relay ended the connection, or there's none to be had.
    pub(super) fn lost(&mut self, why: &LinkError, now: Timestamp) {
        self.standing.lost(why, now);
    }

    /// The paired phones' way can't be used, so nobody is connected to.
    pub(super) fn has_no_way(&mut self, why: &WontStart, now: Timestamp) {
        self.standing.away(why.to_string(), now);
    }

    /// These doors are on their way to the relay.
    pub(super) fn told(&mut self, doors: &[Id], now: Timestamp) {
        self.standing.told(doors);
        self.doors_are_open(now);
    }

    /// The relay has heard that these are the doors, the last it was told.
    pub(super) fn heard(&mut self, doors: Vec<Id>) {
        self.standing.heard(doors);
    }

    /// The relay has the doors open now: the phones that have to come back
    /// can.
    pub(super) fn doors_are_open(&mut self, now: Timestamp) {
        self.away.doors_are_open(now);
    }

    /// Remove phone `number` now, as a phone that didn't come back is.
    #[cfg(test)]
    pub(super) fn removed_now(&mut self, number: u32, now: Timestamp) {
        self.away.didnt_come_back(number);
        self.remove_leaving(now);
    }

    /// Whether phone `number` has its 30 seconds now, after a restart.
    #[cfg(test)]
    pub(super) fn is_waited_for(&self, number: u32) -> bool {
        self.away.is_waited_for(number)
    }

    /// Whether somebody waits for what comes of the pairing.
    #[cfg(test)]
    pub(super) fn is_waited_on(&self) -> bool {
        let open = self.open.as_ref();
        open.is_some_and(|open| open.progress.receiver_count() > 0)
    }

    /// Channel `ch` came in by `door`: whom to expect there. `None`: answer
    /// it with `close`, and make no `Channel`. The number is forged's own,
    /// of [`Shared::next_channel`], here and wherever a channel is named.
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
        let Some(phone) = phone.filter(|_| !self.away.is_leaving(number)) else {
            return false;
        };
        let (is_new, name) = (phone.seen.is_none(), phone.name.clone());
        if let Err(why) = self.paired.saw(number, now) {
            tracing::warn!(number, "can't save that a phone came in: {why}");
            if is_new {
                return false;
            }
        }
        self.away.came_back(number);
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
        self.standing.cut();
        let step = self.pairing.cut();
        self.after(step);
    }

    // ------------------------------------------------------ what follows

    /// The time is `now`: end what waited long enough.
    fn tick(&mut self, now: Timestamp) {
        let step = self.pairing.tick(now);
        self.after(step);
        self.away.tick(now);
        self.leftover.tick(now);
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
            Over::NotBack(number) => self.away.didnt_come_back(number),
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
}

#[cfg(test)]
mod tests;
