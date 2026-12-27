//! The two ends of a channel with each other, and with ends that aren't
//! what they should be: every refusal of docs/spec-relay.md §11.1's row
//! "`forge-phone`, TLS". The other ends are rustls's own, set to do what
//! forge-phone never does.

mod other_end;

use forge_phone::keys::{KeyHash, MacKey, PublicKey, SignError, Signs};
use forge_phone::relay::PIECE;
use forge_phone::{Channel, Error, LINE, Peer, WAITING};
use forge_testkit::random;
use other_end::{Alpn, OtherEnd, Shows};
use rustls::HandshakeKind;
use std::sync::Arc;

fn key() -> MacKey {
    MacKey::generate().expect("a key")
}

/// A phone and its Mac, paired.
struct Pair {
    mac: MacKey,
    phone: MacKey,
}

impl Pair {
    fn new() -> Self {
        Self {
            mac: key(),
            phone: key(),
        }
    }

    fn phones_end(&self) -> Channel {
        phone(self.mac.public_key().hash(), &self.phone)
    }

    fn macs_end(&self) -> Channel {
        mac(&self.mac, Peer::Paired(self.phone.public_key()))
    }

    /// Both ends once they're open.
    fn open(&self) -> (Channel, Channel) {
        let (mut phone, mut mac) = (self.phones_end(), self.macs_end());
        assert_eq!(talk(&mut phone, &mut mac), (Ok(()), Ok(())));
        assert!(phone.is_open() && mac.is_open());
        (phone, mac)
    }
}

fn phone(mac: KeyHash, key: &MacKey) -> Channel {
    Channel::phone(mac, Arc::new(key.clone())).expect("a phone's end")
}

fn mac(key: &MacKey, peer: Peer) -> Channel {
    Channel::mac(key, peer).expect("a Mac's end")
}

/// Hand each end what the other sends until neither has more. What each
/// said the first time it refused.
fn talk(phone: &mut Channel, mac: &mut Channel) -> (Result<(), Error>, Result<(), Error>) {
    let mut said = (Ok(()), Ok(()));
    loop {
        let mut quiet = true;
        while let Some(bytes) = phone.to_send() {
            quiet = false;
            said.1 = said.1.and_then(|()| mac.received(&bytes));
        }
        while let Some(bytes) = mac.to_send() {
            quiet = false;
            said.0 = said.0.and_then(|()| phone.received(&bytes));
        }
        if quiet {
            return said;
        }
    }
}

/// It refused for this, as rustls has it: not for something else that's
/// wrong too.
fn failed(said: &Result<(), Error>, why: &str) {
    match said {
        Err(Error::Handshake(words)) => assert!(words.contains(why), "{words}"),
        said => panic!("{said:?}, not {why}"),
    }
}

/// It let nobody in: it isn't open and names no peer.
fn refused(end: &mut Channel) {
    assert!(end.peer().is_none());
    ended(end);
}

/// It gives no line and takes none.
fn ended(end: &mut Channel) {
    assert!(!end.is_open());
    end.next_line().expect_err("a line of an end it refused");
    end.send_line("{}")
        .expect_err("a line for an end it refused");
}

