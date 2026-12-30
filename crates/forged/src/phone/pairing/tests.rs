//! Every key and secret here is made for its test, the paired phones are in
//! a temporary folder, and the time is a number: no test waits.

use super::*;
use forge_phone::keys::{MacKey, Signs as _};
use forge_proto::{Notification, encode, method};
use serde_json::{Value, json};
use tempfile::TempDir;

const SECRET: [u8; 16] = [7; 16];
/// The door the next phone gets.
const NEW_DOOR: Id = Hex([0xd0; 16]);
const USED_UP: &str = "this pairing code is used up or wrong; make a new one with forge phone pair";
const REFUSED: &str = "pairing was refused on the Mac";

fn key() -> PublicKey {
    MacKey::generate().unwrap().public_key()
}

/// `seconds` after the pairing was started.
fn at(seconds: i64) -> Timestamp {
    let start: Timestamp = "2026-12-24T10:20:00Z".parse().unwrap();
    start + SignedDuration::from_secs(seconds)
}

fn relay() -> RelayAddress {
    "relay.example".parse().unwrap()
}

fn door() -> Id {
    PairingSecret::new(SECRET).door()
}

struct Mac {
    dir: TempDir,
    paired: Paired,
    pairing: Pairing,
    /// Of the pairing that was started last.
    id: AttemptId,
    key: PublicKey,
}

impl Mac {
    /// One with `count` paired phones, numbered from 1, by the doors 1 to
    /// `count`.
    fn with_phones(count: u8) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut paired = Paired::open(dir.path()).unwrap();
        for door in 1..=count {
            let phone = NewPhone {
                name: Name::claimed("iPad"),
                key: key(),
                answer_key: None,
                door: Hex([door; 16]),
            };
            paired.add(&relay(), phone, at(-60)).unwrap();
        }
        Self {
            dir,
            paired,
            pairing: Pairing::default(),
            id: AttemptId::generate().unwrap(),
            key: key(),
        }
    }

    fn start(&mut self, secret: [u8; 16], seconds: i64) -> Result<(), NotStarted> {
        self.start_at(&relay(), secret, seconds)
    }

    fn start_at(
        &mut self,
        relay: &RelayAddress,
        secret: [u8; 16],
        seconds: i64,
    ) -> Result<(), NotStarted> {
        let (id, secret) = (AttemptId::generate().unwrap(), PairingSecret::new(secret));
        let relay = relay.clone();
        self.pairing
            .start(id, secret, self.key, relay, &self.paired, at(seconds))?;
        self.id = id;
        Ok(())
    }

    /// With a pairing open since 0.
    fn pairing(count: u8) -> Self {
        let mut mac = Self::with_phones(count);
        mac.start(SECRET, 0).unwrap();
        mac
    }

    /// With a phone on channel 1 that asks since second 10.
    fn asking(count: u8) -> (Self, Phone) {
        let mut mac = Self::pairing(count);
        let phone = Phone::new();
        assert_eq!(mac.opened(1, door(), 10), Some(Who::Pairing));
        let step = mac.line(1, &phone.hello(), &phone, 10);
        assert!(step.answer.is_none() && step.over.is_none(), "{step:?}");
        assert!(mac.asks().is_some());
        (mac, phone)
    }

    /// With a pairing that was started again at second 11 and whose phone
    /// asks since second 12; and the id of the one before, whose phone asked
    /// too.
    fn asking_again() -> (Self, AttemptId) {
        let (mut mac, _) = Self::asking(1);
        let before = mac.id;
        mac.pairing.stop(before).unwrap().unwrap();
        mac.start([8; 16], 11).unwrap();
        let phone = Phone::new();
        let mut params = phone.params();
        params["pair"]["secret"] = json!(Hex([8; 16]).to_string());
        let door = PairingSecret::new([8; 16]).door();
        mac.opened(2, door, 12).unwrap();
        nothing(&mac.line(2, &said(params), &phone, 12));
        assert!(mac.asks().is_some());
        (mac, before)
    }

    /// Nobody was paired, and the phone that asks still does: your `y` to
    /// its own pairing pairs it.
    fn still_asks(mut self) {
        assert_eq!(self.numbers(), [1]);
        assert!(self.asks().is_some());
        self.yes(13).answer.unwrap().said.unwrap();
        assert_eq!(self.numbers(), [1, 2]);
    }

    /// The phone that asks in the pairing started last.
    fn asks(&self) -> Option<&Asks> {
        self.pairing.asks(self.id).ok().flatten()
    }

    /// With that phone paired at second 20, its answer on the way.
    fn paired(count: u8) -> (Self, u32) {
        let (mut mac, _) = Self::asking(count);
        let step = mac.yes(20);
        let number = step.answer.unwrap().said.unwrap().number;
        assert_eq!(number, u32::from(count) + 1);
        (mac, number)
    }

    fn opened(&mut self, ch: u32, door: Id, seconds: i64) -> Option<Who<'_>> {
        self.pairing.opened(ch, door, &self.paired, at(seconds))
    }

    fn line(&mut self, ch: u32, line: &str, phone: &Phone, seconds: i64) -> Step {
        self.pairing.line(ch, line, phone.key, at(seconds))
    }

    /// To the pairing started last. Nothing, if that one is over.
    fn yes(&mut self, seconds: i64) -> Step {
        self.yes_to(self.id, seconds).unwrap_or_default()
    }

    fn yes_to(&mut self, id: AttemptId, seconds: i64) -> Result<Step, NotOpen> {
        self.pairing.yes(id, NEW_DOOR, at(seconds), |relay, new| {
            self.paired.add(relay, new, at(seconds))
        })
    }

    /// As [`Self::yes`].
    fn no(&mut self, seconds: i64) -> Step {
        let said = self.pairing.no(self.id, at(seconds));
        said.unwrap_or_default()
    }

    fn remove(&mut self, number: u32, seconds: i64) -> Step {
        self.paired.remove(number).unwrap();
        self.pairing.removed(number, &self.paired, at(seconds))
    }

    fn doors(&self) -> Vec<Id> {
        self.pairing.doors(&self.paired)
    }

    fn numbers(&self) -> Vec<u32> {
        self.paired.phones().iter().map(|p| p.number).collect()
    }
}

