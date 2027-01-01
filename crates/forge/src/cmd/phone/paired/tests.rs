use super::*;
use crate::cmd::fake_forged::{ok, start};
use forge_proto::{Request, Response, RpcError, code, encode};
use jiff::civil::date;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

/// A time on this Mac's clock, in january 2027.
fn at(day: i8, hour: i8, minute: i8) -> i64 {
    let at = date(2027, 1, day).at(hour, minute, 0, 0);
    let at = at.to_zoned(TimeZone::system()).expect("a time");
    at.timestamp().as_millisecond()
}

fn now() -> i64 {
    at(20, 18, 30)
}

fn phone(number: u32, name: &str, seen_ms: Option<i64>) -> PhoneInfo {
    PhoneInfo {
        number,
        name: name.into(),
        paired_ms: at(2, 9, 0),
        seen_ms,
        is_here: false,
    }
}

fn status(phones: Vec<PhoneInfo>) -> PhoneStatus {
    PhoneStatus {
        relay: Some("relay.example".into()),
        connection: PhoneConnection::Connected {
            since_ms: at(3, 8, 0),
        },
        another_mac_ms: None,
        signed_answers: true,
        phones,
        failed: Vec::new(),
        unfinished: Vec::new(),
    }
}

fn three() -> Vec<PhoneInfo> {
    let here = PhoneInfo {
        is_here: true,
        ..phone(1, "iPhone 15", Some(at(20, 18, 2)))
    };
    vec![here, phone(2, "iPad", Some(at(3, 18, 2))), new()]
}

/// Paired just now, and never here.
fn new() -> PhoneInfo {
    PhoneInfo {
        paired_ms: at(20, 18, 0),
        ..phone(12, "电话", None)
    }
}

fn away() -> PhoneConnection {
    PhoneConnection::Away {
        since_ms: at(20, 18, 2),
        why: "the relay closed the connection: a newer one took its place".into(),
    }
}

#[test]
fn the_phones_stand_in_columns_under_their_relay() {
    let expected = "\
relay    relay.example · connected
answers  on · phones may answer permission, budget, run start and gate asks

  1  iPhone 15   paired jan 2   here now
  2  iPad        paired jan 2   seen jan 3 18:02
 12  电话        paired today   not connected yet
";
    assert_eq!(listed(&status(three()), now()), expected);
}

#[test]
fn how_the_connection_is_stands_beside_the_relay() {
    let replaced = "not connected since 18:02\n         \
                    the relay closed the connection: a newer one took its place";
    for (connection, said) in [
        (PhoneConnection::Connecting, "connecting"),
        (away(), replaced),
    ] {
        let mut status = status(three());
        status.connection = connection;
        let listed = listed(&status, now());
        let (first, _) = listed.split_once("\n\n").expect("the phones stand apart");
        assert_eq!(first, format!("relay    relay.example · {said}\n{ON}"));
    }
}

const ON: &str = "answers  on · phones may answer permission, budget, run start and gate asks";
const OFF: &str = "answers  off · phones can't answer permission, budget, run start and gate asks";

/// Under the relay, also after why that's away.
#[test]
fn what_phones_may_answer_stands_under_the_relay() {
    for (signed_answers, line) in [(true, ON), (false, OFF)] {
        for connection in [PhoneConnection::Connecting, away()] {
            let status = PhoneStatus {
                signed_answers,
                connection,
                ..status(three())
            };
            let listed = listed(&status, now());
            let (first, _) = listed.split_once("\n\n").expect("the phones stand apart");
            assert_eq!(first.lines().last(), Some(line));
        }
    }
}

/// It says so again when it stood that way already: the background service answers alike.
#[tokio::test]
async fn the_switch_is_sent_as_you_named_it_and_fails_as_forged_does() {
    let none = "No phone is paired. Pair one with pixelbots phone pair.";
    let answers_it = move |call: &Request| {
        if call.params["signed_answers"] == true {
            return ok(call, Value::Null);
        }
        let why = RpcError::new(code::CONFLICT, none);
        encode(&Response::err(Some(call.id), why))
    };
    let (client, forged) = start(answers_it).await;
    answers(&client, Switch::On).await.expect("on");
    let why = answers(&client, Switch::Off).await.expect_err("refused");
    assert_eq!(why.to_string(), none);
    drop(client);
    let calls = forged.calls().await.into_iter().skip(1);
    let calls: Vec<(String, Value)> = calls.map(|call| (call.method, call.params)).collect();
    let asked = |on: bool| {
        let params = json!({ "signed_answers": on });
        (method::PHONE_SET.to_string(), params)
    };
    assert_eq!(calls, [asked(true), asked(false)]);
}

