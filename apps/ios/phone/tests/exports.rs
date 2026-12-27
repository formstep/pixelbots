//! What Swift calls: the exports against a Mac's end, against the vectors
//! the package's own tests read, and with values that aren't right.

use forge_phone::keys::{MacKey, Signs};
use forge_phone::{Channel, Peer};
use forge_phone_swift::{
    CloseReason, PairingCode, PhoneAnswer, PhoneChannel, PhoneError, PhoneSigner, RelayRefusal,
    answer_message, close_reason, pairing_digits, parse_pairing_code, relay_refusal, relay_wire,
};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

/// A phone's key as the app gives it. One that's gone doesn't sign.
struct Key {
    key: MacKey,
    is_gone: bool,
}

impl PhoneSigner for Key {
    fn public_key(&self) -> Vec<u8> {
        self.key.public_key().as_der().to_vec()
    }

    fn sign(&self, message: Vec<u8>) -> Result<Vec<u8>, PhoneError> {
        if self.is_gone {
            return Err(PhoneError::NotOpen);
        }
        self.key.sign(&message).map_err(|_gone| PhoneError::Signing)
    }
}

/// A phone's channel and its Mac's, which expects another phone's key if
/// `known` isn't the phone's.
fn ends(mac_hash: &[u8], mac: &MacKey, known: &MacKey, key: Key) -> (PhoneChannel, Channel) {
    let phone = PhoneChannel::new(mac_hash, Arc::new(key)).expect("a channel");
    let mac = Channel::mac(mac, Peer::Paired(known.public_key())).expect("a channel");
    (phone, mac)
}

fn key() -> MacKey {
    MacKey::generate().expect("a key")
}

fn at_hand(key: &MacKey) -> Key {
    Key {
        key: key.clone(),
        is_gone: false,
    }
}

/// Pass bytes until neither has more: what the phone said first.
fn talk(phone: &PhoneChannel, mac: &mut Channel) -> Result<(), PhoneError> {
    let mut said = Ok(());
    loop {
        let mut quiet = true;
        while let Some(bytes) = phone.to_send() {
            quiet = false;
            // What the Mac thinks, its own calls say.
            let _ = mac.received(&bytes);
        }
        while let Some(bytes) = mac.to_send() {
            quiet = false;
            said = said.and_then(|()| phone.received(&bytes));
        }
        if quiet {
            return said;
        }
    }
}

#[test]
fn a_phone_and_its_mac_exchange_lines() {
    let (mac_key, phone_key) = (key(), key());
    let hash = *mac_key.public_key().hash().as_bytes();
    let (phone, mut mac) = ends(&hash, &mac_key, &phone_key, at_hand(&phone_key));
    assert!(!phone.is_open());
    assert_eq!(phone.mac_key(), None);
    assert_eq!(phone.send_line("early"), Err(PhoneError::NotOpen));

    talk(&phone, &mut mac).unwrap();
    assert!(phone.is_open());
    let shown = phone.mac_key().unwrap();
    assert_eq!(shown, mac_key.public_key().as_der());
    phone.send_line("hello").unwrap();
    mac.send_line("good morning").unwrap();
    talk(&phone, &mut mac).unwrap();
    assert_eq!(mac.next_line(), Ok(Some("hello".into())));
    assert_eq!(phone.next_line(), Ok(Some("good morning".into())));
    assert_eq!(phone.next_line(), Ok(None));
    assert_eq!(phone.send_line("two\nlines"), Err(PhoneError::NotText));
    let long = "x".repeat(forge_phone::LINE + 1);
    assert_eq!(phone.send_line(&long), Err(PhoneError::LineTooLong));
    let longest = "x".repeat(forge_phone::LINE);
    let sent = [(); 3].map(|()| phone.send_line(&longest));
    assert_eq!(sent, [Ok(()), Ok(()), Err(PhoneError::Full)]);
    talk(&phone, &mut mac).unwrap();
    let heard = std::iter::from_fn(|| mac.next_line().unwrap());
    assert_eq!(heard.count(), 2);

    mac.close();
    talk(&phone, &mut mac).unwrap();
    assert_eq!(phone.next_line(), Err(PhoneError::Closed));

    phone.close();
    talk(&phone, &mut mac).unwrap();
    assert_eq!(mac.next_line(), Err(forge_phone::Error::Closed));
}

