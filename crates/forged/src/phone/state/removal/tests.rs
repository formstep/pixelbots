//! What a removal refuses from then on, and what it leaves to do, with no
//! link beside it. Every home, key and door is made for its test.

use crate::phone::pairing::Over;
use crate::phone::state::tests::{asking, at, may_write, run_errands, start, state};
use crate::phone::state::{Expected, NotRemoved, Progress, State};
use crate::phone::tests::with_phones;
use forge_proto::PhoneUnfinished;
use std::path::Path;
use tempfile::TempDir;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;

fn with(count: u8) -> (TempDir, State) {
    let home = tempfile::tempdir().unwrap();
    with_phones(home.path(), "relay.example", count);
    let state = state(home.path());
    (home, state)
}

fn remove(state: &mut State, number: u32) -> Result<String, NotRemoved> {
    state.remove(number, oneshot::channel().0, at(0))
}

fn numbers(home: &Path) -> Vec<u32> {
    let state = state(home);
    state.paired.phones().iter().map(|p| p.number).collect()
}

#[test]
fn a_removed_phone_is_refused_everything_at_once() {
    let (home, mut state) = with(2);
    let door = state.paired.phones()[0].door;
    assert!(matches!(
        state.opened(1, door, at(0)),
        Some(Expected::Phone(1, _))
    ));
    assert_eq!(remove(&mut state, 1).unwrap(), "iPhone 15");
    assert!(!state.is_paired(1), "it would still be answered");
    assert!(!state.came_in(1, at(0)), "it was let in");
    assert_eq!(state.opened(2, door, at(0)), None, "its door was opened");
    assert!(!state.look(at(0)).doors.contains(&door));
    assert!(state.is_paired(2), "the other one stays");
    assert_eq!(numbers(home.path()), [2]);
}

#[test]
fn a_number_that_isnt_there_changes_nothing() {
    let (home, mut state) = with(2);
    let file = || std::fs::read_to_string(home.path().join("phone.toml")).unwrap();
    let before = file();
    for number in [0, 3, u32::MAX] {
        let why = remove(&mut state, number).unwrap_err().to_string();
        assert_eq!(why, format!("phone {number} isn't paired"));
    }
    assert_eq!(file(), before);
    assert_eq!(state.unfinished(), []);
    assert!(state.is_paired(1) && state.is_paired(2));
    remove(&mut state, 1).unwrap();
    let again = remove(&mut state, 1).unwrap_err().to_string();
    assert_eq!(again, "phone 1 isn't paired");
}

/// It's shut out all the same, and goes as soon as it can.
#[test]
fn a_phone_that_stays_in_the_file_is_refused_and_said_to_be_there() {
    let (home, mut state) = with(2);
    let door = state.paired.phones()[0].door;
    may_write(home.path(), false);
    let why = remove(&mut state, 1).unwrap_err().to_string();
    let is_paired = state.is_paired(1);
    let came_in = state.came_in(1, at(0));
    let opened = state.opened(1, door, at(0));
    let unfinished = state.unfinished();
    let doors = state.look(at(0)).doors;
    may_write(home.path(), true);
    let said = "phone 1 is shut out, but not removed yet: phone.toml can't be written: ";
    assert!(why.starts_with(said), "{why}");
    let ends = ". forged tries again every second; if it restarts before that works, the phone \
                is let in again: remove it again then";
    assert!(why.ends_with(ends), "{why}");
    assert!(!is_paired && !came_in);
    assert_eq!(opened, None);
    assert!(!doors.contains(&door));
    let is_said = matches!(&*unfinished, [PhoneUnfinished::File { number: 1, why }]
        if why.starts_with("phone.toml can't be written: "));
    assert!(is_said, "{unfinished:?}");
    assert_eq!(numbers(home.path()), [1, 2]);

    state.look(at(1));
    assert_eq!(numbers(home.path()), [2]);
    assert_eq!(state.unfinished(), []);
}

/// Your answer comes once that was tried, so it can say how it went.
#[test]
fn the_keys_go_with_the_last_phone_before_its_said() {
    let (home, mut state) = with(2);
    let (done, mut first) = oneshot::channel();
    state.remove(1, done, at(0)).unwrap();
    assert_eq!(first.try_recv(), Ok(()), "phone 2 needs them");
    let (done, mut last) = oneshot::channel();
    state.remove(2, done, at(0)).unwrap();
    assert_eq!(last.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(state.unfinished(), [PhoneUnfinished::Keys]);
    run_errands(&mut state, home.path());
    assert_eq!(last.try_recv(), Ok(()));
    assert_eq!(state.unfinished(), []);
    assert!(!home.path().join("secrets/phone/mac-key").exists());
}

/// Its refusal goes out first, and its digits are made of the Mac's key.
#[test]
fn a_phone_that_asks_holds_up_the_answer_with_the_keys() {
    let home = tempfile::tempdir().unwrap();
    with_phones(home.path(), "relay.example", 1);
    let (mut state, _) = asking(home.path());
    let (done, mut removed) = oneshot::channel();
    state.remove(1, done, at(0)).unwrap();
    run_errands(&mut state, home.path());
    assert!(home.path().join("secrets/phone/mac-key").exists());
    assert_eq!(removed.try_recv(), Err(TryRecvError::Empty));
    // It has heard, and left.
    state.closed(1);
    run_errands(&mut state, home.path());
    assert_eq!(removed.try_recv(), Ok(()));
    assert!(!home.path().join("secrets/phone/mac-key").exists());
    assert_eq!(state.unfinished(), []);
}

/// Also one that hangs while it starts, as with a relay that's slow.
#[test]
fn a_pairing_that_starts_holds_up_the_answer_with_the_keys() {
    let (home, mut state) = with(1);
    let (start, _begins) = start(None);
    state.ask_for(start);
    run_errands(&mut state, home.path());
    let (start, way) = state.take_ready().expect("its way is there");
    assert_eq!(state.unfinished(), []);
    let (done, mut removed) = oneshot::channel();
    state.remove(1, done, at(0)).unwrap();
    run_errands(&mut state, home.path());
    assert_eq!(removed.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(state.unfinished(), [PhoneUnfinished::Keys]);
    state.begin(start, way, at(0));
    run_errands(&mut state, home.path());
    assert_eq!(removed.try_recv(), Ok(()));
    assert_eq!(state.unfinished(), []);
}

/// Whoever waits for it hears so, and it has no 30 seconds left.
#[test]
fn a_phone_thats_removed_before_its_back_isnt_paired() {
    let home = tempfile::tempdir().unwrap();
    let (mut state, id) = asking(home.path());
    let progress = state.confirm(id, true, at(0)).unwrap();
    remove(&mut state, 1).unwrap();
    let over = Progress::Over(Over::Removed.to_string());
    assert_eq!(*progress.borrow(), over);
    assert!(!state.came_in(1, at(1)));

    // Also one from before a restart.
    let home = tempfile::tempdir().unwrap();
    let (mut before, id) = asking(home.path());
    before.confirm(id, true, at(0)).unwrap();
    let mut state = crate::phone::state::tests::state(home.path());
    state.doors_are_open(at(1));
    assert!(state.is_waited_for(1));
    state.remove(1, oneshot::channel().0, at(2)).unwrap();
    assert!(!state.is_waited_for(1));
}
