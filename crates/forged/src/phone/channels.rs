//! The channels that are open on one connection to the relay, each served by
//! a task of its own (docs/spec-relay.md §5.2), so that a call or a phone
//! that's slow holds up its own channel and no other.
//!
//! [`Channels`] owns the tasks: it ends one when the link says so, and all
//! of them when it's dropped. What a task does is in [`task`], what a line
//! comes to is `serving`'s, who may come in is `state`'s, and the socket is
//! `link`'s.

mod task;

use super::follows::Follows;
use super::handlers::Calls;
use super::owed::Owed;
use super::serving::Served;
use super::state::{Shared, State};
use forge_phone::relay::{FromMac, Id};
use forge_proto::Response;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::future::poll_fn;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::task::Poll;
use task::Task;
use tokio::sync::{mpsc, oneshot};
use tokio_util::task::AbortOnDropHandle;

/// Messages of a phone that wait for its task: with the longest ones, 16
/// MiB. Whoever sends more meanwhile is closed.
const WAITING: usize = 256;
/// What waits for the link, from all channels together. Who has more to send
/// goes to the back of the queue with each piece, so nobody's long answer
/// holds up another's short one.
const QUEUE: usize = 1;

/// What goes to the relay.
#[derive(Debug, PartialEq)]
pub(super) enum Out {
    Say(FromMac),
    Piece(u32, Vec<u8>),
}

/// The channels, by the relay's numbers.
pub(super) struct Channels {
    open: BTreeMap<u32, Open>,
    to_relay: mpsc::Sender<Out>,
    shared: Arc<Shared>,
    calls: Arc<dyn Calls>,
}

/// One of them, as the link has it.
struct Open {
    door: Id,
    /// Its number for the state, which no other channel ever has.
    own: u32,
    pieces: mpsc::Sender<Vec<u8>>,
    /// Takes the one answer a pairing's channel gets. `None`: it's a paired
    /// phone's, or was answered.
    answer: Option<oneshot::Sender<Response>>,
    /// The paired phone's number. `None`: it's a pairing's.
    number: Option<u32>,
    /// Whether it has proved its key. Its task says so, and may be ended
    /// before it's done.
    is_proven: Arc<AtomicBool>,
    /// What the state is told of how it ended, once its task knows: that may
    /// be nothing. The task still has its last words to say then, and may be
    /// ended before they're gone.
    verdict: Arc<OnceLock<Option<Fault>>>,
    task: AbortOnDropHandle<()>,
}

impl Open {
    /// What the state is told of how its task ended by itself, if it did.
    fn found(&self) -> Option<Fault> {
        self.verdict.get().cloned().flatten()
    }

    /// What the state is told now that the link ended it for `why`. If its
    /// task had ended by itself before, that knows better.
    fn fault(&self, why: End) -> Option<Fault> {
        if let Some(found) = self.verdict.get() {
            return found.clone();
        }
        let is_proven = self.is_proven.load(Ordering::Relaxed);
        let is_its_doing = match why {
            // How any channel ends that has come so far.
            End::Left | End::Replaced => !is_proven,
            End::TooMuch => true,
            // The Mac's doing: the pairing is over, or the phone was removed.
            End::Shut => false,
        };
        if !is_its_doing {
            return None;
        }
        Fault::of(self.number, is_proven, why.to_string())
    }
}

/// How the other end broke a channel, where somebody who isn't let in may do
/// so as often as they like. The state counts these and logs only some.
#[derive(Debug, Clone)]
enum Fault {
    /// By this phone's door, before its key was proven.
    Phone(u32, String),
    /// By the pairing door, before any key was.
    Pairing(String),
    /// By the pairing door once one was: any will do there.
    PairingProven(String),
}

impl Fault {
    /// Of a channel that broke for `why`, by phone `number`'s door or the
    /// pairing's. `None`: it's a phone that proved its key, which has a line
    /// in the log each time.
    fn of(number: Option<u32>, is_proven: bool, why: String) -> Option<Self> {
        match (number, is_proven) {
            (Some(number), false) => Some(Self::Phone(number, why)),
            (Some(_), true) => None,
            (None, false) => Some(Self::Pairing(why)),
            (None, true) => Some(Self::PairingProven(why)),
        }
    }