#[test]
fn a_phone_and_its_mac_exchange_lines() {
    let pair = Pair::new();
    let (mut phone, mut mac) = pair.open();
    assert_eq!(phone.peer(), Some(pair.mac.public_key()));
    assert_eq!(mac.peer(), Some(pair.phone.public_key()));

    phone.send_line(r#"{"id":1}"#).unwrap();
    phone.send_line("").unwrap();
    phone.send_line("caf\u{e9}").unwrap();
    mac.send_line(r#"{"id":1,"result":{}}"#).unwrap();
    assert_eq!(talk(&mut phone, &mut mac), (Ok(()), Ok(())));
    for line in [r#"{"id":1}"#, "", "caf\u{e9}"] {
        assert_eq!(mac.next_line(), Ok(Some(line.to_string())));
    }
    assert_eq!(mac.next_line(), Ok(None));
    let answer = phone.next_line().unwrap();
    assert_eq!(answer.as_deref(), Some(r#"{"id":1,"result":{}}"#));
}

#[test]
fn the_longest_line_goes_through_in_pieces_and_a_longer_one_is_refused() {
    let (mut phone, mut mac) = Pair::new().open();
    let longest = "x".repeat(LINE);
    mac.send_line(&longest).unwrap();
    let mut pieces = 0;
    while let Some(piece) = mac.to_send() {
        assert!(piece.len() <= PIECE);
        phone.received(&piece).unwrap();
        pieces += 1;
    }
    assert_eq!(pieces, LINE.div_ceil(PIECE) + 1);
    assert_eq!(phone.next_line(), Ok(Some(longest)));

    // Not sent by this end, which goes on.
    let longer = "x".repeat(LINE + 1);
    assert_eq!(phone.send_line(&longer), Err(Error::LineTooLong));
    phone.send_line("shorter").unwrap();
    assert_eq!(talk(&mut phone, &mut mac), (Ok(()), Ok(())));
    assert_eq!(mac.next_line(), Ok(Some("shorter".to_string())));
}

/// An end that sends slower than it's given lines keeps [`WAITING`] bytes
/// and no more. The line that's refused isn't sent in part.
#[test]
fn refuses_a_line_while_too_much_waits_to_be_sent() {
    for length in [LINE, 16_384, 100] {
        let line = "x".repeat(length);
        let (mut phone, mut mac) = Pair::new().open();
        let mut taken = 0;
        let refused = loop {
            match mac.send_line(&line) {
                Ok(()) => taken += 1,
                Err(why) => break why,
            }
        };
        assert_eq!(refused, Error::Full);
        assert!(mac.is_open());

        let pieces: Vec<_> = std::iter::from_fn(|| mac.to_send()).collect();
        let waited: usize = pieces.iter().map(Vec::len).sum();
        assert!(waited <= WAITING, "{waited} bytes waited");
        let one_more = waited + waited / taken;
        assert!(one_more > WAITING, "{waited} bytes and no room");
        // Once they're sent there's room again.
        mac.send_line("last").unwrap();
        for piece in pieces {
            phone.received(&piece).unwrap();
        }
        assert_eq!(talk(&mut phone, &mut mac), (Ok(()), Ok(())));
        for _ in 0..taken {
            let heard = phone.next_line();
            assert!(heard == Ok(Some(line.clone())), "it got another line");
        }
        assert_eq!(phone.next_line(), Ok(Some("last".to_string())));
    }
}

#[test]
fn refuses_a_longer_line_from_the_other_end() {
    let pair = Pair::new();
    let mut mac = pair.macs_end();
    let mut other = OtherEnd::phone(&Shows::key(&pair.phone));
    assert_eq!(other.talk(&mut mac), Ok(()));
    other.send(&vec![b'x'; LINE + 1]);
    assert_eq!(other.talk(&mut mac), Err(Error::LineTooLong));
    ended(&mut mac);
}

#[test]
fn refuses_a_line_that_is_no_text() {
    let pair = Pair::new();
    let mut mac = pair.macs_end();
    let mut other = OtherEnd::phone(&Shows::key(&pair.phone));
    assert_eq!(other.talk(&mut mac), Ok(()));
    assert_eq!(mac.send_line("two\nlines"), Err(Error::NotText));
    other.send(b"\xff\xfe\n{}\n");
    assert_eq!(other.talk(&mut mac), Ok(()));
    assert_eq!(mac.next_line(), Err(Error::NotText));
    ended(&mut mac);
}

#[test]
fn a_phone_refuses_a_mac_with_another_key() {
    let pair = Pair::new();
    let mut other = mac(&key(), Peer::Paired(pair.phone.public_key()));
    let mut phone = pair.phones_end();
    let (said, heard) = talk(&mut phone, &mut other);
    assert_eq!(said, Err(Error::WrongKey));
    failed(&heard, "AccessDenied");
    refused(&mut phone);
    refused(&mut other);
}

#[test]
fn a_mac_refuses_a_phone_with_another_key() {
    let pair = Pair::new();
    let mut other = phone(pair.mac.public_key().hash(), &key());
    let mut mac = pair.macs_end();
    let (heard, said) = talk(&mut other, &mut mac);
    assert_eq!(said, Err(Error::WrongKey));
    failed(&heard, "AccessDenied");
    refused(&mut mac);
}

/// It shows the right key, which anyone may know, and has another.
#[test]
fn refuses_a_key_the_other_end_only_knows() {
    let pair = Pair::new();
    let mut mac = pair.macs_end();
    let claims = Shows::other(&pair.phone.public_key(), &key());
    let said = OtherEnd::phone(&claims).talk(&mut mac);
    failed(&said, "BadSignature");
    refused(&mut mac);

    let mut phone = pair.phones_end();
    let claims = Shows::other(&pair.mac.public_key(), &key());
    let said = OtherEnd::mac(&claims).talk(&mut phone);
    failed(&said, "BadSignature");
    refused(&mut phone);
}

#[test]
fn a_mac_refuses_a_phone_with_no_key() {
    let pair = Pair::new();
    for peer in [Peer::Paired(pair.phone.public_key()), Peer::Pairing] {
        let mut mac = mac(&pair.mac, peer);
        let said = OtherEnd::phone(&Shows::Nothing).talk(&mut mac);
        failed(&said, "no certificates");
        refused(&mut mac);
    }
}

#[test]
fn the_pairing_door_takes_any_p256_key_and_says_which() {
    let (mac_key, phone_key) = (key(), key());
    let mut mac = mac(&mac_key, Peer::Pairing);
    let mut phone = phone(mac_key.public_key().hash(), &phone_key);
    assert_eq!(mac.peer(), None);
    assert_eq!(talk(&mut phone, &mut mac), (Ok(()), Ok(())));
    assert_eq!(mac.peer(), Some(phone_key.public_key()));
}

#[test]
fn the_pairing_door_refuses_another_kind_of_key() {
    let mut mac = mac(&key(), Peer::Pairing);
    let said = OtherEnd::phone(&Shows::p384()).talk(&mut mac);
    assert_eq!(said, Err(Error::WrongKey));
    refused(&mut mac);
}

#[test]
fn refuses_tls_1_2() {
    let pair = Pair::new();
    let mut mac = pair.macs_end();
    let said = OtherEnd::phone(&Shows::key(&pair.phone).with_tls12()).talk(&mut mac);
    // rustls's word for a version that's turned off. The Mac's own check, if
    // it ever got there, would say `Tls12NotOffered`.
    failed(&said, "Tls12NotOfferedOrEnabled");
    refused(&mut mac);

    let mut phone = pair.phones_end();
    let said = OtherEnd::mac(&Shows::key(&pair.mac).with_tls12()).talk(&mut phone);
    // Such a Mac hangs up, as the phone offers nothing it knows. One that
    // answers all the same is refused by the phone.
    failed(&said, "ProtocolVersion");
    refused(&mut phone);
    let mut phone = pair.phones_end();
    let hello = [
        &b"\x16\x03\x03\x00\x2a\x02\x00\x00\x26\x03\x03"[..],
        &[7; 32],
        b"\x00\xc0\x2b\x00",
    ];
    failed(&phone.received(&hello.concat()), "TlsVersionIsDisabled");
    refused(&mut phone);
}

#[test]
fn refuses_a_certificate_in_place_of_a_raw_key() {
    let pair = Pair::new();
    let mut mac = pair.macs_end();
    let said = OtherEnd::phone(&Shows::certificate(&pair.phone)).talk(&mut mac);
    failed(&said, "IncorrectCertificateTypeExtension");
    refused(&mut mac);

    let mut phone = pair.phones_end();
    let said = OtherEnd::mac(&Shows::certificate(&pair.mac)).talk(&mut phone);
    // The Mac with a certificate hangs up: the phone asks for a raw key only.
    failed(&said, "HandshakeFailure");
    refused(&mut phone);
}

/// It says it's a raw key, and it's a certificate with the right key in it.
#[test]
fn refuses_a_certificate_that_says_it_is_a_raw_key() {
    let pair = Pair::new();
    for peer in [Peer::Paired(pair.phone.public_key()), Peer::Pairing] {
        let mut mac = mac(&pair.mac, peer);
        let said = OtherEnd::phone(&Shows::wrapped(&pair.phone)).talk(&mut mac);
        assert_eq!(said, Err(Error::WrongKey));
        refused(&mut mac);
    }
    let mut phone = pair.phones_end();
    let said = OtherEnd::mac(&Shows::wrapped(&pair.mac)).talk(&mut phone);
    assert_eq!(said, Err(Error::WrongKey));
    refused(&mut phone);
}

#[test]
fn refuses_an_end_that_speaks_another_protocol_or_names_none() {
    let pair = Pair::new();
    for (alpn, to_a_phone, to_a_mac) in [
        (Alpn::Other, "any known protocol", "NoApplicationProtocol"),
        (Alpn::None, "speaks another way", "speaks another way"),
    ] {
        let mut mac = pair.macs_end();
        let said = OtherEnd::phone(&Shows::key(&pair.phone).with_alpn(alpn)).talk(&mut mac);
        failed(&said, to_a_phone);
        refused(&mut mac);

        let mut phone = pair.phones_end();
        let said = OtherEnd::mac(&Shows::key(&pair.mac).with_alpn(alpn)).talk(&mut phone);
        failed(&said, to_a_mac);
        refused(&mut phone);
    }
}

/// A phone that would resume: the Mac gives it nothing to resume with, and
/// a ticket of another server's is worth nothing here.
#[test]
fn a_mac_resumes_no_session() {
    let pair = Pair::new();
    let mut asks = OtherEnd::phone(&Shows::key(&pair.phone));
    let mut gives = OtherEnd::mac(&Shows::key(&pair.mac));
    asks.talk_to(&mut gives);
    assert!(asks.tickets() > 0, "there's nothing to resume with");
    (asks, gives) = (asks.again(), gives.again());
    asks.talk_to(&mut gives);
    assert_eq!(asks.kind(), Some(HandshakeKind::Resumed), "it does resume");

    for _ in 0..2 {
        asks = asks.again();
        let mut mac = pair.macs_end();
        assert_eq!(asks.talk(&mut mac), Ok(()));
        assert_eq!(asks.kind(), Some(HandshakeKind::Full));
        assert_eq!(asks.tickets(), 0);
        assert_eq!(mac.peer(), Some(pair.phone.public_key()));
    }
}

/// A Mac that gives tickets: the phone uses none.
#[test]
fn a_phone_resumes_no_session() {
    let pair = Pair::new();
    let mut gives = OtherEnd::mac(&Shows::key(&pair.mac));
    for _ in 0..2 {
        gives = gives.again();
        let mut phone = pair.phones_end();
        assert_eq!(gives.talk(&mut phone), Ok(()));
        assert_eq!(gives.kind(), Some(HandshakeKind::Full));
        assert!(phone.is_open());
    }
}

#[test]
fn the_keys_are_agreed_so_that_a_recording_stays_closed() {
    let pair = Pair::new();
    let mut other = OtherEnd::phone(&Shows::key(&pair.phone));
    assert_eq!(other.talk(&mut pair.macs_end()), Ok(()));
    assert_eq!(other.group(), Some(rustls::NamedGroup::X25519MLKEM768));
}

/// What a relay can read of a phone's first bytes.
#[test]
fn a_phones_hello_names_nobody() {
    let pair = Pair::new();
    let hello = pair.phones_end().to_send().unwrap();
    let says = |what: &[u8]| hello.windows(what.len()).any(|part| part == what);
    assert!(says(b"forge-phone/1"), "it isn't the hello");
    assert!(!says(b"phone.forge.invalid"));
    for key in [&pair.phone, &pair.mac] {
        assert!(!says(&key.public_key().as_der()[27..]));
        assert!(!says(key.public_key().hash().as_bytes()));
    }
}

#[test]
fn refuses_a_line_before_the_handshake() {
    let pair = Pair::new();
    let mut phone = pair.phones_end();
    assert_eq!(phone.send_line("early"), Err(Error::NotOpen));

    // As a record of TLS that says it holds a line, and as the line itself.
    for (early, why) in [
        (
            &b"\x17\x03\x03\x00\x03{}\n"[..],
            "got ApplicationData when expecting Handshake",
        ),
        (b"{}\n{}\n{}\n", "InvalidContentType"),
    ] {
        for mut end in [pair.phones_end(), pair.macs_end()] {
            let said = end.received(early);
            failed(&said, why);
            refused(&mut end);
        }
    }
}

#[test]
fn an_end_that_closes_is_told_from_a_stream_that_was_cut() {
    let (mut phone, mut mac) = Pair::new().open();
    phone.send_line("first").unwrap();
    phone.send_line("last").unwrap();
    let lines = phone.to_send().unwrap();
    phone.close();
    assert_eq!(phone.send_line("later"), Err(Error::Closed));
    let end = phone.to_send().unwrap();
    assert_eq!(phone.to_send(), None);

    // All but the last byte: the second line isn't there, nor an end.
    mac.received(&lines[..lines.len() - 1]).unwrap();
    assert_eq!(mac.next_line(), Ok(Some("first".to_string())));
    assert_eq!(mac.next_line(), Ok(None));

    mac.received(&lines[lines.len() - 1..]).unwrap();
    mac.received(&end).unwrap();
    assert_eq!(mac.next_line(), Ok(Some("last".to_string())));
    assert_eq!(mac.next_line(), Err(Error::Closed));
    assert_eq!(mac.send_line("later"), Err(Error::Closed));
    // What comes after an end is nobody's.
    mac.received(b"more").unwrap();
    assert_eq!(mac.next_line(), Err(Error::Closed));
}

/// What a relay could do to the bytes it passes.
#[test]
fn refuses_bytes_that_were_changed_repeated_or_left_out() {
    let sent = || {
        let (mut phone, mac) = Pair::new().open();
        let mut line = |line| {
            phone.send_line(line).unwrap();
            phone.to_send().unwrap()
        };
        (line("one"), line("two"), mac)
    };
    let (mut one, _, mut mac) = sent();
    *one.last_mut().unwrap() ^= 1;
    failed(&mac.received(&one), "decrypt");
    ended(&mut mac);

    let (one, _, mut mac) = sent();
    mac.received(&one).unwrap();
    failed(&mac.received(&one), "decrypt");
    ended(&mut mac);

    let (_, two, mut mac) = sent();
    failed(&mac.received(&two), "decrypt");
    ended(&mut mac);
}

#[test]
fn whatever_comes_nothing_panics() {
    let pair = Pair::new();
    let mut number = random::numbers(25);
    let hello = pair.phones_end().to_send().unwrap();
    for _ in 0..300 {
        let mut bytes = hello.clone();
        for _ in 0..=number(4) {
            let at = number(bytes.len());
            match number(3) {
                0 => bytes.truncate(at.max(1)),
                1 => bytes.insert(at, 0),
                _ => bytes[at] = u8::try_from(number(256)).unwrap(),
            }
        }
        let mut mac = pair.macs_end();
        // Whether it's refused is TLS's: some of these are fine hellos.
        let _ = mac.received(&bytes);
        assert!(!mac.is_open());
    }
}

/// A phone whose Secure Enclave says no.
#[derive(Debug)]
struct Locked(PublicKey);

impl Signs for Locked {
    fn public_key(&self) -> PublicKey {
        self.0
    }

    fn sign(&self, _message: &[u8]) -> Result<Vec<u8>, SignError> {
        Err(SignError)
    }
}

#[test]
fn a_phone_that_cannot_sign_says_so_and_is_not_let_in() {
    let pair = Pair::new();
    let locked = Arc::new(Locked(pair.phone.public_key()));
    let mut phone = Channel::phone(pair.mac.public_key().hash(), locked).unwrap();
    let mut mac = pair.macs_end();
    let (said, _) = talk(&mut phone, &mut mac);
    assert_eq!(said, Err(Error::Signing));
    refused(&mut phone);
    assert!(!mac.is_open());
}
