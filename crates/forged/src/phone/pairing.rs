//! The rules of pairing a phone (docs/spec-relay.md §4.5) and of who comes
//! in by which door.
//!
//! It's a state alone: it has no socket, clock, file or randomness. Each
//! call is something that happened, with the time it happened at, and says
//! what to do about it as a [`Step`]. Afterwards the caller sends the relay
//! [`Pairing::doors`] if they changed, drops the pairing's `Channel` once
//! its door is gone, and calls [`Pairing::tick`] at [`Pairing::until`].
//!
//! One lock holds this and the paired phones, so that no phone is removed
//! between a question and its answer. The Mac's keys aren't under it: a
//! pairing whose keys went meanwhile isn't started (`state`).

use super::calls::{Call, Door, Hello, Session};
use super::paired::{Key, Name, NewPhone, Paired, Phone, Refused};
use forge_phone::keys::{KeyError, PublicKey};
use forge_phone::pairing::{PairingSecret, digits};
use forge_phone::relay::{Hex, Id, RelayAddress};
use forge_proto::phone::{self as wire, WhyNotPaired};
use forge_proto::{Incoming, Request, RpcError, code, decode};
use jiff::{SignedDuration, Timestamp};
use std::fmt;

/// How long a pairing code is good, your answer included.
const GOOD_FOR: SignedDuration = SignedDuration::from_secs(120);
/// How long the pairing door stays open for its answer to arrive.
const DELIVERED_WITHIN: SignedDuration = SignedDuration::from_secs(2);
/// How long a phone that's paired now has to come in by its own door.
const BACK_WITHIN: SignedDuration = SignedDuration::from_secs(30);

/// A wait by the wall clock, which goes on while the Mac sleeps.
#[derive(Debug, Clone, Copy)]
pub(super) struct Wait {
    from: Timestamp,
    most: SignedDuration,
}

impl Wait {
    pub(super) fn new(from: Timestamp, most: SignedDuration) -> Self {
        Self { from, most }
    }

    /// For a phone to come in by its own door, open since `from`.
    pub(super) fn for_a_phone(from: Timestamp) -> Self {
        Self::new(from, BACK_WITHIN)
    }

    /// Also when the clock was set back to before it began. Set back by
    /// less, the wait gets longer by that much.
    pub(super) fn is_over(self, now: Timestamp) -> bool {
        let waited = now.duration_since(self.from);
        waited.is_negative() || waited >= self.most
    }

    pub(super) fn until(self) -> Timestamp {
        self.from.checked_add(self.most).unwrap_or(Timestamp::MAX)
    }
}

/// Which pairing somebody on this Mac means. Whoever started one has its
/// id, so a `y` typed under one phone's digits never pairs the phone of a
/// later pairing. It's random: the digits are few enough to be tried for,
/// and the code may have been seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AttemptId(Id);

impl AttemptId {
    pub(super) fn generate() -> Result<Self, KeyError> {
        Id::generate().map(Self)
    }

    /// The one a client names. What's no id names no open pairing.
    pub(super) fn named(text: &str) -> Result<Self, NotOpen> {
        Hex::parse(text).map(Self).ok_or(NotOpen)
    }
}

/// For whoever started it, and nobody else.
impl fmt::Display for AttemptId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The pairing that was named isn't the open one: it ended, or never was.
/// Whether another is open isn't said.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("this pairing is over")]
pub(super) struct NotOpen;