    fn tell(&self, state: &mut State, now: Timestamp) {
        match self {
            Self::Phone(number, why) => state.handshake_failed(*number, why, now),
            Self::Pairing(why) => state.pairing_handshake_failed(why, now),
            Self::PairingProven(why) => state.pairing_broke(why, now),
        }
    }
}

/// Why the link ends a channel.
#[derive(Debug, Clone, Copy, thiserror::Error)]
pub(super) enum End {
    #[error("the other end left")]
    Left,
    #[error("a newer connection took its place")]
    Replaced,
    #[error("it sent too much at once")]
    TooMuch,
    #[error("its door was closed")]
    Shut,
}

/// More came by a channel than may wait there.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct TooMuch;

impl Channels {
    /// None yet; and what they'll have for the relay.
    pub(super) fn new(shared: Arc<Shared>, calls: Arc<dyn Calls>) -> (Self, mpsc::Receiver<Out>) {
        let (to_relay, queue) = mpsc::channel(QUEUE);
        let channels = Self {
            open: BTreeMap::new(),
            to_relay,
            shared,
            calls,
        };
        (channels, queue)
    }

    /// Serve channel `ch`, which is `own` for the state.
    pub(super) fn serve(&mut self, ch: u32, own: u32, served: Served) {
        let (pieces, come) = mpsc::channel(WAITING);
        let (answer, said) = oneshot::channel();
        let (door, number) = (served.door, served.number());
        let is_pairing = number.is_none();
        let is_proven = Arc::new(AtomicBool::new(false));
        let verdict = Arc::new(OnceLock::new());
        let task = Task {
            ch,
            own,
            served,
            is_proven: Arc::clone(&is_proven),
            verdict: Arc::clone(&verdict),
            pieces: come,
            counted: 0,
            answer: is_pairing.then_some(said),
            to_relay: self.to_relay.clone(),
            shared: Arc::clone(&self.shared),
            calls: Arc::clone(&self.calls),
            owed: Owed::default(),
            follows: Follows::none(),
            sending: None,
        };
        let open = Open {
            door,
            own,
            pieces,
            answer: is_pairing.then_some(answer),
            number,
            is_proven,
            verdict,
            task: AbortOnDropHandle::new(tokio::spawn(task.run())),
        };
        self.open.insert(ch, open);
    }

    /// Those that a new channel `ch` by `door` takes the place of.
    pub(super) fn before(&self, ch: u32, door: Id) -> Vec<u32> {
        self.which(|its, open| its == ch || open.door == door)
    }

    /// Those that came in by none of these doors.
    pub(super) fn not_by(&self, doors: &[Id]) -> Vec<u32> {
        self.which(|_, open| !doors.contains(&open.door))
    }

    fn which(&self, is_meant: impl Fn(u32, &Open) -> bool) -> Vec<u32> {
        let open = self.open.iter().filter(|(ch, open)| is_meant(**ch, open));
        open.map(|(ch, _)| *ch).collect()
    }

    /// Bytes of the phone on channel `ch`, for its task. None is ever left
    /// out: a channel that has too much is to be ended.
    pub(super) fn piece(&self, ch: u32, bytes: Vec<u8>) -> Result<(), TooMuch> {
        let Some(open) = self.open.get(&ch) else {
            return Ok(());
        };
        match open.pieces.try_send(bytes) {
            Err(mpsc::error::TrySendError::Full(_)) => Err(TooMuch),
            // Closed: its task is done, and says so.
            Ok(()) | Err(mpsc::error::TrySendError::Closed(_)) => Ok(()),
        }
    }

    /// The answer for the pairing's channel that's `own` for the state.
    pub(super) fn answer(&mut self, own: u32, answer: Response) {
        let mut open = self.open.values_mut();
        let its = open.find(|open| open.own == own);
        if let Some(to) = its.and_then(|open| open.answer.take()) {
            // Its task may just be done: then the phone left.
            let _ = to.send(answer);
        }
    }

