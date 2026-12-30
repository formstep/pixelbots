//! A phone's `session.hello` (docs/spec-relay.md §5.3), whose params and
//! answer are its own: a phone never sends or sees [`crate::PROTOCOL_VERSION`].

use serde::{Deserialize, Serialize};
use std::fmt;

/// The version of what a phone and forged say to each other that this build
/// speaks. Until others use the app, forged serves this one alone.
pub const PHONE_VERSION: u32 = 1;
/// The oldest version this build's forged still serves.
pub const MIN_PHONE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloParams {
    /// `forge-ios/<version>`.
    pub client: String,
    /// The version of this the app speaks.
    pub phone: u32,
    /// Only when pairing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair: Option<Pair>,
}

/// What a phone that asks to be paired says of itself.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    /// The pairing secret of the code it read, in hex.
    pub secret: String,
    /// What the phone calls itself.
    pub name: String,
    /// The public half of its answer key, base64 of its DER; a phone without
    /// Face ID or Touch ID has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_key: Option<String>,
}

/// Without the secret, so that no log holds it.
impl fmt::Debug for Pair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pair")
            .field("name", &self.name)
            .field("answer_key", &self.answer_key)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloResult {
    pub daemon_version: String,
    /// The version forged speaks on this connection: the app's.
    pub phone: u32,
    /// The oldest version this forged serves.
    pub min_phone: u32,
    /// The Mac's host name without `.local`.
    pub mac: String,
    /// The address this Mac is reached at now.
    pub relay: String,
    /// Whether this Mac takes signed answers.
    pub signed_answers: bool,
    /// This phone's number on the Mac.
    pub number: u32,
    /// Whether forged holds a device token for this phone.
    pub push: bool,
    /// Only at pairing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paired: Option<Paired>,
}

/// What a phone that's paired now comes in by from here on.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paired {
    pub number: u32,
    /// Its own door at the relay, in hex.
    pub door: String,
}

/// Without the door, so that no log holds it.
impl fmt::Debug for Paired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Paired")
            .field("number", &self.number)
            .finish_non_exhaustive()
    }
}

/// The `data` of the [`crate::code::VERSION_MISMATCH`] a phone is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mismatch {
    pub update: Update,
    pub phone: u32,
    pub min_phone: u32,
}

/// Which of the two to update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Update {
    App,
    Mac,
}

/// The `data` of the [`crate::code::FORBIDDEN`] that a phone which asked to
/// be paired is answered. Any other `FORBIDDEN` at the pairing door has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotPaired {
    pub why: WhyNotPaired,
}

/// Why a phone isn't paired: as much as the error's message says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhyNotPaired {
    /// The code is used up, too old or wrong. Which of these isn't said, as
    /// whoever tries codes would learn from it.
    BadCode,
    /// It was refused on the Mac, or ended there.
    Refused,
    /// Nobody confirmed on the Mac in time.
    NotConfirmed,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neither_the_secret_nor_the_door_is_in_what_a_log_would_hold() {
        let pair = Pair {
            secret: "5ec2e7".into(),
            name: "iPhone 15".into(),
            answer_key: None,
        };
        let paired = Paired {
            number: 1,
            door: "d002".into(),
        };
        let shown = format!("{pair:?} {paired:?}");
        assert!(shown.contains("iPhone 15"), "{shown}");
        assert!(!shown.contains("5ec2e7"), "{shown}");
        assert!(!shown.contains("d002"), "{shown}");
    }
}