/// Why no pairing was started.
#[derive(Debug, thiserror::Error)]
pub(super) enum NotStarted {
    /// The one to [`Pairing::stop`] first. Its id is for forged alone, not
    /// for whoever wanted to start.
    #[error("a pairing is still open")]
    Open(AttemptId),
    #[error(transparent)]
    NoRoom(#[from] Refused),
}

/// How a pairing ended, in the Mac's words. None has any of the phone's.
#[derive(Debug, thiserror::Error)]
pub(super) enum Over {
    #[error("paired as phone {0}")]
    Paired(u32),
    /// The caller removes that phone again.
    #[error("the phone didn't come back; start again")]
    NotBack(u32),
    #[error("the phone was removed before it came back")]
    Removed,
    #[error("the pairing was ended on this Mac")]
    Ended,
    #[error("the time is up; start again")]
    TimeUp,
    #[error("the phone left; start again")]
    Left,
    #[error("what came in couldn't be paired; start again")]
    TurnedAway,
    #[error("the last phone was removed, and this Mac's keys with it; start again")]
    KeysGone,
    #[error("the phone couldn't be kept: {0}")]
    NotKept(Refused),
}

/// The one answer a pairing's channel gets. The caller sends it and then
/// ends the channel's TLS; the door stays open a little for it to arrive.
#[derive(Debug, PartialEq)]
pub(super) struct Answer {
    pub(super) ch: u32,
    /// `None`: what came was no request.
    pub(super) id: Option<u64>,
    pub(super) said: Result<wire::Paired, RpcError>,
}

/// What came of something that happened.
#[derive(Debug, Default)]
#[must_use]
pub(super) struct Step {
    pub(super) answer: Option<Answer>,
    pub(super) over: Option<Over>,
}

impl Step {
    fn over(over: Over) -> Self {
        Self {
            answer: None,
            over: Some(over),
        }
    }
}

/// A phone that showed the secret and waits for your answer.
pub(super) struct Asks {
    /// Its hello's, to answer it by.
    id: u64,
    name: Name,
    key: PublicKey,
    answer_key: Option<PublicKey>,
    digits: String,
}

impl Asks {
    pub(super) fn name(&self) -> &Name {
        &self.name
    }

    /// What the phone shows too, if nobody stands between.
    pub(super) fn digits(&self) -> &str {
        &self.digits
    }
}

/// Without the digits, so that no log holds them.
impl fmt::Debug for Asks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Asks")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// The channel that's in by the pairing door, with the gate for its lines.
#[derive(Debug)]
struct In {
    ch: u32,
    session: Session,
}

#[derive(Debug)]
enum Stage {
    /// The code is good. The door is open to one channel after another
    /// until one says something.
    Waiting(Option<In>),
    /// The one hello was read and was right: the phone that's in waits for
    /// your answer.
    Asking { by: In, asks: Asks },
    /// The one hello was answered, or whatever came in its place. Over once
    /// neither is waited for.
    Answered {
        /// The channel its answer is on the way by.
        delivering: Option<(u32, Wait)>,
        /// The phone that's paired now and has to come in by its own door.
        back: Option<(u32, Wait)>,
    },
}

#[derive(Debug)]
struct Attempt {
    id: AttemptId,
    secret: PairingSecret,
    /// The Mac's key, which the digits are made of.
    mac: PublicKey,
    /// The one the code names, and the phone is kept with.
    relay: RelayAddress,
    good: Wait,
    stage: Stage,
}

impl Attempt {
    /// Answer channel `ch`. Nothing else is read from it.
    fn answer(
        &mut self,
        ch: u32,
        id: Option<u64>,
        said: Result<wire::Paired, RpcError>,
        now: Timestamp,
    ) -> Answer {
        let wait = |most| Wait { from: now, most };
        let number = said.as_ref().ok().map(|paired| paired.number);
        self.stage = Stage::Answered {
            delivering: Some((ch, wait(DELIVERED_WITHIN))),
            back: number.map(|number| (number, wait(BACK_WITHIN))),
        };
        Answer { ch, id, said }
    }