    /// End channel `ch`. Its task has stopped once this is done. One piece of
    /// it may still be in the queue: the relay has no use for it any more.
    pub(super) async fn end(&mut self, ch: u32, why: End) {
        if let Some(mut open) = self.open.remove(&ch) {
            open.task.abort();
            // Cut off or done just before: its verdict says which.
            let _ = (&mut open.task).await;
            let fault = open.fault(why);
            // Only a paired phone's: at the pairing door, one that closed its
            // channel and then sent too much would have a line each time.
            if let Some(number) = open.number
                && fault.is_none()
                && matches!(why, End::TooMuch)
            {
                tracing::warn!(number, "a phone's channel was closed: {why}");
            }
            self.left(open, fault).await;
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// End them all: the connection is gone or forged stops, so no handshake
    /// failed by that. What broke before still counts.
    pub(super) async fn end_all(&mut self) {
        let open = std::mem::take(&mut self.open);
        for open in open.values() {
            open.task.abort();
        }
        for mut open in open.into_values() {
            let _ = (&mut open.task).await;
            if let Some(fault) = open.found() {
                let tell = move |state: &mut State, now| fault.tell(state, now);
                self.shared.with(tell).await;
            }
        }
    }

    /// Wait until a channel's task ends by itself: its number, and whether
    /// the relay still has to be told. Dropped before, it loses nothing.
    pub(super) async fn ended(&mut self) -> Over {
        poll_fn(|cx| {
            let mut open = self.open.iter_mut();
            let done = open.find_map(|(ch, open)| match Pin::new(&mut open.task).poll(cx) {
                Poll::Ready(done) => Some((*ch, done)),
                Poll::Pending => None,
            });
            let Some((ch, done)) = done else {
                return Poll::Pending;
            };
            let open = self.open.remove(&ch).expect("it was found there");
            let is_told = done.is_ok();
            if let Err(why) = done {
                tracing::error!("a phone's channel broke off: {why}");
            }
            Poll::Ready(Over { ch, is_told, open })
        })
        .await
    }

    /// Tell the state that `over` is.
    pub(super) async fn forget(&self, over: Over) {
        let fault = over.open.found();
        self.left(over.open, fault).await;
    }

    async fn left(&self, open: Open, fault: Option<Fault>) {
        let (own, is_pairing) = (open.own, open.number.is_none());
        let left = move |state: &mut State, now| {
            if let Some(fault) = fault {
                fault.tell(state, now);
            }
            if is_pairing {
                state.closed(own);
            }
        };
        self.shared.with(left).await;
    }

    /// Whether channel `ch` has proved its key.
    #[cfg(test)]
    pub(super) fn is_proven(&self, ch: u32) -> bool {
        self.open[&ch].is_proven.load(Ordering::Relaxed)
    }

    /// Whether channel `ch` has ended, and its task still waits to say so.
    #[cfg(test)]
    pub(super) fn is_ending(&self, ch: u32) -> bool {
        let open = &self.open[&ch];
        open.verdict.get().is_some() && !open.task.is_finished()
    }

    /// Have every task wait that has something for the relay, until the
    /// queue is read.
    #[cfg(test)]
    pub(super) fn fill_queue(&self) {
        // Full already: that's as good.
        let _ = self.to_relay.try_send(Out::Piece(0, Vec::new()));
    }

    #[cfg(test)]
    pub(super) fn numbers(&self) -> Vec<u32> {
        self.which(|_, _| true)
    }

    /// What channel `ch` is for the state.
    #[cfg(test)]
    pub(super) fn own(&self, ch: u32) -> u32 {
        self.open[&ch].own
    }
}

/// A channel whose task ended by itself.
pub(super) struct Over {
    pub(super) ch: u32,
    /// The task told the relay, after its last words.
    pub(super) is_told: bool,
    open: Open,
}

#[cfg(test)]
mod tests;
