//! The relay's wire (docs/spec-relay.md §3.2 to §3.6): its numbers and
//! names, its control messages, the channel on a frame, the id of a place.
//!
//! It knows no socket and nothing else of the testkit, so that it can move:
//! milestone R2 makes `forge-phone`, and this becomes its `relay.rs`.
//! `relay/src/wire.ts` and `refusals.ts` hold the same;
//! `relay/test/cases.json` keeps them the same.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;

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
/// Control messages from a Mac in a minute.
pub const CONTROLS_A_MINUTE: u32 = 600;

/// `N` bytes, written as lowercase hex and in no other way.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Hex<const N: usize>(pub [u8; N]);

/// A place's id, or a door.
pub type Id = Hex<16>;
/// A relay pass, or the key of a place.
pub type Secret = Hex<32>;

impl<const N: usize> Hex<N> {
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
pub fn place_id(key: &Secret) -> Id {
    let hash = Sha256::new()
        .chain_update("forge-relay place v1\0")
        .chain_update(key.0)
        .finalize();
    let mut id = [0; 16];
    id.copy_from_slice(&hash[..16]);
    Hex(id)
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
        if text.len() > CONTROL {
            return None;
        }
        // An object first: serde would take a list for a tagged enum too.
        let said: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text).ok()?;
        match serde_json::from_value(said.into()).ok()? {
            Self::Doors { doors } if doors.len() > DOORS => None,
            said => Some(said),
        }
    }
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
