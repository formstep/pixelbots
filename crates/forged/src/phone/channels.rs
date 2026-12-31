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
use std::collections::BTreeMap;
use std::future::poll_fn;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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
    task: AbortOnDropHandle<Option<String>>,
}

impl Open {
    /// Why its handshake failed, if it's ended now for `why`. That its door
    /// was closed is the Mac's doing: the pairing is over, or the phone was
    /// removed.
    fn failed(&self, why: End) -> Option<String> {
        let is_its_doing = !matches!(why, End::Shut);
        let has_failed = is_its_doing && !self.is_proven.load(Ordering::Relaxed);
        has_failed.then(|| why.to_string())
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
        let task = Task {
            ch,
            own,
            served,
            is_proven: Arc::clone(&is_proven),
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
            // If it was done just before, it knows better.
            let done = (&mut open.task).await;
            let failed = done.unwrap_or_else(|_ended| open.failed(why));
            // Before its key is proven it's a failed handshake, and logged as
            // one: anybody with the door can bring about as many as they like.
            if failed.is_none() && matches!(why, End::TooMuch) {
                tracing::warn!(number = open.number, "a phone's channel was closed: {why}");
            }
            self.left(&open, failed.as_deref()).await;
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// End them all: the connection is gone or forged stops, so no handshake
    /// failed by that.
    pub(super) async fn end_all(&mut self) {
        let open = std::mem::take(&mut self.open);
        for open in open.values() {
            open.task.abort();
        }
        for open in open.into_values() {
            let _ = open.task.await;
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
            let failed = done.unwrap_or_else(|why| {
                tracing::error!("a phone's channel broke off: {why}");
                None
            });
            Poll::Ready(Over {
                ch,
                is_told,
                failed,
                open,
            })
        })
        .await
    }

    /// Tell the state that `over` is.
    pub(super) async fn forget(&self, over: &Over) {
        self.left(&over.open, over.failed.as_deref()).await;
    }

    async fn left(&self, open: &Open, failed: Option<&str>) {
        let own = open.own;
        match (open.number, failed.map(str::to_string)) {
            (None, failed) => {
                let left = move |state: &mut State, now| {
                    if let Some(why) = failed {
                        state.pairing_handshake_failed(&why, now);
                    }
                    state.closed(own);
                };
                self.shared.with(left).await;
            }
            (Some(number), Some(why)) => {
                let failed =
                    move |state: &mut State, now| state.handshake_failed(number, &why, now);
                self.shared.with(failed).await;
            }
            (Some(_), None) => {}
        }
    }

    /// Whether channel `ch` has proved its key.
    #[cfg(test)]
    pub(super) fn is_proven(&self, ch: u32) -> bool {
        self.open[&ch].is_proven.load(Ordering::Relaxed)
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
    /// Why its handshake failed, if it did.
    failed: Option<String>,
    open: Open,
}

#[cfg(test)]
mod tests;