/// A phone that wants in.
struct Phone {
    key: PublicKey,
    answer_key: PublicKey,
}

impl Phone {
    fn new() -> Self {
        Self {
            key: key(),
            answer_key: key(),
        }
    }

    /// The params of a right hello.
    fn params(&self) -> Value {
        json!({
            "client": "forge-ios/test",
            "phone": 1,
            "pair": {
                "secret": Hex(SECRET).to_string(),
                "name": "iPhone 15",
                "answer_key": String::from(Key(self.answer_key)),
            },
        })
    }

    fn hello(&self) -> String {
        said(self.params())
    }
}

fn said(params: Value) -> String {
    encode(&Request::new(5, method::HELLO, params))
}

/// What `step` answers with, which has to be a refusal on channel 1.
fn refusal(step: Step) -> (Option<u64>, RpcError) {
    let answer = step.answer.expect("an answer");
    assert_eq!(answer.ch, 1);
    (answer.id, answer.said.unwrap_err())
}

/// `error` as a phone's fixture has it, field for field.
fn is_recorded(error: &RpcError, fixture: &str) {
    let recorded: Value = serde_json::from_str(fixture).unwrap();
    assert_eq!(serde_json::to_value(error).unwrap(), recorded);
}

const BAD_CODE: &str =
    include_str!("../../../../forge-proto/tests/phone/v1/error/forbidden-bad_code.json");
const NO: &str =
    include_str!("../../../../forge-proto/tests/phone/v1/error/forbidden-refused.json");
const NOT_CONFIRMED: &str =
    include_str!("../../../../forge-proto/tests/phone/v1/error/forbidden-not_confirmed.json");

fn nothing(step: &Step) {
    assert!(step.answer.is_none() && step.over.is_none(), "{step:?}");
}

