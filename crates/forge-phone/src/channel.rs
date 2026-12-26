//! One TLS connection between a phone and a Mac, at either end: bytes in,
//! bytes out, lines in, lines out (docs/spec-relay.md §4.2, §4.3).
//!
//! It knows neither the relay nor what a line says. It keeps no time: how
//! long a handshake may take is for whoever holds the socket.

use crate::keys::{KeyHash, MacKey, PublicKey, SignError, Signs};
use crate::relay::PIECE;
use crate::tls::{self, PROTOCOL, Peer};
use rustls::{CertificateError, Connection, OtherError};
use std::collections::VecDeque;
use std::fmt;
use std::io::{Read, Write};
use std::ops::Range;
use std::sync::Arc;

/// The bytes of the longest line, without its newline.
pub const LINE: usize = 6 << 20;

/// The most bytes that wait to be sent, but for the little TLS puts around
/// the last line: two of the longest lines, and room for shorter ones.
pub const WAITING: usize = 16 << 20;

/// Why a channel does nothing more, or not what it was asked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The other end showed a key that isn't the one expected here.
    #[error("the other end has another key than the one expected")]
    WrongKey,
    /// TLS failed, while shaking hands or after: what rustls says of it.
    #[error("no safe connection: {0}")]
    Handshake(String),
    #[error("the connection isn't open yet")]
    NotOpen,
    #[error("a line is longer than 6 MiB")]
    LineTooLong,
    #[error("a line isn't one line of text")]
    NotText,
    /// The line wasn't taken; it can be once what waits was sent.
    #[error("too much waits to be sent")]
    Full,
    /// An end closed it as TLS does. A socket that stops without it was cut.
    #[error("the connection is closed")]
    Closed,
    #[error("this end's key didn't sign")]
    Signing,
}

/// One TLS connection between a phone and a Mac, at either end.
///
/// After [`received`](Self::received), take the lines and then send what
/// [`to_send`](Self::to_send) gives; after [`send_line`](Self::send_line),
/// send it too. Once it failed it says why each time it's asked, and only
/// `to_send` still gives something: the last words for the other end.
pub struct Channel {
    /// Boxed, as it's large and a channel is handed around.
    tls: Box<Connection>,
    lines: Lines,
    /// What TLS made that no message took yet. It's kept here, as rustls
    /// doesn't say how much it holds.
    waiting: VecDeque<u8>,
    /// The handshake is done and both ends speak the same protocol.
    open: bool,
    /// This end said it's closing.
    closing: bool,
    /// The other end said so.
    left: bool,
    failed: Option<Error>,
}

impl Channel {
    /// The phone's end. `mac` is the hash from the pairing code.
    pub fn phone(mac: KeyHash, key: Arc<dyn Signs>) -> Result<Self, Error> {
        Self::new(tls::phone(mac, key))
    }

    /// The Mac's end.
    pub fn mac(key: &MacKey, peer: Peer) -> Result<Self, Error> {
        Self::new(tls::mac(key, peer))
    }

    fn new(tls: Result<Connection, rustls::Error>) -> Result<Self, Error> {
        let mut tls = tls.map_err(|why| meant(&why))?;
        // Past its limit rustls would take a part of a line. `send_line` has
        // a limit of its own, for whole ones.
        tls.set_buffer_limit(None);
        Ok(Self {
            tls: Box::new(tls),
            lines: Lines::default(),
            waiting: VecDeque::new(),
            open: false,
            closing: false,
            left: false,
            failed: None,
        })
    }

    /// The bytes of one WebSocket message from the relay.
    pub fn received(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.not_failed()?;
        let mut rest = bytes;
        while !rest.is_empty() && !self.left {
            if let Err(why) = self.take_in(&mut rest) {
                return Err(self.fail(why));
            }
        }
        Ok(())
    }

    fn take_in(&mut self, rest: &mut &[u8]) -> Result<(), Error> {
        let read = self.tls.read_tls(rest);
        read.map_err(|why| Error::Handshake(why.to_string()))?;
        let state = self.tls.process_new_packets().map_err(|why| meant(&why))?;
        if !self.open && !self.tls.is_handshaking() {
            // An end that names no protocol gets this far with rustls.
            if self.tls.alpn_protocol() != Some(PROTOCOL) {
                return Err(Error::Handshake("the other end speaks another way".into()));
            }
            self.open = true;
        }
        let mut text = vec![0; state.plaintext_bytes_to_read()];
        let read = self.tls.reader().read_exact(&mut text);
        read.expect("rustls has as many bytes as it says");
        self.left = state.peer_has_closed();
        self.lines.push(&text)
    }

    /// The next WebSocket message to send, at most [`PIECE`] bytes; `None`
    /// when there is none.
    pub fn to_send(&mut self) -> Option<Vec<u8>> {
        self.collect();
        let length = self.waiting.len().min(PIECE);
        let piece: Vec<u8> = self.waiting.drain(..length).collect();
        if self.waiting.is_empty() {
            // A channel lives for hours; its longest line's room needn't.
            self.waiting.shrink_to(PIECE);
        }
        (!piece.is_empty()).then_some(piece)
    }

    fn collect(&mut self) {
        while self.tls.wants_write() {
            let written = self.tls.write_tls(&mut self.waiting);
            written.expect("memory takes all of it");
        }
    }

