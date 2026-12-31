//! `phone.status`, `phone.remove` and `phone.set`: the phones paired with
//! this Mac (docs/spec-relay.md §4.6, §5.9). Yours alone; neither a bot's session nor
//! a phone can call them.
//!
//! No key, no door and not the relay's pass is ever in what they answer.

use serde::{Deserialize, Serialize};

/// The paired phones, and how this Mac is reached by them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhoneStatus {
    /// The address of the relay they use; the last one, if none is paired
    /// any more. `None`: none ever was.
    pub relay: Option<String>,
    pub connection: PhoneConnection,
    /// When another Mac last took this Mac's place at the relay, as one with
    /// a copy of its keys does.
    pub another_mac_ms: Option<i64>,
    /// Whether a phone may answer permission, budget, run start and gate
    /// asks, each signed after Face ID.
    pub signed_answers: bool,
    pub phones: Vec<PhoneInfo>,
    /// Those of them by whose door connecting failed often of late, by
    /// number. From how often on is forged's to say.
    pub failed: Vec<PhoneFailed>,
    pub unfinished: Vec<PhoneUnfinished>,
}

/// How this Mac's connection to the relay is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum PhoneConnection {
    /// There's none to have: no phone is paired, and none is being paired.
    Off,
    /// It hasn't been there since forged started, or since the last one
    /// ended a moment ago.
    Connecting,
    Connected {
        since_ms: i64,
    },
    /// It can't be had. forged keeps trying.
    Away {
        since_ms: i64,
        why: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhoneInfo {
    pub number: u32,
    /// What it calls itself: its own claim.
    pub name: String,
    pub paired_ms: i64,
    /// When it last came in. `None`: it hasn't yet since you paired it.
    pub seen_ms: Option<i64>,
    /// It's connected now.
    pub is_here: bool,
}

/// Connections that came as phone `number` and ended before they had proved
/// its key: its own on a bad network, or somebody else's, who isn't let in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhoneFailed {
    pub number: u32,
    /// How many in the last 24 hours, counted by the hour.
    pub times: u32,
    pub last_ms: i64,
}

/// What a removal still has to do. The phone is refused all the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case", deny_unknown_fields)]
pub enum PhoneUnfinished {
    /// Phone `number` can't be taken out of `phone.toml`, so a forged that
    /// starts again would let it in.
    File { number: u32, why: String },
    /// The relay last heard that phone `number` has a door there.
    Relay { number: u32 },
    /// No phone needs this Mac's keys any more, and they're still there.
    Keys,
}

/// `phone.remove`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhoneRemoveParams {
    pub number: u32,
}

/// The phone is out of `phone.toml`, and its keys are accepted nowhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhoneRemoved {
    /// What it called itself.
    pub name: String,
    /// What's left to do, also of removals before this one.
    pub unfinished: Vec<PhoneUnfinished>,
}

/// `phone.set`: whether phones may give signed answers. It answers nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhoneSetParams {
    pub signed_answers: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use crate::{method, phone};
    use serde_json::json;

    #[test]
    fn how_the_phones_stand_on_the_wire() {
        let status = PhoneStatus {
            relay: Some("relay.example".into()),
            connection: PhoneConnection::Away {
                since_ms: 5,
                why: "the connection to the relay was lost".into(),
            },
            another_mac_ms: Some(4),
            signed_answers: true,
            phones: vec![PhoneInfo {
                number: 1,
                name: "iPhone 15".into(),
                paired_ms: 1,
                seen_ms: None,
                is_here: false,
            }],
            failed: vec![PhoneFailed {
                number: 1,
                times: 12,
                last_ms: 3,
            }],
            unfinished: vec![
                PhoneUnfinished::File {
                    number: 2,
                    why: "no".into(),
                },
                PhoneUnfinished::Relay { number: 3 },
                PhoneUnfinished::Keys,
            ],
        };
        let wire = json!({
            "relay": "relay.example",
            "connection": { "state": "away", "since_ms": 5,
                "why": "the connection to the relay was lost" },
            "another_mac_ms": 4,
            "signed_answers": true,
            "phones": [{ "number": 1, "name": "iPhone 15", "paired_ms": 1, "seen_ms": null,
                "is_here": false }],
            "failed": [{ "number": 1, "times": 12, "last_ms": 3 }],
            "unfinished": [{ "what": "file", "number": 2, "why": "no" },
                { "what": "relay", "number": 3 }, { "what": "keys" }],
        });
        on_the_wire(&status, &wire);
        for (connection, wire) in [
            (PhoneConnection::Off, json!({ "state": "off" })),
            (
                PhoneConnection::Connecting,
                json!({ "state": "connecting" }),
            ),
            (
                PhoneConnection::Connected { since_ms: 5 },
                json!({ "state": "connected", "since_ms": 5 }),
            ),
        ] {
            on_the_wire(&connection, &wire);
        }
    }

    /// Which phone goes is never left to forged.
    #[test]
    fn a_removal_names_its_phone() {
        on_the_wire(&PhoneRemoveParams { number: 1 }, &json!({ "number": 1 }));
        refused::<PhoneRemoveParams>(json!({}));
        refused::<PhoneRemoveParams>(json!({ "number": -1 }));
        refused::<PhoneRemoveParams>(json!({ "number": 1, "all": true }));
        let removed = PhoneRemoved {
            name: "iPad".into(),
            unfinished: Vec::new(),
        };
        on_the_wire(&removed, &json!({ "name": "iPad", "unfinished": [] }));
    }

    #[test]
    fn the_switch_is_named_with_what_its_set_to() {
        let off = PhoneSetParams {
            signed_answers: false,
        };
        on_the_wire(&off, &json!({ "signed_answers": false }));
        refused::<PhoneSetParams>(json!({}));
        refused::<PhoneSetParams>(json!({ "signed_answers": null }));
        refused::<PhoneSetParams>(json!({ "signed_answers": true, "relay": "x.example" }));
    }

    #[test]
    fn a_paired_phone_may_neither_list_the_phones_nor_change_anything_of_them() {
        assert_eq!(phone::access(method::PHONE_STATUS), None);
        assert_eq!(phone::access(method::PHONE_REMOVE), None);
        assert_eq!(phone::access(method::PHONE_SET), None);
    }
}