#[test]
fn a_phone_is_paired_after_your_yes_and_once_its_back() {
    let (mut mac, phone) = Mac::asking(1);
    let asks = mac.asks().unwrap();
    assert_eq!(asks.name().as_str(), "iPhone 15");
    let secret = PairingSecret::new(SECRET);
    let both_show = digits(&mac.key, &phone.key, Some(&phone.answer_key), &secret);
    assert_eq!(asks.digits(), both_show);
    assert_eq!(mac.numbers(), [1], "not before your yes");

    let step = mac.yes(20);
    assert!(step.over.is_none(), "it isn't back yet");
    let answer = step.answer.unwrap();
    assert_eq!((answer.ch, answer.id), (1, Some(5)));
    let paired = answer.said.unwrap();
    assert_eq!(
        (paired.number, paired.door.as_str()),
        (2, &*NEW_DOOR.to_string())
    );
    let kept = &mac.paired.phones()[1];
    assert_eq!(
        (kept.key.0, kept.answer_key.unwrap().0),
        (phone.key, phone.answer_key)
    );
    // Its own door is open beside the one its answer goes by.
    assert_eq!(mac.doors(), [Hex([1; 16]), NEW_DOOR, door()]);

    nothing(&mac.pairing.closed(1));
    assert_eq!(mac.doors(), [Hex([1; 16]), NEW_DOOR]);
    assert!(matches!(mac.opened(2, NEW_DOOR, 21), Some(Who::Paired(p)) if p.number == 2));
    let step = mac.pairing.came_in(2, at(21));
    assert!(matches!(step.over, Some(Over::Paired(2))));
    assert_eq!(mac.pairing.until(), None);
    mac.start([8; 16], 22).unwrap();
}

#[test]
fn a_phone_without_an_answer_key_is_paired_as_one() {
    let mut mac = Mac::pairing(0);
    let phone = Phone::new();
    let mut params = phone.params();
    params["pair"]
        .as_object_mut()
        .unwrap()
        .remove("answer_key")
        .unwrap();
    mac.opened(1, door(), 1).unwrap();
    nothing(&mac.line(1, &said(params), &phone, 1));
    let secret = PairingSecret::new(SECRET);
    let shown = digits(&mac.key, &phone.key, None, &secret);
    assert_eq!(mac.asks().unwrap().digits(), shown);
    mac.yes(2).answer.unwrap().said.unwrap();
    assert_eq!(mac.paired.phones()[0].answer_key, None);
}

#[test]
fn a_second_pairing_waits_until_the_first_is_stopped() {
    let (paired, _) = Mac::paired(1);
    for mut mac in [Mac::pairing(1), Mac::asking(1).0, paired] {
        let before = mac.doors();
        let refused = mac.start([8; 16], 21);
        let Err(NotStarted::Open(open)) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(open, mac.id);
        assert_eq!(mac.doors(), before);
        mac.pairing.stop(open).unwrap().unwrap();
        mac.start([8; 16], 21).unwrap();
        // The first one's code is worth nothing now.
        assert_eq!(mac.opened(3, door(), 22), None);
        nothing(&mac.yes(22));
    }
}

/// Its door is known to nobody else yet, so it would never leave the list.
#[test]
fn stopping_says_which_phone_didnt_come_back() {
    let (mut mac, number) = Mac::paired(1);
    let over = mac.pairing.stop(mac.id).unwrap();
    assert!(matches!(over, Some(Over::NotBack(it)) if it == number));
    assert_eq!(mac.pairing.stop(mac.id).unwrap_err(), NotOpen);
    let mut mac = Mac::pairing(1);
    let over = mac.pairing.stop(mac.id).unwrap();
    assert!(matches!(over, Some(Over::Ended)));
}

/// Terminal 1 shows the digits of a phone. Terminal 2 starts again, and
/// another phone asks there: what's typed in terminal 1 isn't meant for it.
#[test]
fn a_yes_to_the_pairing_before_pairs_nobody() {
    let (mut mac, before) = Mac::asking_again();
    let refused = mac.yes_to(before, 13).unwrap_err();
    assert_eq!(refused.to_string(), "this pairing is over");
    mac.still_asks();
}

#[test]
fn a_no_to_the_pairing_before_refuses_nobody() {
    let (mut mac, before) = Mac::asking_again();
    assert_eq!(mac.pairing.no(before, at(13)).unwrap_err(), NotOpen);
    mac.still_asks();
}

/// Or terminal 1 would show the other phone's digits, for you to say yes to.
#[test]
fn waiting_on_the_pairing_before_shows_no_other_phone() {
    let (mac, before) = Mac::asking_again();
    assert_eq!(mac.pairing.asks(before).unwrap_err(), NotOpen);
    mac.still_asks();
}

#[test]
fn stopping_the_pairing_before_leaves_the_open_one() {
    let (mut mac, before) = Mac::asking_again();
    assert_eq!(mac.pairing.stop(before).unwrap_err(), NotOpen);
    mac.still_asks();
}

