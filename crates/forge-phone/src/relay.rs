//! The relay's wire (docs/spec-relay.md §3.2 to §3.6): its numbers and
//! names, its control messages, the channel on a frame, the id of a place,
//! an address it's reached at.
//!
//! It knows no socket: that's `link`'s. `relay/src/wire.ts` and
//! `refusals.ts` hold the same; `relay/test/cases.json` keeps them the same.

use crate::keys::KeyError;
use aws_lc_rs::rand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

/// Where a Mac opens its place.
pub const MAC_PATH: &str = "/v1/mac";
/// Where a phone comes in by a door.
pub const PHONE_PATH: &str = "/v1/phone";
/// Tells a relay from a mistyped address.
pub const HEALTH_PATH: &str = "/v1/health";
/// A Mac's: the place's key, as hex.
pub const PLACE_KEY_HEADER: &str = "Forge-Place-Key";
/// A phone's: the place's id, as hex.
pub const PLACE_HEADER: &str = "Forge-Place";
/// A phone's: its door, as hex.
pub const DOOR_HEADER: &str = "Forge-Door";

/// Between two pings of an end.
pub const PING_EVERY: Duration = Duration::from_secs(25);
/// How long a pong may take before the end gives the connection up.
pub const PONG_WITHIN: Duration = Duration::from_secs(10);
/// How long the TLS handshake inside may take, from the channel's opening.
pub const HANDSHAKE_WITHIN: Duration = Duration::from_secs(10);

/// Bytes of the TLS stream in one binary message.
pub const PIECE: usize = 65_536;
/// Bytes of the channel in front of a piece on the Mac's socket.
pub const CHANNEL: usize = 4;
/// Bytes of a control message.
pub const CONTROL: usize = 4_096;
/// Doors open at a place: 8 phones and a pairing.
pub const DOORS: usize = 9;
/// Binary messages on one channel in a minute, each way.
pub const PIECES_A_MINUTE: u32 = 12_000;
/// Control messages from a Mac in a minute, besides one for each channel it
/// was told of.
pub const CONTROLS_A_MINUTE: u32 = 600;

/// `N` bytes, written as lowercase hex and in no other way.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Hex<const N: usize>(pub [u8; N]);

/// A place's id, or a door.
pub type Id = Hex<16>;

/// What a relay lets a Mac in with. Like [`PlaceKey`] it has no `Display`:
/// whoever writes it down says so with `.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pass(pub Hex<32>);

/// The secret that opens a Mac's place at a relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceKey(pub Hex<32>);

impl PlaceKey {
    /// A new one, from the system's randomness.
    pub fn generate() -> Result<Self, KeyError> {
        Hex::generate().map(Self)
    }
}

impl<const N: usize> Hex<N> {
    /// New ones, from the system's randomness.
    pub fn generate() -> Result<Self, KeyError> {
        let mut bytes = [0; N];
        rand::fill(&mut bytes).map_err(|_unspecified| KeyError::NotMade)?;
        Ok(Self(bytes))
    }

    pub fn parse(text: &str) -> Option<Self> {
        let digit = |c: u8| match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        };
        let digits: Vec<u8> = text.bytes().map(digit).collect::<Option<_>>()?;
        if digits.len() != 2 * N {
            return None;
        }
        let mut bytes = [0; N];
        for (byte, pair) in bytes.iter_mut().zip(digits.chunks(2)) {
            *byte = pair[0] << 4 | pair[1];
        }
        Some(Self(bytes))
    }
}

impl<const N: usize> fmt::Display for Hex<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// Some of these are secrets, so what they are isn't said.
impl<const N: usize> fmt::Debug for Hex<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Hex<{N}>")
    }
}

impl<const N: usize> From<Hex<N>> for String {
    fn from(hex: Hex<N>) -> Self {
        hex.to_string()
    }
}

impl<const N: usize> TryFrom<String> for Hex<N> {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text).ok_or_else(|| format!("not {N} bytes as lowercase hex"))
    }
}

/// The id of the place that `key` opens.
pub fn place_id(key: &PlaceKey) -> Id {
    named("forge-relay place v1", &key.0.0)
}

/// An id made from a secret: the first 16 bytes of the SHA-256 of what it's
/// for, a zero byte and the secret.
pub(crate) fn named(what_for: &str, secret: &[u8]) -> Id {
    let hash = Sha256::new()
        .chain_update(what_for)
        .chain_update([0])
        .chain_update(secret)
        .finalize();
    let mut id = [0; 16];
    id.copy_from_slice(&hash[..16]);
    Hex(id)
}

/// Where a relay is reached: a host name in lowercase, with `:port` when it
/// isn't 443 (on this machine, 80). One relay is written in one way.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct RelayAddress(String);

