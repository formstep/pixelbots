//! What the app needs of the relay's wire to open its own socket: the names,
//! the numbers, and what an answer or a close means (docs/spec-relay.md
//! §3.3 to §3.6).

use forge_phone::relay::{self, Refusal, Why};
use std::time::Duration;

/// The relay's names and numbers. `UniFFI` has no constants, so they're a
/// value.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RelayWire {
    /// Where a phone comes in.
    pub phone_path: String,
    /// Tells a relay from a mistyped address.
    pub health_path: String,
    /// The place's id, as lowercase hex.
    pub place_header: String,
    /// The door, as lowercase hex.
    pub door_header: String,
    pub ping_every: Duration,
    pub pong_within: Duration,
    pub handshake_within: Duration,
    /// The most bytes of a binary message.
    pub longest_message: u32,
}

#[uniffi::export]
pub fn relay_wire() -> RelayWire {
    RelayWire {
        phone_path: relay::PHONE_PATH.into(),
        health_path: relay::HEALTH_PATH.into(),
        place_header: relay::PLACE_HEADER.into(),
        door_header: relay::DOOR_HEADER.into(),
        ping_every: relay::PING_EVERY,
        pong_within: relay::PONG_WITHIN,
        handshake_within: relay::HANDSHAKE_WITHIN,
        longest_message: u32::try_from(relay::PIECE).expect("64 KiB"),
    }
}

/// Why the relay closed the socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CloseReason {
    /// The relay's own failure.
    Relay,
    BadFrame,
    /// This phone isn't let in. The one that isn't tried again by itself.
    Door,
    NoMac,
    Closed,
    Replaced,
    /// The Mac's connection is a new one: connect at once.
    Again,
    TooLarge,
    TooMany,
}

/// What a close code says, if it's one of the relay's. Any other is a
/// failure like a lost network.
#[uniffi::export]
pub fn close_reason(code: u16) -> Option<CloseReason> {
    Why::of(code).map(|why| match why {
        Why::Relay => CloseReason::Relay,
        Why::BadFrame => CloseReason::BadFrame,
        Why::Door => CloseReason::Door,
        Why::NoMac => CloseReason::NoMac,
        Why::Closed => CloseReason::Closed,
        Why::Replaced => CloseReason::Replaced,
        Why::Again => CloseReason::Again,
        Why::TooLarge => CloseReason::TooLarge,
        Why::TooMany => CloseReason::TooMany,
    })
}

/// Why the relay refused a phone's request before the upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RelayRefusal {
    BadRequest,
    Pass,
    NotFound,
    Upgrade,
    SlowDown,
    Relay,
}

/// What an HTTP status refuses, if a relay gives it.
#[uniffi::export]
pub fn relay_refusal(status: u16) -> Option<RelayRefusal> {
    Refusal::of(status).map(|why| match why {
        Refusal::BadRequest => RelayRefusal::BadRequest,
        Refusal::Pass => RelayRefusal::Pass,
        Refusal::NotFound => RelayRefusal::NotFound,
        Refusal::Upgrade => RelayRefusal::Upgrade,
        Refusal::SlowDown => RelayRefusal::SlowDown,
        Refusal::Relay => RelayRefusal::Relay,
    })
}