#[test]
fn the_id_of_a_pairing_that_ended_does_nothing() {
    let time_up = || {
        let mut mac = Mac::pairing(1);
        assert!(mac.pairing.tick(at(120)).over.is_some());
        mac
    };
    let left = || {
        let (mut mac, _) = Mac::asking(1);
        assert!(mac.pairing.closed(1).over.is_some());
        mac
    };
    let refused = || {
        let (mut mac, _) = Mac::asking(1);
        refusal(mac.no(12));
        nothing(&mac.pairing.closed(1));
        mac
    };
    let done = || {
        let (mut mac, number) = Mac::paired(0);
        nothing(&mac.pairing.closed(1));
        assert!(mac.pairing.came_in(number, at(21)).over.is_some());
        mac
    };
    let ended: [fn() -> Mac; 4] = [time_up, left, refused, done];
    for mac in ended {
        let mut mac = mac();
        assert_eq!(mac.pairing.asks(mac.id).unwrap_err(), NotOpen);
        assert_eq!(mac.yes_to(mac.id, 22).unwrap_err(), NotOpen);
        assert_eq!(mac.pairing.no(mac.id, at(22)).unwrap_err(), NotOpen);
        assert_eq!(mac.pairing.stop(mac.id).unwrap_err(), NotOpen);
        assert_eq!(mac.numbers(), [1]);
    }
}

#[test]
fn every_id_is_another() {
    let ids: Vec<_> = std::iter::repeat_with(|| AttemptId::generate().unwrap().0)
        .take(8)
        .collect();
    let different: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(different.len(), ids.len());
}

#[test]
fn a_ninth_phone_is_refused_before_a_code_is_made() {
    let mut mac = Mac::with_phones(8);
    let refused = mac.start(SECRET, 0).unwrap_err();
    assert_eq!(refused.to_string(), "8 phones are paired; remove one first");
    assert_eq!(mac.doors().len(), 8);
    assert_eq!(mac.opened(1, door(), 1), None);
    nothing(&mac.remove(3, 2));
    mac.start(SECRET, 3).unwrap();
    let (mac, _) = Mac::paired(7);
    assert_eq!(mac.doors().len(), 9, "as many as a relay opens");
}

/// Before a code is made, and so before the other relay's pass is kept in
/// place of the paired phones' one.
#[test]
fn another_relay_is_refused_before_a_code_is_made() {
    let other = "other.example".parse().unwrap();
    let mut mac = Mac::with_phones(1);
    let refused = mac.start_at(&other, SECRET, 0).unwrap_err();
    assert!(matches!(refused, NotStarted::NoRoom(Refused::OtherRelay)));
    let said = "the paired phones use another relay; remove them first";
    assert_eq!(refused.to_string(), said);
    assert_eq!(mac.doors(), [Hex([1; 16])]);
    assert_eq!(mac.opened(1, door(), 1), None);
    nothing(&mac.remove(1, 2));
    mac.start_at(&other, SECRET, 3).unwrap();
}

/// With no phone paired yet, `Paired::add` would take any relay.
#[test]
fn a_phone_is_kept_with_the_relay_its_pairing_started_with() {
    let other: RelayAddress = "other.example".parse().unwrap();
    let mut mac = Mac::with_phones(0);
    mac.start_at(&other, SECRET, 0).unwrap();
    let phone = Phone::new();
    mac.opened(1, door(), 1).unwrap();
    nothing(&mac.line(1, &phone.hello(), &phone, 1));
    mac.yes(2).answer.unwrap().said.unwrap();
    assert_eq!(mac.paired.relay(), Some(&other));
}

/// Its keys are another phone's, say: it's told, and nobody is paired.
#[test]
fn a_phone_that_cant_be_kept_isnt_paired() {
    let (mut mac, _) = Mac::asking(1);
    let step = mac.pairing.yes(mac.id, Hex([1; 16]), at(20), |relay, new| {
        mac.paired.add(relay, new, at(20))
    });
    let step = step.unwrap();
    assert!(matches!(step.over, Some(Over::NotKept(Refused::Used))));
    let (id, error) = refusal(step);
    assert_eq!((id, error.code), (Some(5), code::INTERNAL));
    assert_eq!(error.data, None);
    assert_eq!(mac.numbers(), [1]);
    assert_eq!(mac.doors(), [Hex([1; 16]), door()], "until it's heard");
    nothing(&mac.yes(21));
    assert_eq!(mac.numbers(), [1]);
}

