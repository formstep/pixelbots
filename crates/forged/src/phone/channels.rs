//! The channels that are open on one connection to the relay, each served by
//! a task of its own (docs/spec-relay.md §5.2), so that a call or a phone
//! that's slow holds up its own channel and no other.
//!
//! [`Channels`] owns the tasks: it ends one when the link says so, and all
//! of them when it's dropped. What a line comes to is `serving`'s, who may
//! come in is `state`'s, and the socket is `link`'s.

use super::serving::{Reads, Said, Served};
use super::state::Shared;
use forge_phone::Error;
use forge_phone::relay::{FromMac, Id};
use forge_proto::{Request, Response};
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::future::{pending, poll_fn};
use std::pin::Pin;
use std::sync::Arc;
use std::task::Poll;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until};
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
    reads: Arc<dyn Reads>,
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
    is_pairing: bool,
    task: AbortOnDropHandle<()>,
}

/// More came by a channel than may wait there.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct TooMuch;

impl Channels {
    /// None yet; and what they'll have for the relay.
    pub(super) fn new(shared: Arc<Shared>, reads: Arc<dyn Reads>) -> (Self, mpsc::Receiver<Out>) {
        let (to_relay, queue) = mpsc::channel(QUEUE);
        let channels = Self {
            open: BTreeMap::new(),
            to_relay,
            shared,
            reads,
        };
        (channels, queue)
    }