#[test]
fn a_phone_refuses_another_mac_and_a_mac_another_phone() {
    let (mac_key, phone_key) = (key(), key());
    let other = *key().public_key().hash().as_bytes();
    let (phone, mut mac) = ends(&other, &mac_key, &phone_key, at_hand(&phone_key));
    assert_eq!(talk(&phone, &mut mac), Err(PhoneError::WrongKey));

    let hash = *mac_key.public_key().hash().as_bytes();
    let (phone, mut mac) = ends(&hash, &mac_key, &key(), at_hand(&phone_key));
    let Err(PhoneError::Handshake(_)) = talk(&phone, &mut mac) else {
        panic!("the Mac let another phone in");
    };
    assert_eq!(mac.next_line(), Err(forge_phone::Error::WrongKey));
}

/// Whatever the signer throws.
#[test]
fn a_key_that_does_not_sign_ends_it() {
    let (mac_key, phone_key) = (key(), key());
    let hash = *mac_key.public_key().hash().as_bytes();
    let gone = Key {
        is_gone: true,
        ..at_hand(&phone_key)
    };
    let (phone, mut mac) = ends(&hash, &mac_key, &phone_key, gone);
    assert_eq!(talk(&phone, &mut mac), Err(PhoneError::Signing));
    assert!(!mac.is_open());
}

fn vectors(of: &str) -> Vec<Value> {
    let all = include_str!("../../../../crates/forge-phone/tests/vectors.json");
    let mut all: Value = serde_json::from_str(all).expect("the vectors");
    let Value::Array(all) = all[of].take() else {
        panic!("no {of}");
    };
    assert!(!all.is_empty());
    all
}

fn text(vector: &Value, of: &str) -> String {
    vector[of].as_str().expect("a text").to_string()
}

fn hex(vector: &Value, of: &str) -> Vec<u8> {
    let text = text(vector, of);
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| {
            let pair = std::str::from_utf8(pair).expect("hex");
            u8::from_str_radix(pair, 16).expect("hex")
        })
        .collect()
}

#[test]
fn the_vectors_come_out_the_same() {
    for code in vectors("codes") {
        let wanted = PairingCode {
            relay: text(&code, "relay"),
            place: hex(&code, "place"),
            mac: hex(&code, "mac"),
            secret: hex(&code, "secret"),
            door: hex(&code, "door"),
        };
        assert_eq!(parse_pairing_code(&text(&code, "text")), Ok(wanted));
    }
    for code in vectors("refused") {
        let refused = parse_pairing_code(&text(&code, "text"));
        assert_eq!(refused, Err(PhoneError::BadCode(text(&code, "says"))));
    }
    for pairing in vectors("digits") {
        let answer = pairing["answer"].is_string();
        let shown = pairing_digits(
            &hex(&pairing, "mac"),
            &hex(&pairing, "connection"),
            answer.then(|| hex(&pairing, "answer")),
            &hex(&pairing, "secret"),
        );
        assert_eq!(shown, Ok(text(&pairing, "digits")));
    }
    for signed in vectors("answers") {
        let message = answer_message(
            &hex(&signed, "mac"),
            &text(&signed, "factory"),
            text(&signed, "approval").parse().unwrap(),
            match text(&signed, "answer").as_str() {
                "once" => PhoneAnswer::Once,
                _ => PhoneAnswer::Deny,
            },
            &hex(&signed, "shown"),
            &text(&signed, "request_id"),
        );
        assert_eq!(message, Ok(hex(&signed, "message")));
    }
}

#[test]
fn a_pairing_code_says_nothing_of_its_secret_in_a_log() {
    let code = PairingCode {
        relay: "a.bc".into(),
        place: vec![1],
        mac: vec![2],
        secret: vec![3],
        door: vec![4],
    };
    let shown = r#"PairingCode { relay: "a.bc", place: [1], mac: [2], .. }"#;
    assert_eq!(format!("{code:?}"), shown);
}

