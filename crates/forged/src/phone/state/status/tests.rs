//! What `phone.status` says, with a link that a test speaks for.

use crate::log::{InMemory, subscriber};
use crate::phone::here::Here;
use crate::phone::state::State;
use crate::phone::state::tests::{at, may_write, state};
use crate::phone::tests::with_phones;
use crate::platform::secrets::Store;
use forge_phone::link::LinkError;
use forge_phone::relay::Why;
use forge_proto::{PhoneConnection, PhoneUnfinished};
use std::path::Path;
use tokio::sync::oneshot;

fn remove(state: &mut State, number: u32) {
    // It may still be in the file.
    let _ = state.remove(number, oneshot::channel().0, at(0));
}

fn paired(home: &Path, count: u8) -> State {
    with_phones(home, "relay.example", count);
    state(home)
}

#[test]
fn each_phone_is_listed_with_when_it_came_and_whether_its_here() {
    let home = tempfile::tempdir().unwrap();
    let mut state = paired(home.path(), 2);
    let here = Here::default();
    let _stay = here.comes(2);
    let status = state.status(&here, at(0));
    assert_eq!(status.relay.as_deref(), Some("relay.example"));
    assert!(status.signed_answers);
    let phones: Vec<_> = status
        .phones
        .iter()
        .map(|p| (p.number, p.is_here))
        .collect();
    assert_eq!(phones, [(1, false), (2, true)]);
    let first = &status.phones[0];
    let paired = "2026-12-24T10:20:00Z".parse::<jiff::Timestamp>().unwrap();
    assert_eq!(first.name, "iPhone 15");
    assert_eq!(first.paired_ms, paired.as_millisecond());
    assert_eq!(first.seen_ms, Some(first.paired_ms));
    assert_eq!(status.unfinished, []);
}

/// None of them helps anybody in, but they're nobody's to read either.
#[test]
fn no_key_and_no_door_is_in_it() {
    let home = tempfile::tempdir().unwrap();
    let mut state = paired(home.path(), 1);
    let said = serde_json::to_string(&state.status(&Here::default(), at(0))).unwrap();
    let phone = &state.paired.phones()[0];
    assert!(!said.contains(&phone.door.to_string()), "{said}");
    assert!(!said.contains(&String::from(phone.key)), "{said}");
}

#[test]
fn how_the_connection_is_counts_only_while_a_phone_is_paired() {
    let home = tempfile::tempdir().unwrap();
    let mut state = state(home.path());
    let never = state.status(&Here::default(), at(0));
    assert_eq!(
        (never.relay, never.connection),
        (None, PhoneConnection::Off)
    );

    let mut state = paired(home.path(), 1);
    let stands = |state: &mut State| state.status(&Here::default(), at(9)).connection;
    assert_eq!(stands(&mut state), PhoneConnection::Connecting);
    state.connected(at(1));
    let since_ms = at(1).as_millisecond();
    assert_eq!(stands(&mut state), PhoneConnection::Connected { since_ms });
    state.cut();
    state.lost(&LinkError::Lost, at(2));
    let away = PhoneConnection::Away {
        since_ms: at(2).as_millisecond(),
        why: "the connection to the relay was lost".into(),
    };
    assert_eq!(stands(&mut state), away);
    remove(&mut state, 1);
    assert_eq!(stands(&mut state), PhoneConnection::Off);
}

#[test]
fn another_mac_at_this_place_is_said_until_the_last_phone_goes() {
    let home = tempfile::tempdir().unwrap();
    let mut state = paired(home.path(), 2);
    let another = |state: &mut State| state.status(&Here::default(), at(9)).another_mac_ms;
    assert_eq!(another(&mut state), None);
    state.lost(&LinkError::Closed(Why::Replaced), at(1));
    state.connected(at(2));
    let seen = Some(at(1).as_millisecond());
    assert_eq!(another(&mut state), seen);
    remove(&mut state, 1);
    assert_eq!(another(&mut state), seen);
    remove(&mut state, 2);
    assert_eq!(another(&mut state), None, "the next has another place");
}

