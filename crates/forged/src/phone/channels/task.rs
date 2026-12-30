//! What serves one channel, from its handshake to its end.

use super::Out;
use crate::phone::serving::{Reads, Said, Served};
use crate::phone::state::Shared;
use forge_phone::Error;
use forge_phone::relay::FromMac;
use forge_proto::{Request, Response};
use std::convert::Infallible;
use std::future::pending;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until};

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
pub(super) struct Task {
    pub(super) ch: u32,
    pub(super) own: u32,
    pub(super) served: Served,
    pub(super) pieces: mpsc::Receiver<Vec<u8>>,
    /// How many waited there when its silence last began to count.
    pub(super) counted: usize,
    pub(super) answer: Option<oneshot::Receiver<Response>>,
    pub(super) to_relay: mpsc::Sender<Out>,
    pub(super) shared: Arc<Shared>,
    pub(super) reads: Arc<dyn Reads>,
}

/// Says in the log that a phone left, however its task ends.
struct Here(u32);

impl Drop for Here {
    fn drop(&mut self) {
        tracing::info!(number = self.0, "a phone left");
    }
}

impl Task {
    pub(super) async fn run(mut self) {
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
