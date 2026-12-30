//! The WebSocket from an end to a relay, with tokio (docs/spec-relay.md
//! §3.3, §3.4): forged's, and a phone's without an iPhone.
//!
//! It connects, sends and takes messages, pings, and says how a connection
//! ended. When to connect again is the caller's.

mod socket;

use crate::keys::{KeyHash, PublicKey, Signs};
use crate::relay::{
    CHANNEL, DOOR_HEADER, FromMac, HANDSHAKE_WITHIN, Id, MAC_PATH, PHONE_PATH, PIECE, PLACE_HEADER,
    PLACE_KEY_HEADER, Pass, PlaceKey, Refusal, RelayAddress, ToMac, Why, channel_of, with_channel,
};
use crate::{Channel, Error};
use socket::Socket;
use std::sync::Arc;
use std::task::Poll;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

/// Messages that wait to be sent on a Mac's socket. Whoever sends one more
/// waits too. What's in here can't be taken back from a phone that's removed,
/// and more of them make a long answer no faster.
const QUEUE: usize = 1;

/// Why there's no connection to a relay, or no longer one.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    /// No connection, or no safe one.
    #[error("can't reach the relay: {0}")]
    Unreachable(String),
    #[error("the relay refused the connection: {}", refusal_said(*.0))]
    Refused(Refusal),
    #[error("no relay answers at this address: HTTP {0}")]
    NoRelay(u16),
    /// The relay closed it and says why.
    #[error("the relay closed the connection: {}", close_said(*.0))]
    Closed(Why),
    /// It ended without a reason of the relay's.
    #[error("the connection to the relay was lost")]
    Lost,
    #[error("the relay answered no ping")]
    Silent,
    #[error("the relay sent what no relay sends")]
    Nonsense,
    #[error("the Mac didn't answer")]
    NoHandshake,
    /// What the TLS inside says; [`Error::Closed`] is its clean end.
    #[error(transparent)]
    Channel(#[from] Error),
}

/// For a person. What only a bug brings about keeps the relay's word.
fn refusal_said(why: Refusal) -> &'static str {
    match why {
        Refusal::Pass => "it doesn't take this Mac's pass",
        Refusal::SlowDown => "too many requests from this address",
        Refusal::BadRequest | Refusal::NotFound | Refusal::Upgrade | Refusal::Relay => {
            why.answer().1
        }
    }
}

/// The same for a close.
fn close_said(why: Why) -> &'static str {
    match why {
        Why::Replaced => "a newer one took its place",
        Why::TooMany => "too many messages in a minute",
        Why::Relay
        | Why::BadFrame
        | Why::Door
        | Why::NoMac
        | Why::Closed
        | Why::Again
        | Why::TooLarge => why.close().1,
    }
}

/// What a Mac hears from its relay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromRelay {
    Control(ToMac),
    /// Bytes of the phone on that channel.
    Piece(u32, Vec<u8>),
    /// A ping got its pong, so the first that many control messages of this
    /// connection reached the relay's end of the socket. That one was taken
    /// by [`Outbox::say`] doesn't mean so. Nor does this mean that the relay
    /// did what they say: Cloudflare answers pings by itself.
    Heard(u64),
}

/// A Mac's connection to its relay, with its phones in it.
#[derive(Debug)]
pub struct MacLink {
    socket: Socket,
    queue: mpsc::Receiver<Message>,
}

/// Sends on a [`MacLink`], from any task. What's in it goes out while the
/// link is asked for what comes next. It has room for one message, so who
/// sends two before asking waits for ever.
#[derive(Debug, Clone)]
pub struct Outbox(mpsc::Sender<Message>);

impl MacLink {
    /// Open the place of `key`. `end` is what this end calls itself, such as
    /// `forged/0.1.0`.
    pub async fn connect(
        relay: &RelayAddress,
        end: &str,
        pass: &Pass,
        key: &PlaceKey,
    ) -> Result<(Self, Outbox), LinkError> {
        let headers = [
            ("Authorization", format!("Bearer {}", pass.0)),
            (PLACE_KEY_HEADER, key.0.to_string()),
        ];
        let socket = Socket::connect(relay, MAC_PATH, end, &headers, CHANNEL + PIECE).await?;
        let (sender, queue) = mpsc::channel(QUEUE);
        Ok((Self { socket, queue }, Outbox(sender)))
    }