/// How often it's said that connecting failed as each phone.
fn failed(state: &mut State, seconds: i64) -> Vec<(u32, u32)> {
    let status = state.status(&Here::default(), at(seconds));
    let failed = status.failed.iter();
    failed.map(|its| (its.number, its.times)).collect()
}

/// Whoever has a copy of its door would be hidden by the phone itself, if
/// it cleared that by coming in.
#[test]
fn ten_failed_handshakes_are_said_also_once_the_phone_came_in() {
    let home = tempfile::tempdir().unwrap();
    let mut state = paired(home.path(), 2);
    for _ in 0..9 {
        state.handshake_failed(2, "a test", at(0));
    }
    assert_eq!(failed(&mut state, 1), []);
    state.handshake_failed(2, "a test", at(1));
    assert_eq!(failed(&mut state, 1), [(2, 10)]);
    assert!(state.came_in(2, at(2)));
    assert_eq!(failed(&mut state, 3), [(2, 10)]);
    let day = 24 * 3600;
    assert_eq!(failed(&mut state, day), [], "that was yesterday");
}

/// Also one the file still has, as nobody lets it in.
#[test]
fn a_removed_phones_failed_handshakes_are_forgotten() {
    let home = tempfile::tempdir().unwrap();
    let mut state = paired(home.path(), 2);
    for number in [1, 2] {
        for _ in 0..10 {
            state.handshake_failed(number, "a test", at(0));
        }
    }
    may_write(home.path(), false);
    remove(&mut state, 1);
    state.handshake_failed(1, "a test", at(0));
    let shut_out = failed(&mut state, 0);
    let counted = state.failures();
    may_write(home.path(), true);
    assert_eq!(shut_out, [(2, 10)]);
    assert_eq!(counted, 20, "it's counted on");
    assert_eq!(failed(&mut state, 2), [(2, 10)]);
    assert_eq!(
        state.failures(),
        10,
        "it's gone, and what was counted isn't"
    );
    state.handshake_failed(1, "a test", at(2));
    assert_eq!(state.failures(), 10, "there's no such phone");
}

/// The first 10 of an hour, and then whenever they have doubled: a flood by
/// one phone's door hides neither the next hour's nor another phone's.
#[test]
fn a_flood_of_failed_handshakes_is_a_few_lines_in_each_hour() {
    let home = tempfile::tempdir().unwrap();
    let mut state = paired(home.path(), 2);
    let log = InMemory::default();
    let to = log.clone();
    let subscriber = subscriber(move || to.clone(), Store::files(home.path()));
    // `at(0)` begins an hour.
    let next_hour = 3600;
    tracing::subscriber::with_default(subscriber, || {
        for _ in 0..10_000 {
            state.handshake_failed(1, "it said nothing in time", at(next_hour - 1));
        }
        state.handshake_failed(2, "the other end left", at(next_hour - 1));
        state.handshake_failed(1, "the other end left", at(next_hour));
    });
    let text = log.text();
    let said: Vec<_> = text
        .lines()
        .filter_map(|line| line.split_once("a phone's handshake failed: "))
        .map(|(_, said)| said.to_string())
        .collect();
    let first = 1..=10;
    let doubled = [20, 40, 80, 160, 320, 640, 1280, 2560, 5120];
    let mut expected: Vec<_> = first
        .chain(doubled)
        .map(|times| format!("it said nothing in time number=1 this_hour={times}"))
        .collect();
    expected.push("the other end left number=2 this_hour=1".into());
    expected.push("the other end left number=1 this_hour=1".into());
    assert_eq!(said, expected);
    assert_eq!(state.failures(), 10_002, "each is counted");
    let door = state.paired.phones()[0].door.to_string();
    assert!(!text.contains(&door));
}