#[test]
fn a_switch_says_what_phones_may_answer_now() {
    assert_eq!(
        switched(Switch::On),
        "Phones may answer permission, budget, run start and gate asks, after Face ID.\n"
    );
    assert_eq!(
        switched(Switch::Off),
        "Phones can't answer permission, budget, run start and gate asks.\n\
         They can still answer mentions and questions.\n"
    );
}

#[test]
fn without_a_phone_the_way_to_pair_one_is_said() {
    let none = "No phone is paired. Pair one with pixelbots phone pair.\n";
    let mut status = status(Vec::new());
    status.connection = PhoneConnection::Off;
    let relay = "relay    relay.example · not connected\n";
    assert_eq!(listed(&status, now()), format!("{relay}{ON}\n\n{none}"));
    status.relay = None;
    assert_eq!(listed(&status, now()), none);
}

#[test]
fn another_mac_at_this_macs_place_is_said_with_what_to_do() {
    let mut status = status(three());
    status.another_mac_ms = Some(at(19, 17, 45));
    let listed = listed(&status, now());
    let said = "\n\nAnother Mac uses this Mac's place at the relay, last seen yesterday 17:45.\n\
                If it isn't yours, remove every phone and pair again: that gives a new place.\n";
    assert!(listed.ends_with(said), "{listed}");
}

fn failed(number: u32, times: u32, last_ms: i64) -> PhoneFailed {
    PhoneFailed {
        number,
        times,
        last_ms,
    }
}

const FAILING: &str = "\
Connecting as phone 1 failed 31 times in 24 hours, last tried 18:02.
Connecting as phone 2 failed 12 times in 24 hours, last tried yesterday 17:45.
This can be the phone's own network, or someone else, who can't get in without
the phone's key. If it goes on where the network is good, remove the phone and
pair it again: that closes the old way in.
";

/// After another Mac and before what a removal has left to do. What it can
/// be is said once.
#[test]
fn phones_that_fail_to_connect_are_said_with_what_to_do() {
    let mut status = status(three());
    status.another_mac_ms = Some(at(19, 17, 45));
    status.failed = vec![failed(1, 31, at(20, 18, 2)), failed(2, 12, at(19, 17, 45))];
    status.unfinished = all_thats_left();
    let listed = listed(&status, now());
    let end = format!("gives a new place.\n\n{FAILING}\n{LEFT}");
    assert!(listed.ends_with(&end), "{listed}");
}

fn all_thats_left() -> Vec<PhoneUnfinished> {
    vec![
        PhoneUnfinished::File {
            number: 2,
            why: "phone.toml can't be written: Permission denied (os error 13)".into(),
        },
        PhoneUnfinished::Relay { number: 3 },
        PhoneUnfinished::Keys,
    ]
}

const LEFT: &str = "\
Phone 2 is shut out, but not removed yet:
  phone.toml can't be written: Permission denied (os error 13)
Pixelbots tries again every second. If forged restarts before that works, the
phone is let in again: remove it again then.

Phone 3 is shut out, but the relay hasn't heard yet that it's gone.
Pixelbots tells it as soon as it can.

This Mac's keys for its phones aren't deleted yet. No phone needs them.
Pixelbots tries again every minute.
";

#[test]
fn whats_left_of_a_removal_is_said_by_the_list_and_by_the_removal() {
    let mut status = status(three());
    status.unfinished = all_thats_left();
    let listed = listed(&status, now());
    assert!(listed.ends_with(&format!("\n\n{LEFT}")), "{listed}");
    let gone = PhoneRemoved {
        name: "iPad".into(),
        unfinished: all_thats_left(),
    };
    assert_eq!(
        removed(2, &gone),
        format!("Removed phone 2 (iPad).\n{LEFT}")
    );
    let gone = PhoneRemoved {
        unfinished: Vec::new(),
        ..gone
    };
    assert_eq!(removed(2, &gone), "Removed phone 2 (iPad).\n");
}