    /// Queue one line of the protocol. An error before the handshake is
    /// done, and [`Error::Full`] when more than [`WAITING`] bytes would wait
    /// with it: send what [`to_send`](Self::to_send) gives first.
    pub fn send_line(&mut self, line: &str) -> Result<(), Error> {
        self.not_failed()?;
        if self.closing || self.left {
            return Err(Error::Closed);
        }
        if !self.open {
            return Err(Error::NotOpen);
        }
        if line.len() > LINE {
            return Err(Error::LineTooLong);
        }
        if line.contains('\n') {
            return Err(Error::NotText);
        }
        self.collect();
        if self.waiting.len() + line.len() >= WAITING {
            return Err(Error::Full);
        }
        let written = self.tls.writer().write_all(format!("{line}\n").as_bytes());
        written.expect("rustls keeps what it's given, without a limit");
        Ok(())
    }

    /// The next whole line from the other end, without its newline. Once
    /// that end has closed the connection and every line was taken, it's
    /// [`Error::Closed`]. While it's `None`, a socket that ends was cut.
    pub fn next_line(&mut self) -> Result<Option<String>, Error> {
        self.not_failed()?;
        match self.lines.next() {
            Some(line) => match String::from_utf8(line) {
                Ok(line) => Ok(Some(line)),
                Err(_) => Err(self.fail(Error::NotText)),
            },
            None if self.left => Err(Error::Closed),
            None => Ok(None),
        }
    }

    /// Whether a line can be sent. A phone's end is open as soon as it has
    /// checked the Mac; that the Mac took the phone's key, its first answer
    /// says.
    pub fn is_open(&self) -> bool {
        self.open && !self.closing && !self.left && self.failed.is_none()
    }

    /// The other end's key once the handshake is done; on the pairing door,
    /// the key that asks.
    pub fn peer(&self) -> Option<PublicKey> {
        let shown = self.tls.peer_certificates().filter(|_| self.open)?;
        PublicKey::from_der(shown.first()?).ok()
    }

    /// Start a clean end; [`to_send`](Self::to_send) then gives the last
    /// bytes.
    pub fn close(&mut self) {
        if !self.closing {
            self.closing = true;
            self.tls.send_close_notify();
        }
    }

    fn not_failed(&self) -> Result<(), Error> {
        self.failed.clone().map_or(Ok(()), Err)
    }

    fn fail(&mut self, why: Error) -> Error {
        // What rustls refused it has told the other end already.
        self.close();
        self.failed = Some(why.clone());
        why
    }
}

impl fmt::Debug for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Channel")
            .field("open", &self.open)
            .field("closing", &self.closing)
            .field("left", &self.left)
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}

/// What an error of rustls means to whoever holds a channel.
fn meant(why: &rustls::Error) -> Error {
    match why {
        rustls::Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure) => {
            Error::WrongKey
        }
        rustls::Error::Other(OtherError(why)) if why.is::<SignError>() => Error::Signing,
        why => Error::Handshake(why.to_string()),
    }
}

/// Cuts what comes in into lines.
#[derive(Default)]
struct Lines {
    bytes: Vec<u8>,
    /// What of `bytes` was given as lines.
    given: usize,
    /// What of `bytes` holds no newline that wasn't given.
    searched: usize,
    /// The length so far of the line that isn't whole yet.
    unfinished: usize,
}

impl Lines {
    fn push(&mut self, bytes: &[u8]) -> Result<(), Error> {
        for (at, part) in bytes.split(|byte| *byte == b'\n').enumerate() {
            if at > 0 {
                self.unfinished = 0;
            }
            self.unfinished += part.len();
            if self.unfinished > LINE {
                return Err(Error::LineTooLong);
            }
        }
        self.bytes.drain(..self.given);
        self.searched -= self.given;
        self.given = 0;
        self.bytes.extend(bytes);
        Ok(())
    }

    fn next(&mut self) -> Option<Vec<u8>> {
        let unread = &self.bytes[self.searched..];
        let Some(length) = unread.iter().position(|byte| *byte == b'\n') else {
            self.searched = self.bytes.len();
            return None;
        };
        let line = Range {
            start: self.given,
            end: self.searched + length,
        };
        self.given = line.end + 1;
        self.searched = self.given;
        Some(self.bytes[line].to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_testkit::random;

    /// However the bytes are cut, the lines that come out are those that
    /// went in.
    #[test]
    fn lines_are_the_same_however_they_come() {
        let mut number = random::numbers(6);
        for _ in 0..300 {
            let count = number(20);
            let sent: Vec<Vec<u8>> = (0..count)
                .map(|_| {
                    let length = number(40);
                    vec![b'a' + u8::try_from(number(26)).unwrap(); length]
                })
                .collect();
            let mut stream: Vec<u8> = sent.iter().flat_map(|l| [l, &b"\n"[..]].concat()).collect();
            stream.extend(b"no line yet");
            let (mut lines, mut got) = (Lines::default(), Vec::new());
            let mut rest = stream.as_slice();
            while !rest.is_empty() {
                let (part, after) = rest.split_at((1 + number(50)).min(rest.len()));
                lines.push(part).unwrap();
                rest = after;
                // Not every time: lines may wait.
                for _ in 0..number(3) {
                    got.extend(lines.next());
                }
            }
            got.extend(std::iter::from_fn(|| lines.next()));
            assert_eq!(got, sent);
        }
    }

    #[test]
    fn a_line_over_6_mib_is_refused_before_it_ends() {
        let most = vec![b'x'; LINE];
        let mut lines = Lines::default();
        lines.push(&most).unwrap();
        assert_eq!(lines.push(b"x"), Err(Error::LineTooLong));

        let mut lines = Lines::default();
        lines.push(&most).unwrap();
        lines.push(b"\nnext\n").unwrap();
        assert_eq!(lines.next().map(|line| line.len()), Some(LINE));
        assert_eq!(lines.next(), Some(b"next".to_vec()));
    }
}