    /// Serve channel `ch`, which is `own` for the state.
    pub(super) fn serve(&mut self, ch: u32, own: u32, served: Served) {
        let (pieces, come) = mpsc::channel(WAITING);
        let (answer, said) = oneshot::channel();
        let (door, is_pairing) = (served.door, served.number().is_none());
        let task = Task {
            ch,
            own,
            served,
            pieces: come,
            counted: 0,
            answer: is_pairing.then_some(said),
            to_relay: self.to_relay.clone(),
            shared: Arc::clone(&self.shared),
            reads: Arc::clone(&self.reads),
        };
        let open = Open {
            door,
            own,
            pieces,
            answer: is_pairing.then_some(answer),
            is_pairing,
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
    pub(super) async fn end(&mut self, ch: u32) {
        if let Some(mut open) = self.open.remove(&ch) {
            open.task.abort();
            let _ = (&mut open.task).await;
            self.left(&open).await;
        }
    }

    /// End them all.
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
            if let Err(why) = done {
                tracing::error!("a phone's channel broke off: {why}");
            }
            Poll::Ready(Over { ch, is_told, open })
        })
        .await
    }

    /// Tell the state that `over` is.
    pub(super) async fn forget(&self, over: &Over) {
        self.left(&over.open).await;
    }

    async fn left(&self, open: &Open) {
        if open.is_pairing {
            let own = open.own;
            self.shared.with(move |state, _| state.closed(own)).await;
        }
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

/// Why a channel can't go on.
#[derive(Debug, thiserror::Error)]
enum Ended {
    #[error("it said nothing in time")]
    Late,
    #[error("it isn't let in, or not any more")]
    NotLetIn,
    #[error("the connection to the relay is gone")]
    NoRelay,
    #[error(transparent)]
    Channel(#[from] Error),
}

/// What serves one channel.
struct Task {
    ch: u32,
    own: u32,
    served: Served,
    pieces: mpsc::Receiver<Vec<u8>>,
    /// How many waited there when its silence last began to count.
    counted: usize,
    answer: Option<oneshot::Receiver<Response>>,
    to_relay: mpsc::Sender<Out>,
    shared: Arc<Shared>,
    reads: Arc<dyn Reads>,
}

/// Says in the log that a phone left, however its task ends.
struct Here(u32);

impl Drop for Here {
    fn drop(&mut self) {
        tracing::info!(number = self.0, "a phone left");
    }
}

impl Task {
    async fn run(mut self) {
        let mut here = None;
        let Err(why) = self.go_on(&mut here).await;
        let number = self.served.number();
        if !matches!(why, Ended::Channel(Error::Closed)) {
            let is_in = self.served.proven().is_some();
            tracing::info!(number, is_in, "a phone's channel was closed: {why}");
        }
        // Its last words, and then the relay ends it.
        if self.send().await.is_ok() {
            let close = Out::Say(FromMac::Close { ch: self.ch });
            // A link that's gone needs no telling.
            let _ = self.to_relay.send(close).await;
        }
    }

    async fn go_on(&mut self, here: &mut Option<Here>) -> Result<Infallible, Ended> {
        loop {
            self.send().await?;
            tokio::select! {
                biased;
                () = until(self.served.until()) => self.time_is_up()?,
                answer = last(&mut self.answer) => self.served.last_answer(&answer)?,
                piece = self.pieces.recv() => {
                    let piece = piece.ok_or(Ended::NoRelay)?;
                    self.piece(&piece, here).await?;
                }
            }
        }
    }

    /// The phone's silence counts from now on.
    fn counts_silence(&mut self) {
        self.counted = self.pieces.len();
    }

    /// Its time is up. A phone whose hello was answered isn't silent if
    /// something came since that counts, though a call or an answer that's
    /// slow kept it from being read.
    fn time_is_up(&mut self) -> Result<(), Ended> {
        let has_come = self.pieces.len() > self.counted;
        if has_come && self.served.gives_more_time(Instant::now()) {
            self.counts_silence();
            return Ok(());
        }
        Err(Ended::Late)
    }

    /// Hand what the channel has for the phone to the link, a piece at a
    /// time: with each, the others have their turn.
    async fn send(&mut self) -> Result<(), Ended> {
        while let Some(piece) = self.served.next_piece() {
            let sent = self.to_relay.send(Out::Piece(self.ch, piece)).await;
            sent.map_err(|_gone| Ended::NoRelay)?;
        }
        Ok(())
    }

    async fn piece(&mut self, bytes: &[u8], here: &mut Option<Here>) -> Result<(), Ended> {
        let is_new = self.served.received(bytes, Instant::now());
        if is_new && let Some(number) = self.served.number() {
            let came_in = self
                .shared
                .with(move |state, now| state.came_in(number, now));
            if !came_in.await {
                return Err(Ended::NotLetIn);
            }
            tracing::info!(number, "a phone connected");
            *here = Some(Here(number));
        }
        while let Some(line) = self.served.next_line()? {
            // The answer to the line before may have taken long to send.
            if self.served.is_late_to_begin(Instant::now()) {
                return Err(Ended::Late);
            }
            match self.served.number() {
                Some(number) => self.line(number, &line).await?,
                None => self.pairing_line(line).await,
            }
            // All of it, before the next line: no more than one answer waits.
            self.send().await?;
        }
        Ok(())
    }

    async fn pairing_line(&mut self, line: String) {
        if let Some(key) = self.served.proven() {
            self.served.has_asked();
            let own = self.own;
            let said = self
                .shared
                .with(move |state, now| state.line(own, &line, key, now));
            said.await;
        }
    }

    async fn line(&mut self, number: u32, line: &str) -> Result<(), Ended> {
        self.may_go_on(number).await?;
        let said = self.served.line(line, Instant::now())?;
        self.counts_silence();
        match said {
            Said::Hello(id, hello) => {
                let answer = self.shared.with(move |state, _| state.hello(number));
                let answer = answer.await;
                self.served.welcome(id, &hello, &answer, Instant::now())?;
            }
            Said::Read(req) => self.read(number, req).await?,
            Said::Answered => {}
        }
        self.counts_silence();
        Ok(())
    }

    /// Answer a read, however long it takes. A phone that's removed
    /// meanwhile gets no answer, also if the link hasn't heard of it yet.
    async fn read(&mut self, number: u32, req: Request) -> Result<(), Ended> {
        let id = req.id;
        let mut answer = self.reads.answer(number, req);
        let answer = loop {
            tokio::select! {
                biased;
                answer = &mut answer => break answer,
                () = until(self.served.until()) => self.time_is_up()?,
            }
        };
        self.may_go_on(number).await?;
        self.served.answer(id, answer, Instant::now())?;
        Ok(())
    }

    async fn may_go_on(&self, number: u32) -> Result<(), Ended> {
        let is_paired = self.shared.with(move |state, _| state.is_paired(number));
        is_paired.await.then_some(()).ok_or(Ended::NotLetIn)
    }
}

async fn until(at: Option<Instant>) {
    match at {
        Some(at) => sleep_until(at).await,
        None => pending().await,
    }
}

/// The answer a pairing's channel gets, once.
async fn last(answer: &mut Option<oneshot::Receiver<Response>>) -> Response {
    let said = match answer {
        Some(answer) => answer.await,
        None => pending().await,
    };
    *answer = None;
    match said {
        Ok(said) => said,
        // The link let go of the channel, and ends this.
        Err(_) => pending().await,
    }
}

#[cfg(test)]
mod tests;