    /// What comes next. Dropped before it's ready, it loses nothing.
    pub async fn next(&mut self) -> Result<FromRelay, LinkError> {
        let Self { socket, queue } = self;
        let got = socket.next(|cx| match queue.poll_recv(cx) {
            Poll::Ready(message) => message,
            Poll::Pending => None,
        });
        let heard = match got.await? {
            Message::Text(text) => ToMac::parse(&text).map(FromRelay::Control),
            Message::Binary(frame) => {
                channel_of(&frame).map(|(ch, piece)| FromRelay::Piece(ch, piece.to_vec()))
            }
            Message::Pong(_) => Some(FromRelay::Heard(socket.heard())),
            _ => None,
        };
        heard.ok_or(LinkError::Nonsense)
    }

    /// Send what's in the outbox, and close the socket.
    pub async fn close(mut self) {
        self.queue.close();
        self.socket.leave(|| self.queue.try_recv().ok()).await;
    }
}

impl Outbox {
    /// One piece of what a channel has to send. It waits while the relay is
    /// slow; [`LinkError::Lost`] once the link is gone.
    pub async fn piece(&self, ch: u32, piece: &[u8]) -> Result<(), LinkError> {
        self.put(Message::binary(with_channel(ch, piece))).await
    }

    pub async fn say(&self, what: &FromMac) -> Result<(), LinkError> {
        let text = serde_json::to_string(what).expect("a control message is JSON");
        self.put(Message::text(text)).await
    }

    async fn put(&self, message: Message) -> Result<(), LinkError> {
        let sent = self.0.send(message).await;
        sent.map_err(|_link_gone| LinkError::Lost)
    }
}

/// Where a phone comes in, and whom it expects there.
#[derive(Debug, Clone)]
pub struct Way {
    pub relay: RelayAddress,
    pub place: Id,
    pub door: Id,
    pub mac: KeyHash,
}

/// A phone's connection to its Mac: the socket and the TLS in it.
#[derive(Debug)]
pub struct PhoneLink {
    socket: Socket,
    channel: Channel,
}

impl PhoneLink {
    /// Come in by a door and shake hands with the Mac. `end` is what this
    /// end calls itself.
    pub async fn connect(way: &Way, end: &str, key: Arc<dyn Signs>) -> Result<Self, LinkError> {
        let channel = Channel::phone(way.mac, key)?;
        let headers = [
            (PLACE_HEADER, way.place.to_string()),
            (DOOR_HEADER, way.door.to_string()),
        ];
        let socket = Socket::connect(&way.relay, PHONE_PATH, end, &headers, PIECE).await?;
        let mut link = Self { socket, channel };
        let shaken = tokio::time::timeout(HANDSHAKE_WITHIN, link.shake_hands()).await;
        shaken.map_err(|_late| LinkError::NoHandshake)??;
        Ok(link)
    }

    async fn shake_hands(&mut self) -> Result<(), LinkError> {
        while !self.channel.is_open() {
            self.take_in().await?;
        }
        Ok(())
    }

    /// The Mac's key, which has the hash that was expected.
    pub fn mac_key(&self) -> PublicKey {
        self.channel.peer().expect("it's open since it connected")
    }

    /// Queue one line. It goes out while [`next_line`](Self::next_line)
    /// waits.
    pub fn send_line(&mut self, line: &str) -> Result<(), LinkError> {
        Ok(self.channel.send_line(line)?)
    }

    /// The Mac's next line. [`Error::Closed`] is a clean end; whatever else
    /// ends it cut it. Dropped before it's ready, it loses nothing.
    pub async fn next_line(&mut self) -> Result<String, LinkError> {
        loop {
            match self.channel.next_line() {
                Ok(Some(line)) => return Ok(line),
                Ok(None) => self.take_in().await?,
                Err(why) => {
                    self.leave().await;
                    return Err(why.into());
                }
            }
        }
    }

    async fn take_in(&mut self) -> Result<(), LinkError> {
        let Self { socket, channel } = self;
        let got = socket.next(|_| channel.to_send().map(Message::binary));
        let bytes = match got.await? {
            Message::Binary(bytes) => bytes,
            Message::Pong(_) => return Ok(()),
            _ => return Err(LinkError::Nonsense),
        };
        if let Err(why) = self.channel.received(&bytes) {
            self.leave().await;
            return Err(why.into());
        }
        Ok(())
    }

    /// End the TLS, then the socket.
    pub async fn close(mut self) {
        self.channel.close();
        self.leave().await;
    }

    /// Send the last words and close the socket.
    async fn leave(&mut self) {
        let Self { socket, channel } = self;
        socket
            .leave(|| channel.to_send().map(Message::binary))
            .await;
    }
}
