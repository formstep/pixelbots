//! `vectors.json`, which the Swift package's tests read too: what forge-phone
//! writes for given values, byte for byte.

use forge_phone::answer::{Answer, Answered, RequestId};
use forge_phone::keys::{KeyHash, PublicKey};
use forge_phone::pairing::{PairingCode, PairingSecret, digits};
use forge_phone::relay::Hex;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Vectors {
    #[serde(rename = "about")]
    _about: Vec<String>,
    codes: Vec<Code>,
    refused: Vec<Refused>,
    digits: Vec<Pairing>,
    answers: Vec<Signed>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Code {
    text: String,
    place: Hex<16>,
    mac: Hex<32>,
    secret: Hex<16>,
    relay: String,
    door: Hex<16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Refused {
    text: String,
    says: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pairing {
    mac: Hex<91>,
    connection: Hex<91>,
    answer: Option<Hex<91>>,
    secret: Hex<16>,
    digits: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Signed {
    mac: Hex<32>,
    factory: String,
    approval: String,
    answer: String,
    shown: Hex<32>,
    request_id: String,
    message: String,
}

fn vectors() -> Vectors {
    serde_json::from_str(include_str!("vectors.json")).expect("the vectors")
}

#[test]
fn pairing_codes() {
    let all = vectors();
    assert!(!all.codes.is_empty() && !all.refused.is_empty());
    for Code {
        text,
        place,
        mac,
        secret,
        relay,
        door,
    } in all.codes
    {
        let code = PairingCode {
            place,
            mac: KeyHash::new(mac.0),
            secret: PairingSecret::new(secret.0),
            relay: relay.parse().unwrap(),
        };
        assert_eq!(code.to_string(), text);
        assert!(code.secret.door() == door, "{text}");
        assert_eq!(text.parse(), Ok(code));
    }
    for Refused { text, says } in all.refused {
        let why = text.parse::<PairingCode>().unwrap_err();
        assert_eq!(why.to_string(), says);
    }
}

#[test]
fn pairing_digits() {
    let all = vectors().digits;
    assert!(!all.is_empty());
    for vector in all {
        let key = |der: Hex<91>| PublicKey::from_der(&der.0).unwrap();
        let shown = digits(
            &key(vector.mac),
            &key(vector.connection),
            vector.answer.map(key).as_ref(),
            &PairingSecret::new(vector.secret.0),
        );
        assert_eq!(shown, vector.digits);
    }
}

#[test]
fn answers() {
    let all = vectors().answers;
    assert!(!all.is_empty());
    for vector in all {
        let message = Answered {
            mac: &KeyHash::new(vector.mac.0),
            factory: &vector.factory,
            approval: vector.approval.parse().unwrap(),
            answer: match vector.answer.as_str() {
                "once" => Answer::Once,
                "deny" => Answer::Deny,
                other => panic!("no answer: {other}"),
            },
            shown: &vector.shown,
            request: RequestId::parse(&vector.request_id).unwrap(),
        }
        .message()
        .unwrap();
        let pairs = vector.message.as_bytes().chunks(2);
        let wanted: Vec<u8> = pairs
            .map(|pair| {
                let pair = str::from_utf8(pair).expect("hex");
                u8::from_str_radix(pair, 16).expect("hex")
            })
            .collect();
        assert_eq!(message, wanted);
    }
}