#[test]
fn a_wrong_secret_ends_the_pairing() {
    let right = Hex(SECRET).to_string();
    for wrong in [
        Hex([8; 16]).to_string(),
        String::new(),
        right[..30].to_string(),
        format!("{right}00"),
    ] {
        let mut mac = Mac::pairing(1);
        let phone = Phone::new();
        let mut params = phone.params();
        params["pair"]["secret"] = json!(wrong);
        mac.opened(1, door(), 1).unwrap();
        let step = mac.line(1, &said(params), &phone, 1);
        assert!(matches!(step.over, Some(Over::TurnedAway)));
        let (id, error) = refusal(step);
        assert_eq!((id, error.code), (Some(5), code::FORBIDDEN));
        assert_eq!(error.message, USED_UP);
        is_recorded(&error, BAD_CODE);
        // No second try: not on this channel, not on another.
        nothing(&mac.line(1, &phone.hello(), &phone, 1));
        assert_eq!(mac.opened(2, door(), 1), None);
        assert!(mac.asks().is_none());
        nothing(&mac.yes(1));
        assert_eq!(mac.numbers(), [1]);
    }
}

/// Whatever the gate refuses, and what isn't even a request.
#[test]
fn any_line_but_the_right_hello_ends_the_pairing() {
    let phone = Phone::new();
    let with = |field: &str, value: Value| {
        let mut params = phone.params();
        params[field] = value;
        said(params)
    };
    let mut no_key = phone.params();
    no_key["pair"]["answer_key"] = json!("bm8ga2V5");
    let read = encode(&Request::new(5, method::CHANNEL_HISTORY, json!({})));
    let unasked = encode(&Notification::new(method::HELLO, phone.params()));
    for (line, id, code) in [
        (read, Some(5), code::HELLO_REQUIRED),
        (with("pair", Value::Null), Some(5), code::FORBIDDEN),
        (with("session", json!("a")), Some(5), code::FORBIDDEN),
        (with("phone", json!(0)), Some(5), code::VERSION_MISMATCH),
        (with("phone", json!(2)), Some(5), code::VERSION_MISMATCH),
        (said(no_key), Some(5), code::INVALID_PARAMS),
        (unasked, None, code::HELLO_REQUIRED),
        ("{}\n".to_string(), None, code::INVALID_REQUEST),
        ("no json\n".to_string(), None, code::PARSE_ERROR),
    ] {
        let mut mac = Mac::pairing(1);
        mac.opened(1, door(), 1).unwrap();
        let step = mac.line(1, &line, &phone, 1);
        assert!(matches!(step.over, Some(Over::TurnedAway)), "{line}");
        let (its, error) = refusal(step);
        assert_eq!((its, error.code), (id, code), "{line}");
        // Whoever has no right hello isn't told how the pairing stands.
        let is_version = code == code::VERSION_MISMATCH;
        assert_eq!(error.data.is_some(), is_version, "{line}");
        nothing(&mac.line(1, &phone.hello(), &phone, 1));
        nothing(&mac.yes(1));
        assert_eq!(mac.numbers(), [1], "{line}");
    }
}

#[test]
fn a_line_after_the_hello_ends_the_pairing_before_your_yes() {
    let phone = Phone::new();
    let ping = encode(&Request::new(6, method::PING, json!({})));
    let second = "a pairing channel can't make calls after its hello";
    for (line, why) in [
        (phone.hello(), Some(second)),
        (ping, Some(second)),
        ("no json\n".to_string(), None),
    ] {
        let (mut mac, phone) = Mac::asking(1);
        let step = mac.line(1, &line, &phone, 11);
        assert!(matches!(step.over, Some(Over::TurnedAway)), "{line}");
        let (_, error) = refusal(step);
        assert!(why.is_none_or(|why| error.message == why), "{error:?}");
        assert_eq!(error.data, None, "{line}");
        nothing(&mac.yes(12));
        assert_eq!(mac.numbers(), [1], "{line}");
    }
}