/// Both are words of others: the phone's, and what the relay answered.
#[test]
fn a_name_and_a_reason_are_printed_without_escapes() {
    let evil = "iPh\u{1b}[2Jone\n  9  mine";
    let clean = "iPhone␊  9  mine";
    let mut status = status(vec![phone(1, evil, None)]);
    status.connection = PhoneConnection::Away {
        since_ms: now(),
        why: evil.into(),
    };
    status.unfinished = vec![PhoneUnfinished::File {
        number: 1,
        why: evil.into(),
    }];
    let gone = PhoneRemoved {
        name: evil.into(),
        unfinished: Vec::new(),
    };
    let printed = listed(&status, now());
    assert_eq!(printed.matches(clean).count(), 3, "{printed}");
    assert!(!printed.contains('\u{1b}'), "{printed}");
    assert_eq!(removed(1, &gone), format!("Removed phone 1 ({clean}).\n"));
}

/// The one you named and no other, and its refusal is said.
#[tokio::test]
async fn a_removal_asks_for_the_number_you_named_and_fails_as_forged_does() {
    let answers = |call: &Request| {
        if call.params["number"] == 2 {
            return ok(call, json!({ "name": "iPad", "unfinished": [] }));
        }
        let why = RpcError::new(code::NOT_FOUND, "phone 7 isn't paired");
        encode(&Response::err(Some(call.id), why))
    };
    let (client, forged) = start(answers).await;
    remove(&client, 2).await.expect("removed");
    let why = remove(&client, 7).await.expect_err("there's none");
    assert_eq!(why.to_string(), "phone 7 isn't paired");
    drop(client);
    let calls = forged.calls().await.into_iter().skip(1);
    let calls: Vec<(String, Value)> = calls.map(|call| (call.method, call.params)).collect();
    let asked = |number: u32| {
        let params = json!({ "number": number });
        (method::PHONE_REMOVE.to_string(), params)
    };
    assert_eq!(calls, [asked(2), asked(7)]);
}

/// Prints what each looks like, for whoever checks it. the background service sends each of
/// these: a phone that's shut out isn't among the phones, and keys are left
/// only without a phone.
#[test]
fn the_list_as_printed() {
    let first = phone(1, "iPhone 15", Some(at(20, 18, 2)));
    let mut is_away = status(vec![first, new()]);
    is_away.connection = away();
    is_away.another_mac_ms = Some(at(19, 17, 45));
    is_away.unfinished = all_thats_left();
    is_away.unfinished.pop();
    let mut keys_left = status(Vec::new());
    keys_left.connection = PhoneConnection::Off;
    keys_left.unfinished = vec![PhoneUnfinished::Keys];
    let gone = PhoneRemoved {
        name: "iPad".into(),
        unfinished: vec![PhoneUnfinished::Relay { number: 2 }],
    };
    let mut one_fails = status(three());
    one_fails.failed = vec![failed(2, 12, at(19, 17, 45))];
    let mut two_fail = status(three());
    two_fail.failed = vec![failed(1, 31, at(20, 18, 2)), failed(2, 12, at(19, 17, 45))];
    let mut answers_off = status(three());
    answers_off.signed_answers = false;
    let mut never = status(Vec::new());
    never.connection = PhoneConnection::Off;
    never.relay = None;
    for (what, printed) in [
        ("list", listed(&status(three()), now())),
        ("list, answers off", listed(&answers_off, now())),
        ("list, never paired", listed(&never, now())),
        ("answers on", switched(Switch::On)),
        ("answers off", switched(Switch::Off)),
        ("connecting as one fails", listed(&one_fails, now())),
        ("connecting as two fails", listed(&two_fail, now())),
        ("the relay is away", listed(&is_away, now())),
        ("no phone, keys left", listed(&keys_left, now())),
        ("remove 2, while the relay is away", removed(2, &gone)),
    ] {
        println!("\n== {what}\n{printed}");
        assert!(printed.ends_with('\n'), "{what}");
    }
}
