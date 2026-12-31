//! What serves one channel, from its handshake to its end.
//!
//! It waits for everything at once: a call that's worked on, an answer
//! that's sent and an event that's to come hold up none of the others. What
//! the phone is owed and how much of it may wait is `owed`'s.

use super::{Fault, Out};
use crate::phone::follows::Follows;
use crate::phone::handlers::{Answer, Calls};
use crate::phone::here::Stay;
use crate::phone::owed::Owed;
use crate::phone::serving::{Said, Served};
use crate::phone::state::Shared;
use crate::phone::until;
use forge_phone::Error;
use forge_phone::relay::FromMac;
use forge_proto::{Response, RpcError};
use forge_store::StoreError;
use std::convert::Infallible;
use std::future::pending;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::sync::mpsc::error::SendError;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

/// Why a channel can't go on.
#[derive(Debug, thiserror::Error)]
enum Ended {
    #[error("it said nothing in time")]
    Late,
    #[error("it isn't let in, or not any more")]
    NotLetIn,
    #[error("the connection to the relay is gone")]
    NoRelay,
    #[error("forged is stopping")]
    Leaving,
    #[error("its events can't be read: {0}")]
    NoEvents(#[from] StoreError),
    #[error(transparent)]
    Channel(#[from] Error),
}

/// A piece on its way to the link. It's kept until it's there, as a new one
/// would have to wait for its turn again.
pub(super) type Sending = Pin<Box<dyn Future<Output = Result<(), SendError<Out>>> + Send>>;

impl From<SendError<Out>> for Ended {
    fn from(_: SendError<Out>) -> Self {
        Self::NoRelay
    }
}

/// What serves one channel.
pub(super) struct Task {
    pub(super) ch: u32,
    pub(super) own: u32,
    pub(super) served: Served,
    /// For who ends this before it's done.
    pub(super) is_proven: Arc<AtomicBool>,
    /// For them too: what the state is told of how it ended.
    pub(super) verdict: Arc<OnceLock<Option<Fault>>>,
    pub(super) pieces: mpsc::Receiver<Vec<u8>>,
    /// How many waited there when its silence last began to count.
    pub(super) counted: usize,
    pub(super) answer: Option<oneshot::Receiver<Response>>,
    pub(super) to_relay: mpsc::Sender<Out>,
    pub(super) shared: Arc<Shared>,
    pub(super) calls: Arc<dyn Calls>,
    pub(super) owed: Owed,
    pub(super) follows: Follows,
    pub(super) sending: Option<Sending>,
}

impl Task {
    /// Serve it until it's over, and leave word of how it ended.
    pub(super) async fn run(mut self) {
        let mut here = None;
        let Err(why) = self.go_on(&mut here).await;
        let number = self.served.number();
        let fault = self.fault(&why);
        if fault.is_none() && !matches!(why, Ended::Channel(Error::Closed)) {
            let is_in = self.served.proven().is_some();
            tracing::info!(number, is_in, "a phone's channel was closed: {why}");
        }
        // Before anything is waited for, as the link may end this meanwhile.
        // Nobody else sets it.
        let _ = self.verdict.set(fault);
        // Nothing more is made for it, and what waits isn't said.
        self.owed = Owed::default();
        self.follows = Follows::none();
        if matches!(why, Ended::Leaving) {
            // The phone can tell it from a connection that was cut.
            self.served.close();
        }
        if matches!(why, Ended::NotLetIn) {
            // Not even the rest of what was going out. Its place in the
            // queue goes too, or it would be kept before the end's.
            self.sending = None;
        } else if self.last_words().await.is_err() {
            // The link is gone, and needs no telling.
            return;
        }
        let close = Out::Say(FromMac::Close { ch: self.ch });
        let _ = self.to_relay.send(close).await;
    }

    /// What the state is told if this ends by the other end's doing.
    fn fault(&self, why: &Ended) -> Option<Fault> {
        let is_proven = self.served.proven().is_some();
        let is_its_doing = match why {
            // How any channel ends that has come so far.
            Ended::Channel(Error::Closed) => !is_proven,
            Ended::Late | Ended::Channel(_) => true,
            Ended::NotLetIn | Ended::NoRelay | Ended::Leaving | Ended::NoEvents(_) => false,
        };
        if !is_its_doing {
            return None;
        }
        Fault::of(self.served.number(), is_proven, why.to_string())
    }

    async fn go_on(&mut self, here: &mut Option<Stay>) -> Result<Infallible, Ended> {
        loop {
            // An answer that's gone makes room for a line, and a line makes
            // answers.
            self.send_next().await?;
            self.lines().await?;
            self.send_next().await?;
            tokio::select! {
                biased;
                () = until(self.served.until()) => self.time_is_up()?,
                answer = last(&mut self.answer) => self.served.last_answer(&answer)?,
                () = self.shared.leaving.cancelled() => {
                    // Nobody else ends a removed phone's channel now.
                    may_go_on(&self.shared, self.served.number()).await?;
                    return Err(Ended::Leaving);
                }
                sent = sent(&mut self.sending) => sent?,
                (id, answer) = self.owed.done() => self.answered(id, answer)?,
                piece = self.pieces.recv(), if self.has_room() => {
                    let piece = piece.ok_or(Ended::NoRelay)?;
                    self.piece(&piece, here).await?;
                }
                // One at a time: those after it wait in the log.
                event = self.follows.next(), if self.owed.is_sent() => {
                    self.owed.event(event?)?;
                }
            }
        }
    }

    /// The phone's silence counts from now on.
    fn counts_silence(&mut self) {
        self.counted = self.pieces.len();
    }

    /// Its time is up. A phone whose hello was answered isn't silent if
    /// something came since that counts, though its open requests kept it
    /// from being read.
    fn time_is_up(&mut self) -> Result<(), Ended> {
        let has_come = self.pieces.len() > self.counted;
        if has_come && self.served.gives_more_time(Instant::now()) {
            self.counts_silence();
            return Ok(());
        }
        Err(Ended::Late)
    }

    /// Whether another line may be read. Before its hello was answered, only
    /// once all it was told is gone.
    fn has_room(&self) -> bool {
        if self.served.number().is_none() {
            // A pairing's rules end it with its second line.
            return true;
        }
        if self.served.is_in() {
            return self.owed.has_room();
        }
        self.owed.is_sent() && self.sending.is_none()
    }

    /// Have the link take the next piece, if there's one: with each, the
    /// other channels have their turn. A line goes into the channel once the
    /// one before is gone, and only if the phone may still have it.
    async fn send_next(&mut self) -> Result<(), Ended> {
        while self.sending.is_none() {
            if let Some(piece) = self.served.next_piece() {
                self.sending = Some(self.on_its_way(piece));
            } else if let Some(line) = self.owed.next() {
                may_go_on(&self.shared, self.served.number()).await?;
                self.served.say(&line)?;
            } else {
                break;
            }
        }
        Ok(())
    }

    fn on_its_way(&self, piece: Vec<u8>) -> Sending {
        let (to, piece) = (self.to_relay.clone(), Out::Piece(self.ch, piece));
        Box::pin(async move { to.send(piece).await })
    }

    /// Send the rest of what's in the channel.
    async fn last_words(&mut self) -> Result<(), Ended> {
        if let Some(sending) = self.sending.take() {
            sending.await?;
        }
        while let Some(piece) = self.served.next_piece() {
            self.on_its_way(piece).await?;
        }
        Ok(())
    }

    async fn piece(&mut self, bytes: &[u8], here: &mut Option<Stay>) -> Result<(), Ended> {
        let is_new = self.served.received(bytes, Instant::now());
        if is_new {
            self.is_proven.store(true, Ordering::Relaxed);
        }
        if is_new && let Some(number) = self.served.number() {
            let came_in = self
                .shared
                .with(move |state, now| state.came_in(number, now));
            if !came_in.await {
                return Err(Ended::NotLetIn);
            }
            *here = Some(self.shared.here.comes(number));
        }
        Ok(())
    }

    /// Read the lines that came, as long as there's room.
    async fn lines(&mut self) -> Result<(), Ended> {
        while self.has_room() {
            let Some(line) = self.served.next_line()? else {
                break;
            };
            // What the line before was told may have taken long to send.
            if self.served.is_late_to_begin(Instant::now()) {
                return Err(Ended::Late);
            }
            match self.served.number() {
                Some(number) => self.line(number, &line).await?,
                None => self.pairing_line(line).await,
            }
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
        may_go_on(&self.shared, Some(number)).await?;
        match self.served.line(line, Instant::now()) {
            Said::Hello(id, hello) => {
                let answer = self.shared.with(move |state, _| state.hello(number));
                self.owed.answer(&Response::ok(id, answer.await))?;
                self.served.hello_answered(&hello, Instant::now());
            }
            Said::Read(req) => {
                let id = req.id;
                self.owed.call(id, self.calls.read(number, req));
            }
            Said::Write(write) => {
                let id = write.req.id;
                self.owed.call(id, self.calls.write(number, write));
            }
            Said::Refused(why) => self.owed.answer(&why)?,
        }
        self.counts_silence();
        Ok(())
    }

    /// The call `id` is done.
    fn answered(&mut self, id: u64, answer: Result<Answer, RpcError>) -> Result<(), Ended> {
        match answer {
            Ok(Answer { result, events }) => {
                self.owed.answer(&Response::ok(id, result))?;
                // The first event comes after that answer.
                if let Some(events) = events {
                    self.follows.begin(events);
                }
            }
            Err(why) => self.owed.answer(&Response::err(Some(id), why))?,
        }
        Ok(())
    }
}

/// Whether phone `number` may still be read and answered. It's asked for
/// each line, as the link may not have heard yet that it was removed.
async fn may_go_on(shared: &Arc<Shared>, number: Option<u32>) -> Result<(), Ended> {
    let Some(number) = number else {
        return Ok(());
    };
    let is_paired = shared.with(move |state, _| state.is_paired(number));
    is_paired.await.then_some(()).ok_or(Ended::NotLetIn)
}

/// Wait until the piece that's on its way is there.
async fn sent(sending: &mut Option<Sending>) -> Result<(), Ended> {
    let sent = match sending {
        Some(sending) => sending.await,
        None => pending().await,
    };
    *sending = None;
    Ok(sent?)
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