/// Every open by the pairing door gets `close` from the first hello on, also
/// while the door stays open for the answer.
#[test]
fn nobody_else_comes_in_once_a_hello_was_read() {
    let (mut mac, phone) = Mac::asking(1);
    assert_eq!(mac.opened(2, door(), 11), None);
    nothing(&mac.line(2, &phone.hello(), &phone, 11));
    assert!(mac.asks().is_some(), "the first still asks");
    refusal(mac.no(12));
    assert!(mac.doors().contains(&door()));
    assert_eq!(mac.opened(3, door(), 12), None);

    let (mut mac, _) = Mac::paired(1);
    assert!(mac.doors().contains(&door()));
    assert_eq!(mac.opened(2, door(), 20), None);
}

/// The relay closes the older socket by a door; nothing was said yet.
#[test]
fn before_a_hello_the_newer_channel_takes_the_door() {
    let mut mac = Mac::pairing(1);
    let phone = Phone::new();
    mac.opened(1, door(), 1).unwrap();
    assert_eq!(mac.opened(2, door(), 2), Some(Who::Pairing));
    nothing(&mac.pairing.closed(1));
    nothing(&mac.line(1, &phone.hello(), &phone, 3));
    assert!(mac.asks().is_none(), "the older says nothing");
    nothing(&mac.line(2, &phone.hello(), &phone, 3));
    assert!(mac.asks().is_some());
}

#[test]
fn a_yes_after_the_phone_left_does_nothing() {
    for cut in [false, true] {
        let (mut mac, _) = Mac::asking(1);
        let step = if cut {
            mac.pairing.cut()
        } else {
            nothing(&mac.pairing.closed(9));
            mac.pairing.closed(1)
        };
        assert!(step.answer.is_none());
        let over = step.over.unwrap();
        assert_eq!(over.to_string(), "the phone left; start again");
        nothing(&mac.yes(12));
        assert_eq!(mac.numbers(), [1]);
        assert_eq!(mac.doors(), [Hex([1; 16])]);
    }
}

/// Its door is told to the relay again only if nobody spoke yet.
#[test]
fn a_new_connection_to_the_relay_opens_no_used_door() {
    let mut mac = Mac::pairing(1);
    mac.opened(1, door(), 1).unwrap();
    nothing(&mac.pairing.cut());
    assert!(mac.doors().contains(&door()));
    assert_eq!(mac.opened(1, door(), 2), Some(Who::Pairing));

    let (mut refused, _) = Mac::asking(1);
    refusal(refused.no(11));
    let (accepted, _) = Mac::paired(1);
    for mut mac in [refused, accepted] {
        nothing(&mac.pairing.cut());
        assert!(!mac.doors().contains(&door()));
        assert_eq!(mac.opened(1, door(), 21), None);
    }
}

#[test]
fn a_no_is_told_to_the_phone_before_its_door_closes() {
    let (mut mac, _) = Mac::asking(1);
    let step = mac.no(20);
    assert!(matches!(step.over, Some(Over::Ended)));
    let (id, error) = refusal(step);
    assert_eq!((id, error.code), (Some(5), code::FORBIDDEN));
    assert_eq!(error.message, REFUSED);
    is_recorded(&error, NO);
    nothing(&mac.yes(20));
    assert_eq!(mac.numbers(), [1]);
}

/// A wrong secret, a no and the end of the time: the door closes once the
/// channel has, or after two seconds, and never before.
#[test]
fn a_refusals_door_stays_open_until_it_arrived_or_two_seconds() {
    let wrong = || {
        let mut mac = Mac::pairing(1);
        let phone = Phone::new();
        let mut params = phone.params();
        params["pair"]["secret"] = json!("00");
        mac.opened(1, door(), 1).unwrap();
        refusal(mac.line(1, &said(params), &phone, 20));
        (mac, 20)
    };
    let no = || {
        let (mut mac, _) = Mac::asking(1);
        refusal(mac.no(20));
        (mac, 20)
    };
    let late = || {
        let (mut mac, _) = Mac::asking(1);
        refusal(mac.pairing.tick(at(120)));
        (mac, 120)
    };
    let refusals: [fn() -> (Mac, i64); 3] = [wrong, no, late];
    for refused in refusals {
        let (mut mac, since) = refused();
        assert!(mac.doors().contains(&door()));
        assert_eq!(mac.pairing.until(), Some(at(since + 2)));
        nothing(&mac.pairing.tick(at(since + 1)));
        nothing(&mac.pairing.closed(9));
        assert!(mac.doors().contains(&door()));
        nothing(&mac.pairing.tick(at(since + 2)));
        assert!(!mac.doors().contains(&door()));
        assert_eq!(mac.pairing.until(), None);

        let (mut mac, _) = refused();
        nothing(&mac.pairing.closed(1));
        assert!(!mac.doors().contains(&door()));
    }
}

