//! `phone.pair.*`: pairing a phone from this Mac (docs/spec-relay.md §4.5,
//! §5.9). Yours alone; neither a bot's session nor a phone can call them.
//!
//! A relay's pass comes in and never goes out. The code and the digits go to
//! whoever started the pairing, and no log holds any of them.

use serde::{Deserialize, Serialize};
use std::fmt;

/// `phone.pair.start`: open a pairing, in place of the one that's open.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhonePairStartParams {
    /// The relay's address; the one the paired phones use if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay: Option<String>,
    /// What the relay lets this Mac in with; the one that's kept if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<String>,
}

/// Without the pass.
impl fmt::Debug for PhonePairStartParams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhonePairStartParams")
            .field("relay", &self.relay)
            .finish_non_exhaustive()
    }
}

/// The `data` of the error `phone.pair.start` gives when it needs a pass
/// that isn't there: ask for it, and start again with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhonePassNeeded {
    /// The relay it's for.
    pub needs_pass_for: String,
}

/// An open pairing.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhonePairStarted {
    /// Which one: the other calls name it.
    pub pairing: String,
    /// What the phone scans, or is given as text.
    pub code: String,
    /// When the code stops being good.
    pub expires_ms: i64,
}

/// Without the id and the code.
impl fmt::Debug for PhonePairStarted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhonePairStarted")
            .field("expires_ms", &self.expires_ms)
            .finish_non_exhaustive()
    }
}

/// `phone.pair.wait` and `phone.pair.cancel`: the pairing you started.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhonePairParams {
    pub pairing: String,
}

/// Without the id.
impl fmt::Debug for PhonePairParams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhonePairParams").finish_non_exhaustive()
    }
}

/// The phone that asks to be paired, as `phone.pair.wait` answers.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhonePairAsks {
    /// What it calls itself: its own claim.
    pub name: String,
    /// Six digits, which the phone in your hand has to show too.
    pub digits: String,
}

/// Without the digits.
impl fmt::Debug for PhonePairAsks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhonePairAsks")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// `phone.pair.confirm`: whether the phone that asks shows these digits.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhonePairConfirmParams {
    pub pairing: String,
    pub yes: bool,
}

/// Without the id.
impl fmt::Debug for PhonePairConfirmParams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhonePairConfirmParams")
            .field("yes", &self.yes)
            .finish_non_exhaustive()
    }
}

/// What came of your answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhonePairConfirmed {
    /// The phone's number, once it came back by its own door; `None`: you
    /// refused it.
    pub number: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    #[test]
    fn what_starts_and_answers_a_pairing_on_the_wire() {
        let start = PhonePairStartParams {
            relay: Some("relay.example".into()),
            pass: None,
        };
        on_the_wire(&start, &json!({ "relay": "relay.example" }));
        assert_eq!(
            read::<PhonePairStartParams>(json!({})),
            PhonePairStartParams::default()
        );
        refused::<PhonePairStartParams>(json!({ "place": "x" }));
        let yes = PhonePairConfirmParams {
            pairing: "1d".into(),
            yes: true,
        };
        on_the_wire(&yes, &json!({ "pairing": "1d", "yes": true }));
        // Neither whose pairing it is nor your answer goes without saying.
        refused::<PhonePairConfirmParams>(json!({ "yes": true }));
        refused::<PhonePairConfirmParams>(json!({ "pairing": "1d" }));
        refused::<PhonePairParams>(json!({}));
    }

    #[test]
    fn no_secret_of_a_pairing_is_in_what_a_log_would_hold() {
        let secret = "5ec2e7";
        let given = || secret.to_string();
        let shown = format!(
            "{:?} {:?} {:?} {:?} {:?}",
            PhonePairStartParams {
                relay: Some("relay.example".into()),
                pass: Some(given()),
            },
            PhonePairStarted {
                pairing: given(),
                code: given(),
                expires_ms: 1,
            },
            PhonePairParams { pairing: given() },
            PhonePairAsks {
                name: "iPhone 15".into(),
                digits: given(),
            },
            PhonePairConfirmParams {
                pairing: given(),
                yes: true,
            },
        );
        assert!(shown.contains("relay.example"), "{shown}");
        assert!(shown.contains("iPhone 15"), "{shown}");
        assert!(!shown.contains(secret), "{shown}");
    }
}