#[test]
fn refuses_values_that_are_not_what_they_should_be() {
    const UUID: &str = "0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e77";
    let good = *key().public_key().as_der();
    let (hash, secret) = ([1; 32], [2; 16]);
    let bad = |refused: Result<(), PhoneError>, says: &str| {
        assert_eq!(refused, Err(PhoneError::BadValue(says.into())));
    };
    let signer = || Arc::new(at_hand(&key()));
    let of_mac = "the Mac's key's hash has 32 bytes";
    bad(PhoneChannel::new(&hash[1..], signer()).map(drop), of_mac);

    let no_key = "not a P-256 public key as SubjectPublicKeyInfo in DER";
    let digits = |mac, connection, answer: Option<&[u8]>, secret| {
        pairing_digits(mac, connection, answer.map(<[u8]>::to_vec), secret).map(drop)
    };
    bad(digits(&good[1..], &good, None, &secret), no_key);
    bad(digits(&good, &good[1..], None, &secret), no_key);
    // A bad answer key isn't taken for none.
    bad(digits(&good, &good, Some(&[]), &secret), no_key);
    let of_secret = "a pairing secret has 16 bytes";
    bad(digits(&good, &good, None, &hash), of_secret);

    let answer = |mac: &[u8], factory: &str, shown: &[u8], id: &str| {
        answer_message(mac, factory, 1, PhoneAnswer::Deny, shown, id).map(drop)
    };
    bad(answer(&secret, "acme", &hash, UUID), of_mac);
    bad(
        answer(&hash, "acme", &secret, UUID),
        "the hash of an ask has 32 bytes",
    );
    bad(
        answer(&hash, "acme", &hash, "1"),
        "a request's id is a UUID",
    );
    let long = "a".repeat(65_536);
    let too_long = "a factory's id has at most 65535 bytes";
    bad(answer(&hash, &long, &hash, UUID), too_long);
}

/// A signer whose public key is none is refused before anything is sent.
#[test]
fn refuses_a_signer_without_a_key() {
    struct NoKey;
    impl PhoneSigner for NoKey {
        fn public_key(&self) -> Vec<u8> {
            Vec::new()
        }

        fn sign(&self, _: Vec<u8>) -> Result<Vec<u8>, PhoneError> {
            Err(PhoneError::Signing)
        }
    }
    let refused = PhoneChannel::new(&[1; 32], Arc::new(NoKey)).map(drop);
    assert!(matches!(refused, Err(PhoneError::BadValue(_))));
}

#[test]
fn the_wire_is_the_relays() {
    let wire = relay_wire();
    assert_eq!(wire.phone_path, "/v1/phone");
    assert_eq!(wire.health_path, "/v1/health");
    assert_eq!(wire.place_header, "Forge-Place");
    assert_eq!(wire.door_header, "Forge-Door");
    let times = [wire.ping_every, wire.pong_within, wire.handshake_within];
    assert_eq!(times, [25, 10, 10].map(Duration::from_secs));
    assert_eq!(wire.longest_message, 65_536);

    let codes = [
        1011, 4400, 4403, 4404, 4408, 4409, 4410, 4413, 4429, 1000, 1006,
    ];
    let reasons = [
        Some(CloseReason::Relay),
        Some(CloseReason::BadFrame),
        Some(CloseReason::Door),
        Some(CloseReason::NoMac),
        Some(CloseReason::Closed),
        Some(CloseReason::Replaced),
        Some(CloseReason::Again),
        Some(CloseReason::TooLarge),
        Some(CloseReason::TooMany),
        None,
        None,
    ];
    assert_eq!(codes.map(close_reason), reasons);
    let refusals = [
        Some(RelayRefusal::BadRequest),
        Some(RelayRefusal::Pass),
        Some(RelayRefusal::NotFound),
        Some(RelayRefusal::Upgrade),
        Some(RelayRefusal::SlowDown),
        Some(RelayRefusal::Relay),
        None,
    ];
    let statuses = [400, 401, 404, 426, 429, 500, 502];
    assert_eq!(statuses.map(relay_refusal), refusals);
}