#[test]
fn a_code_is_good_for_120_seconds() {
    // Nobody came: the door just closes.
    let mut mac = Mac::pairing(1);
    assert_eq!(mac.pairing.until(), Some(at(120)));
    nothing(&mac.pairing.tick(at(119)));
    let step = mac.pairing.tick(at(120));
    assert!(step.answer.is_none());
    assert!(matches!(step.over, Some(Over::TimeUp)));
    assert_eq!(mac.doors(), [Hex([1; 16])]);

    // Somebody asked, and you didn't answer.
    let (mut mac, _) = Mac::asking(1);
    nothing(&mac.pairing.tick(at(119)));
    let step = mac.pairing.tick(at(120));
    assert!(matches!(step.over, Some(Over::TimeUp)));
    let (_, error) = refusal(step);
    assert_eq!(error.code, code::FORBIDDEN);
    assert_eq!(error.message, "nobody confirmed on the Mac in time");
    is_recorded(&error, NOT_CONFIRMED);
    nothing(&mac.yes(120));
    assert_eq!(mac.numbers(), [1]);
}

/// Each by itself, as a timer may fire late: the Mac slept, or was busy.
#[test]
fn after_120_seconds_nothing_waits_for_the_timer() {
    let mut mac = Mac::pairing(1);
    assert_eq!(mac.opened(1, door(), 120), None);

    let mut mac = Mac::pairing(1);
    let phone = Phone::new();
    mac.opened(1, door(), 119).unwrap();
    let (_, error) = refusal(mac.line(1, &phone.hello(), &phone, 120));
    assert_eq!(error.message, USED_UP);
    // The right secret, too late: that it was right isn't said.
    is_recorded(&error, BAD_CODE);

    let (mut mac, _) = Mac::asking(1);
    let step = mac.yes(120);
    assert!(matches!(step.over, Some(Over::TimeUp)));
    let (_, error) = refusal(step);
    assert_eq!(error.message, "nobody confirmed on the Mac in time");
    assert_eq!(mac.numbers(), [1]);
}

#[test]
fn a_clock_set_back_doesnt_make_a_code_last() {
    let (mut mac, _) = Mac::asking(1);
    let step = mac.yes(-3600);
    assert!(matches!(step.over, Some(Over::TimeUp)));
    refusal(step);
    assert_eq!(mac.numbers(), [1]);
}

#[test]
fn a_phone_that_doesnt_come_back_in_30_seconds_is_to_be_removed() {
    let (mut mac, number) = Mac::paired(1);
    nothing(&mac.pairing.closed(1));
    assert_eq!(mac.pairing.until(), Some(at(50)));
    nothing(&mac.pairing.tick(at(49)));
    let over = mac.pairing.tick(at(50)).over.unwrap();
    assert!(matches!(over, Over::NotBack(it) if it == number));
    let said = "the phone didn't come back; start again";
    assert_eq!(over.to_string(), said);
    nothing(&mac.remove(number, 50));
    assert_eq!(mac.opened(2, NEW_DOOR, 51), None);
    nothing(&mac.pairing.came_in(number, at(51)));

    // The timer was late, and so was the phone.
    let (mut mac, number) = Mac::paired(1);
    let over = mac.pairing.came_in(number, at(50)).over;
    assert!(matches!(over, Some(Over::NotBack(it)) if it == number));
}

/// The relay opening its door proves nothing, and neither does another phone.
#[test]
fn only_that_phone_coming_in_is_its_coming_back() {
    let (mut mac, number) = Mac::paired(1);
    mac.opened(2, NEW_DOOR, 21).unwrap();
    nothing(&mac.pairing.came_in(1, at(21)));
    let over = mac.pairing.tick(at(50)).over;
    assert!(matches!(over, Some(Over::NotBack(it)) if it == number));

    let (mut mac, _) = Mac::asking(1);
    nothing(&mac.pairing.came_in(1, at(11)));
    assert!(mac.asks().is_some(), "another phone's comes and goes");
}

/// A `no` that comes after your `yes`: the phone may have its answer.
#[test]
fn a_no_doesnt_undo_a_yes() {
    let (mut mac, number) = Mac::paired(1);
    nothing(&mac.pairing.no(mac.id, at(21)).unwrap());
    let over = mac.pairing.came_in(number, at(22)).over;
    assert!(matches!(over, Some(Over::Paired(it)) if it == number));
}