/// Why a text is no [`RelayAddress`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    #[error("a relay's address has {MIN} to {MAX} characters", MIN = RelayAddress::MIN, MAX = RelayAddress::MAX)]
    Length,
    #[error("a relay's address has only small letters, digits, `-`, `.` and `:`")]
    Character,
    #[error("a relay's address is a host name, with `:` and a port only when it isn't 443")]
    Port,
}

impl RelayAddress {
    /// The shortest and the longest address, in bytes.
    pub const MIN: usize = 4;
    pub const MAX: usize = 100;

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn host(&self) -> &str {
        self.0.split_once(':').map_or(&self.0, |(host, _)| host)
    }

    pub fn port(&self) -> u16 {
        match self.0.split_once(':') {
            Some((_, port)) => port.parse().expect("it was read as a port"),
            None => usual_port(self.host()),
        }
    }

    /// Whether it's this machine, the one place reached without TLS: how
    /// the tests reach a relay.
    pub fn is_here(&self) -> bool {
        is_here(self.host())
    }
}

fn is_here(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1")
}

/// The port of an address that names none: `wss`'s, or `ws`'s.
fn usual_port(host: &str) -> u16 {
    if is_here(host) { 80 } else { 443 }
}

impl FromStr for RelayAddress {
    type Err = AddressError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if !(Self::MIN..=Self::MAX).contains(&text.len()) {
            return Err(AddressError::Length);
        }
        let fits =
            |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'.' | b':');
        if !text.bytes().all(fits) {
            return Err(AddressError::Character);
        }
        let (host, port) = text
            .split_once(':')
            .map_or((text, None), |(host, port)| (host, Some(port)));
        // One relay has one spelling: no zeros in front, no port that goes
        // without saying, no dot at the end.
        let is_port = |text: &str| {
            text.parse::<u16>().is_ok_and(|port| {
                port.to_string() == text && ![0, 443, usual_port(host)].contains(&port)
            })
        };
        if host.is_empty() || host.ends_with('.') || !port.is_none_or(is_port) {
            return Err(AddressError::Port);
        }
        Ok(Self(text.to_string()))
    }
}

impl fmt::Display for RelayAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<RelayAddress> for String {
    fn from(address: RelayAddress) -> Self {
        address.0
    }
}

impl TryFrom<String> for RelayAddress {
    type Error = AddressError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

/// What a Mac says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum FromMac {
    /// These doors are open now, and no other.
    Doors { doors: Vec<Id> },
    /// Close that phone's socket.
    Close { ch: u32 },
}

impl FromMac {
    /// What `text` says, if it's a control message.
    pub fn parse(text: &str) -> Option<Self> {
        match control(text)? {
            Self::Doors { doors } if doors.len() > DOORS => None,
            said => Some(said),
        }
    }
}

fn control<T: DeserializeOwned>(text: &str) -> Option<T> {
    if text.len() > CONTROL {
        return None;
    }
    // An object first: serde would take a list for a tagged enum too.
    let said: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text).ok()?;
    serde_json::from_value(said.into()).ok()
}

/// What the relay says to a Mac.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum ToMac {
    /// A phone came in by that door; its bytes follow on this channel.
    Open { ch: u32, door: Id },
    /// That phone's socket is gone, whoever closed it.
    Closed { ch: u32 },
}

impl ToMac {
    /// What `text` says, if it's a control message.
    pub fn parse(text: &str) -> Option<Self> {
        control(text)
    }
}

/// `piece` with its channel in front, as it goes on the Mac's socket.
pub fn with_channel(ch: u32, piece: &[u8]) -> Vec<u8> {
    [&ch.to_be_bytes(), piece].concat()
}

/// The channel and the piece of a frame on the Mac's socket, if it's long
/// enough to name one.
pub fn channel_of(frame: &[u8]) -> Option<(u32, &[u8])> {
    let (ch, piece) = frame.split_first_chunk::<CHANNEL>()?;
    Some((u32::from_be_bytes(*ch), piece))
}

/// Why the relay refuses a request before its upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    BadRequest,
    Pass,
    NotFound,
    Upgrade,
    SlowDown,
    Relay,
}

impl Refusal {
    const ALL: [Self; 6] = [
        Self::BadRequest,
        Self::Pass,
        Self::NotFound,
        Self::Upgrade,
        Self::SlowDown,
        Self::Relay,
    ];

