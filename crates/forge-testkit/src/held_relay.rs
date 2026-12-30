//! A relay for one Mac that reads only when a test asks it to, so that a
//! test can have it stop, or see what a Mac sent and nothing else.
//!
//! It takes any pass, and says nothing by itself. One that behaves is
//! [`relay`](crate::relay)'s.

use forge_phone::relay::{FromMac, RelayAddress, channel_of};
use futures_util::StreamExt;
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, accept_async};

/// As little as the system may keep of what isn't read yet.
const UNREAD: u32 = 16 << 10;

/// One that a Mac may connect to.
#[derive(Debug)]
pub struct HeldRelay(TcpListener);

/// Its end of the Mac's connection.
#[derive(Debug)]
pub struct Held(WebSocketStream<TcpStream>);

/// What a Mac sent.
#[derive(Debug, PartialEq, Eq)]
pub enum Sent {
    Say(FromMac),
    /// How many bytes for the phone on that channel.
    Piece(u32, usize),
}

impl HeldRelay {
    /// # Panics
    ///
    /// If this Mac gives it no port.
    pub fn start() -> Self {
        let socket = TcpSocket::new_v4().expect("a socket");
        socket.set_recv_buffer_size(UNREAD).expect("a small buffer");
        let any = "127.0.0.1:0".parse().expect("an address");
        socket.bind(any).expect("a port");
        Self(socket.listen(1).expect("it listens"))
    }

    pub fn named(&self) -> RelayAddress {
        let address = self.0.local_addr().expect("its address").to_string();
        address.parse().expect("an address and a port")
    }

    /// Take the Mac's connection, and read nothing of it.
    ///
    /// # Panics
    ///
    /// If what comes is no WebSocket.
    pub async fn opened(&self) -> Held {
        let (stream, _) = self.0.accept().await.expect("a Mac");
        Held(accept_async(stream).await.expect("an upgrade"))
    }
}

impl Held {
    /// Read all the Mac sends, until it closes the connection.
    ///
    /// # Panics
    ///
    /// If it sends what no Mac sends.
    pub async fn all(mut self) -> Vec<Sent> {
        let mut sent = Vec::new();
        while let Some(Ok(message)) = self.0.next().await {
            sent.push(match message {
                Message::Text(text) => Sent::Say(FromMac::parse(&text).expect("a control message")),
                Message::Binary(bytes) => {
                    let (ch, piece) = channel_of(&bytes).expect("a channel's");
                    Sent::Piece(ch, piece.len())
                }
                _ => continue,
            });
        }
        sent
    }
}