    /// The phone behind a hello, if it shows this pairing's secret.
    fn asks(
        &self,
        id: u64,
        hello: &wire::HelloParams,
        key: PublicKey,
        now: Timestamp,
    ) -> Result<Asks, RpcError> {
        let pair = hello.pair.as_ref().filter(|pair| {
            let shown = Hex::parse(&pair.secret).map(|hex| PairingSecret::new(hex.0));
            !self.good.is_over(now) && shown == Some(self.secret)
        });
        let pair = pair.ok_or_else(|| not_paired(WhyNotPaired::BadCode))?;
        let answer_key = pair.answer_key.clone().map(Key::try_from).transpose();
        let answer_key = answer_key
            .map_err(|why| RpcError::new(code::INVALID_PARAMS, format!("answer_key: {why}")))?
            .map(|key| key.0);
        Ok(Asks {
            id,
            name: Name::claimed(&pair.name),
            key,
            answer_key,
            digits: digits(&self.mac, &key, answer_key.as_ref(), &self.secret),
        })
    }
}

/// The pairing hello `req` is, with its id, if the gate takes it.
fn hello(session: &mut Session, req: &Request) -> Result<(u64, Hello), RpcError> {
    match session.check(req)? {
        Call::Hello(hello) => Ok((req.id, hello)),
        Call::Read(_) => Err(forbidden("a pairing channel can't read")),
        Call::Write(_) => Err(forbidden("a pairing channel can't write")),
    }
}

fn forbidden(why: &str) -> RpcError {
    RpcError::new(code::FORBIDDEN, why)
}

/// What a phone that isn't let in is told: `why` for the app to go by, and
/// the same in words. How the pairing really ended is the Mac's to know.
fn not_paired(why: WhyNotPaired) -> RpcError {
    let said = match why {
        WhyNotPaired::BadCode => {
            "this pairing code is used up or wrong; make a new one with forge phone pair"
        }
        WhyNotPaired::Refused => "pairing was refused on the Mac",
        WhyNotPaired::NotConfirmed => "nobody confirmed on the Mac in time",
    };
    forbidden(said).with_data(wire::NotPaired { why })
}

/// Who came in by a door, and so whose key the channel expects.
#[derive(Debug, PartialEq)]
pub(super) enum Who<'a> {
    Paired(&'a Phone),
    /// Whoever has the code: any key, and nothing but its hello.
    Pairing,
}

/// The one pairing there may be.
#[derive(Debug, Default)]
pub(super) struct Pairing {
    attempt: Option<Attempt>,
}

impl Pairing {
    /// Open a pairing through `relay` with a new `id` and a new `secret`;
    /// `mac` is the Mac's key. To start again, [`Self::stop`] the one before
    /// first, and do what that says before asking for the keys.
    pub(super) fn start(
        &mut self,
        id: AttemptId,
        secret: PairingSecret,
        mac: PublicKey,
        relay: RelayAddress,
        paired: &Paired,
        now: Timestamp,
    ) -> Result<(), NotStarted> {
        if let Some(open) = &self.attempt {
            return Err(NotStarted::Open(open.id));
        }
        paired.room(&relay)?;
        self.attempt = Some(Attempt {
            id,
            secret,
            mac,
            relay,
            good: Wait {
                from: now,
                most: GOOD_FOR,
            },
            stage: Stage::Waiting(None),
        });
        Ok(())
    }

    /// End the pairing `id` at once, for a new one. A phone that waits gets
    /// no answer: its door goes. When you end it yourself, that's
    /// [`Self::no`].
    pub(super) fn stop(&mut self, id: AttemptId) -> Result<Option<Over>, NotOpen> {
        let its = self.attempt.take_if(|attempt| attempt.id == id);
        Ok(match its.ok_or(NotOpen)?.stage {
            Stage::Waiting(_) | Stage::Asking { .. } => Some(Over::Ended),
            Stage::Answered { back, .. } => back.map(|(number, _)| Over::NotBack(number)),
        })
    }

    /// Whether all that's left of the pairing is its answer, on the way to
    /// the phone. To stop it now could lose that: let it arrive.
    pub(super) fn is_only_delivering(&self) -> bool {
        let stage = self.attempt.as_ref().map(|attempt| &attempt.stage);
        matches!(stage, Some(Stage::Answered { back: None, .. }))
    }

    /// The open pairing, if it's the one that was named.
    fn named(&self, id: AttemptId) -> Result<&Attempt, NotOpen> {
        let open = self.attempt.as_ref();
        open.filter(|attempt| attempt.id == id).ok_or(NotOpen)
    }

    /// The doors that are open now, for the relay: the paired phones' and,
    /// until its answer has arrived, the pairing's.
    pub(super) fn doors(&self, paired: &Paired) -> Vec<Id> {
        let phones = paired.phones().iter().map(|phone| phone.door);
        phones.chain(self.door()).collect()
    }

    fn door(&self) -> Option<Id> {
        let attempt = self.attempt.as_ref()?;
        let is_open = match &attempt.stage {
            Stage::Waiting(_) | Stage::Asking { .. } => true,
            Stage::Answered { delivering, .. } => delivering.is_some(),
        };
        is_open.then(|| attempt.secret.door())
    }

    /// When to [`Self::tick`] next.
    pub(super) fn until(&self) -> Option<Timestamp> {
        let attempt = self.attempt.as_ref()?;
        let waits = match &attempt.stage {
            Stage::Waiting(_) | Stage::Asking { .. } => [Some(attempt.good), None],
            Stage::Answered { delivering, back } => {
                [delivering.map(|(_, wait)| wait), back.map(|(_, wait)| wait)]
            }
        };
        waits.into_iter().flatten().map(Wait::until).min()
    }

    /// The phone that asks to be paired in the pairing `id`, for the screen
    /// it was started on. `None`: none does now.
    pub(super) fn asks(&self, id: AttemptId) -> Result<Option<&Asks>, NotOpen> {
        Ok(match &self.named(id)?.stage {
            Stage::Asking { asks, .. } => Some(asks),
            Stage::Waiting(_) | Stage::Answered { .. } => None,
        })
    }