    /// What an answer with this HTTP status refuses, if a relay gives it.
    pub fn of(status: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|why| why.answer().0 == status)
    }

    /// The HTTP status, and the word in its body.
    pub fn answer(self) -> (u16, &'static str) {
        match self {
            Self::BadRequest => (400, "bad_request"),
            Self::Pass => (401, "pass"),
            Self::NotFound => (404, "not_found"),
            Self::Upgrade => (426, "upgrade"),
            Self::SlowDown => (429, "slow_down"),
            Self::Relay => (500, "relay"),
        }
    }
}

/// Why the relay closes a socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The relay's own failure.
    Relay,
    BadFrame,
    Door,
    NoMac,
    Closed,
    Replaced,
    Again,
    TooLarge,
    TooMany,
}

impl Why {
    const ALL: [Self; 9] = [
        Self::Relay,
        Self::BadFrame,
        Self::Door,
        Self::NoMac,
        Self::Closed,
        Self::Replaced,
        Self::Again,
        Self::TooLarge,
        Self::TooMany,
    ];

    /// What a close with this code says, if it's one of the relay's. Any
    /// other is a failure like a lost network.
    pub fn of(code: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|why| why.close().0 == code)
    }

    /// The close code, and the word that is its reason.
    pub fn close(self) -> (u16, &'static str) {
        match self {
            Self::Relay => (1011, "relay"),
            Self::BadFrame => (4400, "bad_frame"),
            Self::Door => (4403, "door"),
            Self::NoMac => (4404, "no_mac"),
            Self::Closed => (4408, "closed"),
            Self::Replaced => (4409, "replaced"),
            Self::Again => (4410, "again"),
            Self::TooLarge => (4413, "too_large"),
            Self::TooMany => (4429, "too_many"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_testkit::random;

    #[test]
    fn a_status_and_a_close_code_are_read_as_what_they_were() {
        for refusal in Refusal::ALL {
            assert_eq!(Refusal::of(refusal.answer().0), Some(refusal));
        }
        for why in Why::ALL {
            assert_eq!(Why::of(why.close().0), Some(why));
        }
        assert_eq!(Refusal::of(502), None);
        for code in [1000, 1001, 1006, 1012, 4401] {
            assert_eq!(Why::of(code), None);
        }
    }

    #[test]
    fn a_pass_and_a_place_key_say_nothing_in_a_log() {
        let bytes = Hex([0xa5; 32]);
        assert_eq!(format!("{:?}", Pass(bytes)), "Pass(Hex<32>)");
        assert_eq!(format!("{:?}", PlaceKey(bytes)), "PlaceKey(Hex<32>)");
    }

    /// As an address comes from a config; in a pairing code, its own tests
    /// refuse it.
    #[test]
    fn refuses_what_is_no_address() {
        let long = "a".repeat(101);
        for (text, why) in [
            ("", AddressError::Length),
            ("a.b", AddressError::Length),
            (&long, AddressError::Length),
            ("https://relay.example", AddressError::Character),
            ("Relay.example", AddressError::Character),
            ("relay.example:0", AddressError::Port),
            // Other spellings of `relay.example`, `localhost` and
            // `relay.example:8787`.
            ("relay.example:443", AddressError::Port),
            ("relay.example:0443", AddressError::Port),
            ("relay.example.", AddressError::Port),
            ("localhost:80", AddressError::Port),
            ("localhost:443", AddressError::Port),
            ("127.0.0.1:80", AddressError::Port),
            ("relay.example:08787", AddressError::Port),
            ("relay.example.:8787", AddressError::Port),
        ] {
            assert_eq!(text.parse::<RelayAddress>(), Err(why), "{text}");
            let as_json = serde_json::from_value::<RelayAddress>(text.into());
            assert!(as_json.is_err(), "{text}");
        }
        let here = |text: &str| text.parse::<RelayAddress>().unwrap().is_here();
        assert!(here("localhost:8787") && here("127.0.0.1:8787"));
        assert!(!here("localhost.example") && !here("127.0.0.1.example:80"));
        let port = |text: &str| text.parse::<RelayAddress>().unwrap().port();
        assert_eq!(port("relay.example"), 443);
        assert_eq!(port("relay.example:80"), 80);
        assert_eq!(port("localhost"), 80);
        assert_eq!(port("localhost:8787"), 8787);
    }

    /// Whatever a socket brings: no frame panics, and one that names a
    /// channel is how it's written.
    #[test]
    fn a_frame_reads_back_or_names_no_channel() {
        let mut number = random::numbers(12);
        for _ in 0..2_000 {
            let length = number(12);
            let bytes = std::iter::repeat_with(|| u8::try_from(number(256)).unwrap());
            let frame: Vec<u8> = bytes.take(length).collect();
            match channel_of(&frame) {
                Some((ch, piece)) => assert_eq!(with_channel(ch, piece), frame),
                None => assert!(frame.len() < CHANNEL),
            }
        }
    }
}