#[test]
fn a_phone_removed_while_its_away_isnt_let_in_again() {
    let mut mac = Mac::with_phones(2);
    nothing(&mac.remove(1, 0));
    assert_eq!(mac.doors(), [Hex([2; 16])]);
    // An `open` that crossed the new doors, or a relay that lies.
    assert_eq!(mac.opened(1, Hex([1; 16]), 1), None);
    assert!(matches!(mac.opened(2, Hex([2; 16]), 1), Some(Who::Paired(p)) if p.number == 2));
    let again = Paired::open(mac.dir.path()).unwrap();
    assert_eq!(mac.pairing.opened(1, Hex([1; 16]), &again, at(2)), None);
    // Nor for the phone an open pairing waits for.
    mac.start(SECRET, 3).unwrap();
    assert_eq!(mac.opened(3, Hex([1; 16]), 4), None);
    assert_eq!(mac.opened(4, door(), 4), Some(Who::Pairing));
}

#[test]
fn a_new_phone_removed_before_its_back_ends_its_pairing() {
    let (mut mac, number) = Mac::paired(1);
    nothing(&mac.pairing.closed(1));
    let step = mac.remove(number, 25);
    assert!(matches!(step.over, Some(Over::Removed)));
    assert_eq!(mac.doors(), [Hex([1; 16])]);
    assert_eq!(mac.opened(2, NEW_DOOR, 26), None);
    nothing(&mac.pairing.came_in(number, at(26)));
    nothing(&mac.pairing.tick(at(60)));
}

/// The keys go with it, and the open code and digits are made of them.
#[test]
fn removing_the_last_phone_ends_an_open_pairing() {
    let mut mac = Mac::pairing(1);
    let step = mac.remove(1, 5);
    assert!(step.answer.is_none());
    assert!(matches!(step.over, Some(Over::KeysGone)));
    assert!(mac.doors().is_empty());
    assert_eq!(mac.opened(1, door(), 6), None);

    let (mut mac, _) = Mac::asking(1);
    let step = mac.remove(1, 15);
    assert!(matches!(step.over, Some(Over::KeysGone)));
    let (_, error) = refusal(step);
    assert_eq!(error.message, REFUSED);
    // Not that the Mac's keys went.
    is_recorded(&error, NO);
    nothing(&mac.yes(16));
    assert!(mac.numbers().is_empty());
}

#[test]
fn removing_another_phone_leaves_a_pairing_open() {
    let (mut mac, _) = Mac::asking(2);
    nothing(&mac.remove(1, 15));
    mac.yes(16).answer.unwrap().said.unwrap();
    nothing(&mac.remove(2, 17));
    assert!(mac.pairing.came_in(3, at(18)).over.is_some());
}

#[test]
fn nothing_happens_without_a_pairing() {
    let mut mac = Mac::with_phones(1);
    let phone = Phone::new();
    assert_eq!(mac.opened(1, door(), 0), None);
    nothing(&mac.line(1, &phone.hello(), &phone, 0));
    assert_eq!(mac.yes_to(mac.id, 0).unwrap_err(), NotOpen);
    assert_eq!(mac.pairing.no(mac.id, at(0)).unwrap_err(), NotOpen);
    nothing(&mac.pairing.tick(at(0)));
    nothing(&mac.pairing.closed(1));
    nothing(&mac.pairing.cut());
    assert_eq!(mac.pairing.stop(mac.id).unwrap_err(), NotOpen);
    assert_eq!(mac.numbers(), [1]);
}

#[test]
fn the_secret_the_digits_and_the_doors_are_in_no_log() {
    let (mac, _) = Mac::asking(1);
    let digits = mac.asks().unwrap().digits().to_string();
    let shown = format!("{:?}", mac.pairing);
    assert!(shown.contains("iPhone 15"), "{shown}");
    for hidden in [digits, Hex(SECRET).to_string(), door().to_string()] {
        assert!(!shown.contains(&hidden), "{shown}");
    }
    let (mut mac, _) = Mac::asking(1);
    let shown = format!("{:?} {:?}", mac.yes(20), mac.pairing);
    assert!(!shown.contains(&NEW_DOOR.to_string()), "{shown}");
}