    /// The relay says channel `ch` came in by `door`. `None`: answer it with
    /// `close` and make no `Channel`, as nobody is let in there now.
    pub(super) fn opened<'a>(
        &mut self,
        ch: u32,
        door: Id,
        paired: &'a Paired,
        now: Timestamp,
    ) -> Option<Who<'a>> {
        if let Some(phone) = paired.phones().iter().find(|phone| phone.door == door) {
            return Some(Who::Paired(phone));
        }
        let attempt = self.attempt.as_mut()?;
        if door != attempt.secret.door() || attempt.good.is_over(now) {
            return None;
        }
        match &mut attempt.stage {
            // One hello was read, whatever the answer to it will be.
            Stage::Asking { .. } | Stage::Answered { .. } => None,
            Stage::Waiting(by) => {
                *by = Some(In {
                    ch,
                    session: Session::new(Door::Pairing),
                });
                Some(Who::Pairing)
            }
        }
    }

    /// `line` came on the pairing's channel `ch`, whose handshake proved
    /// `key`. Anything but the right hello, and anything after it, ends the
    /// pairing.
    pub(super) fn line(&mut self, ch: u32, line: &str, key: PublicKey, now: Timestamp) -> Step {
        let Some(attempt) = &mut self.attempt else {
            return Step::default();
        };
        let req = decode(line).and_then(|incoming| match incoming {
            Incoming::Request(req) => Ok(req),
            Incoming::Notification(_) | Incoming::Response(_) => Err(RpcError::new(
                code::HELLO_REQUIRED,
                "say session.hello first",
            )),
        });
        let id = req.as_ref().ok().map(|req| req.id);
        let by = match &mut attempt.stage {
            Stage::Waiting(Some(by)) | Stage::Asking { by, .. } if by.ch == ch => by,
            Stage::Waiting(_) | Stage::Asking { .. } | Stage::Answered { .. } => {
                return Step::default();
            }
        };
        let hello = req.and_then(|req| hello(&mut by.session, &req));
        match hello.and_then(|(id, hello)| attempt.asks(id, hello.params(), key, now)) {
            Ok(asks) => {
                // The gate takes one hello, so nobody asks yet.
                if let Stage::Waiting(by) = &mut attempt.stage
                    && let Some(by) = by.take()
                {
                    attempt.stage = Stage::Asking { by, asks };
                }
                Step::default()
            }
            Err(error) => Step {
                answer: Some(attempt.answer(ch, id, Err(error), now)),
                over: Some(Over::TurnedAway),
            },
        }
    }

    /// You said yes to the phone that asks in the pairing `id`. `keep`
    /// writes it down with the relay its pairing started with and `door` as
    /// its own, and gives its number; it's called only while that phone
    /// still waits.
    pub(super) fn yes(
        &mut self,
        id: AttemptId,
        door: Id,
        now: Timestamp,
        keep: impl FnOnce(&RelayAddress, NewPhone) -> Result<u32, Refused>,
    ) -> Result<Step, NotOpen> {
        let its = self.attempt.as_mut().filter(|attempt| attempt.id == id);
        let attempt = its.ok_or(NotOpen)?;
        if attempt.good.is_over(now) {
            return Ok(self.tick(now));
        }
        let Stage::Asking { by, asks } = &attempt.stage else {
            return Ok(Step::default());
        };
        let (ch, hello) = (by.ch, Some(asks.id));
        let new = NewPhone {
            name: asks.name.clone(),
            key: asks.key,
            answer_key: asks.answer_key,
            door,
        };
        let kept = keep(&attempt.relay, new);
        let (said, over) = match kept {
            Ok(number) => {
                let door = door.to_string();
                (Ok(wire::Paired { number, door }), None)
            }
            Err(why) => {
                let said = "the Mac couldn't keep this phone and says why; start again";
                let said = RpcError::new(code::INTERNAL, said);
                (Err(said), Some(Over::NotKept(why)))
            }
        };
        Ok(Step {
            answer: Some(attempt.answer(ch, hello, said, now)),
            over,
        })
    }

    /// You said no in the pairing `id`, or ended it before a phone asked.
    /// One that's paired already stays: it's removed as any other is.
    pub(super) fn no(&mut self, id: AttemptId, now: Timestamp) -> Result<Step, NotOpen> {
        self.named(id)?;
        Ok(self.end(WhyNotPaired::Refused, Over::Ended, now))
    }

    /// The time is `now`: end what waited long enough.
    pub(super) fn tick(&mut self, now: Timestamp) -> Step {
        let Some(attempt) = &mut self.attempt else {
            return Step::default();
        };
        let is_over = |wait: &mut (u32, Wait)| wait.1.is_over(now);
        match &mut attempt.stage {
            Stage::Waiting(_) | Stage::Asking { .. } if attempt.good.is_over(now) => {
                self.end(WhyNotPaired::NotConfirmed, Over::TimeUp, now)
            }
            Stage::Waiting(_) | Stage::Asking { .. } => Step::default(),
            Stage::Answered { delivering, back } => {
                delivering.take_if(is_over);
                let late = back.take_if(is_over);
                self.settle();
                Step {
                    answer: None,
                    over: late.map(|(number, _)| Over::NotBack(number)),
                }
            }
        }
    }

    /// Channel `ch` is gone, as the relay or its TLS says.
    pub(super) fn closed(&mut self, ch: u32) -> Step {
        self.gone(|its| its == ch)
    }

    /// The connection to the relay is gone, and every channel with it. Only
    /// a pairing nobody spoke in yet has its door again on the next one.
    pub(super) fn cut(&mut self) -> Step {
        self.gone(|_| true)
    }

    /// Phone `number` came in by its own door and proved its key.
    pub(super) fn came_in(&mut self, number: u32, now: Timestamp) -> Step {
        let Some(back) = self.back() else {
            return Step::default();
        };
        if back.is_none_or(|(its, wait)| its != number || wait.is_over(now)) {
            return self.tick(now);
        }
        *back = None;
        self.settle();
        Step::over(Over::Paired(number))
    }

    /// Phone `number` was removed, connected or not, and `paired` are left.
    /// With the last one go the Mac's keys, which an open pairing's code and
    /// digits are made of.
    pub(super) fn removed(&mut self, number: u32, paired: &Paired, now: Timestamp) -> Step {
        if let Some(back) = self.back() {
            let was = back.take_if(|(its, _)| *its == number);
            self.settle();
            return was.map_or_else(Step::default, |_| Step::over(Over::Removed));
        }
        if paired.phones().is_empty() {
            return self.end(WhyNotPaired::Refused, Over::KeysGone, now);
        }
        Step::default()
    }

    /// The phone that has to come back, once the hello was answered.
    fn back(&mut self) -> Option<&mut Option<(u32, Wait)>> {
        match &mut self.attempt.as_mut()?.stage {
            Stage::Waiting(_) | Stage::Asking { .. } => None,
            Stage::Answered { back, .. } => Some(back),
        }
    }

    /// End a pairing that wasn't answered yet: the phone that asks is told
    /// `why`, and without one the door just closes.
    fn end(&mut self, why: WhyNotPaired, over: Over, now: Timestamp) -> Step {
        let Some(attempt) = &mut self.attempt else {
            return Step::default();
        };
        match &attempt.stage {
            Stage::Waiting(_) => {
                self.attempt = None;
                Step::over(over)
            }
            Stage::Asking { by, asks } => {
                let (ch, id) = (by.ch, Some(asks.id));
                Step {
                    answer: Some(attempt.answer(ch, id, Err(not_paired(why)), now)),
                    over: Some(over),
                }
            }
            Stage::Answered { .. } => Step::default(),
        }
    }

    fn gone(&mut self, is_gone: impl Fn(u32) -> bool) -> Step {
        let Some(attempt) = &mut self.attempt else {
            return Step::default();
        };
        match &mut attempt.stage {
            Stage::Waiting(by) => {
                by.take_if(|by| is_gone(by.ch));
            }
            Stage::Asking { by, .. } if is_gone(by.ch) => {
                self.attempt = None;
                return Step::over(Over::Left);
            }
            Stage::Asking { .. } => {}
            Stage::Answered { delivering, .. } => {
                delivering.take_if(|(ch, _)| is_gone(*ch));
                self.settle();
            }
        }
        Step::default()
    }

    /// Forget a pairing that waits for nothing more.
    fn settle(&mut self) {
        let is_done = |attempt: &mut Attempt| {
            matches!(
                attempt.stage,
                Stage::Answered {
                    delivering: None,
                    back: None
                }
            )
        };
        self.attempt.take_if(is_done);
    }
}

#[cfg(test)]
mod tests;