/// Whoever has the code, or the relay, which knows the door, may try as often
/// as they like while a pairing is open. The next pairing begins no new count.
#[test]
fn a_flood_at_the_pairing_door_is_a_few_lines_in_each_hour_and_counts_for_no_phone() {
    let home = tempfile::tempdir().unwrap();
    let mut state = paired(home.path(), 1);
    let log = InMemory::default();
    let to = log.clone();
    let subscriber = subscriber(move || to.clone(), Store::files(home.path()));
    let next_hour = 3600;
    tracing::subscriber::with_default(subscriber, || {
        for _ in 0..1_000 {
            state.pairing_handshake_failed("the other end left", at(next_hour - 1));
        }
        // It has a limit of its own.
        state.handshake_failed(1, "a test", at(next_hour - 1));
        state.pairing_handshake_failed("it said nothing in time", at(next_hour));
    });
    let text = log.text();
    let said: Vec<_> = text
        .lines()
        .filter_map(|line| line.split_once("handshake failed: "))
        .map(|(_, said)| said.to_string())
        .collect();
    let mut expected: Vec<_> = (1..=10)
        .chain([20, 40, 80, 160, 320, 640])
        .map(|times| format!("the other end left this_hour={times}"))
        .collect();
    expected.push("a test number=1 this_hour=1".into());
    expected.push("it said nothing in time this_hour=1".into());
    assert_eq!(said, expected);
    assert!(text.contains("a pairing's handshake failed: "), "{text}");
    assert_eq!(state.failures(), 1, "the phone's alone");
    assert_eq!(failed(&mut state, next_hour), []);
}

/// Any key is proven there, so a stranger gets this far too. What's left out
/// is in the number of the next line.
#[test]
fn a_flood_at_the_pairing_door_with_a_proven_key_is_a_few_lines_in_each_hour_too() {
    let home = tempfile::tempdir().unwrap();
    let mut state = paired(home.path(), 1);
    let log = InMemory::default();
    let to = log.clone();
    let subscriber = subscriber(move || to.clone(), Store::files(home.path()));
    let next_hour = 3600;
    tracing::subscriber::with_default(subscriber, || {
        for _ in 0..1_000 {
            state.pairing_broke("it sent too much at once", at(next_hour - 1));
        }
        // It hides no failed handshake.
        state.pairing_handshake_failed("a test", at(next_hour - 1));
        state.pairing_broke("it said nothing in time", at(next_hour));
    });
    let text = log.text();
    let said: Vec<_> = text
        .lines()
        .filter_map(|line| line.split_once("a pairing's "))
        .map(|(_, said)| said.to_string())
        .collect();
    let mut expected: Vec<_> = (1..=10)
        .chain([20, 40, 80, 160, 320, 640])
        .map(|times| format!("channel was closed: it sent too much at once this_hour={times}"))
        .collect();
    expected.push("handshake failed: a test this_hour=1".into());
    expected.push("channel was closed: it said nothing in time this_hour=1".into());
    assert_eq!(said, expected);
    assert_eq!(state.pairings_broken(), 1_001, "each is counted");
    assert_eq!(state.failures(), 0, "none is the phone's");
}

/// With the relay away, and then with a file that can't be written.
#[test]
fn what_a_removal_has_left_to_do_is_said_until_its_done() {
    let home = tempfile::tempdir().unwrap();
    let mut state = paired(home.path(), 3);
    let doors: Vec<_> = state.paired.phones().iter().map(|p| p.door).collect();
    state.connected(at(0));
    state.told(&doors, at(0));
    state.cut();
    state.lost(&LinkError::Lost, at(0));
    remove(&mut state, 1);
    let untold = [PhoneUnfinished::Relay { number: 1 }];
    assert_eq!(state.status(&Here::default(), at(0)).unfinished, untold);
    state.connected(at(1));
    state.told(&doors[1..], at(1));
    state.lost(&LinkError::Silent, at(1));
    // The connection was dead already, and nobody knew.
    assert_eq!(state.status(&Here::default(), at(1)).unfinished, untold);
    state.connected(at(2));
    state.told(&doors[1..], at(2));
    state.heard(doors[1..].to_vec());
    state.lost(&LinkError::Lost, at(2));
    assert_eq!(state.status(&Here::default(), at(2)).unfinished, []);

    may_write(home.path(), false);
    remove(&mut state, 2);
    let status = state.status(&Here::default(), at(1));
    may_write(home.path(), true);
    let left: Vec<u32> = status.phones.iter().map(|p| p.number).collect();
    assert_eq!(left, [3], "it isn't said to be let in");
    let is_said = matches!(
        status.unfinished[..],
        [PhoneUnfinished::File { number: 2, .. }]
    );
    assert!(is_said, "{:?}", status.unfinished);
}
