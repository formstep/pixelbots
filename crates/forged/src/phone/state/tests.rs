//! What the lock and the state do by themselves, with no link beside them.

use super::*;
use crate::phone::keys::Keys;
use crate::phone::paired::{Name, NewPhone};
use crate::phone::pass;
use crate::phone::tests::with_phones;
use forge_phone::keys::MacKey;
use forge_phone::relay::{Hex, Pass, PlaceKey};
use serde_json::json;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::atomic::AtomicI64;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;
use tokio::sync::oneshot;

/// A clock that stands still, and tells when it's read.
#[derive(Debug)]
struct Told {
    ms: AtomicI64,
    read: Sender<()>,
}

impl Clock for Told {
    fn now_ms(&self) -> i64 {
        // Not every test listens.
        let _ = self.read.send(());
        self.ms.load(Ordering::SeqCst)
    }
}

pub(super) fn state(home: &Path) -> State {
    let paired = Paired::open(home).unwrap();
    State::new(paired, "studio".into())
}

/// Whether anything may be written in `home`, and so `phone.toml` be put in
/// place of the one before.
pub(super) fn may_write(home: &Path, may: bool) {
    let mode = if may { 0o700 } else { 0o500 };
    std::fs::set_permissions(home, Permissions::from_mode(mode)).unwrap();
}

/// Run the errands there are, one after another, as the runner does.
pub(super) fn run_errands(state: &mut State, home: &Path) {
    let store = Store::files(home);
    for _ in 0..10 {
        let Some(errand) = state.next_errand(at(0)) else {
            return;
        };
        state.done(errand.run(&store), at(0));
    }
    panic!("the same is tried over and over");
}

/// Else a look that waited behind your yes would find the clock set back to
/// before it, and remove the phone at once.
#[test]
fn a_call_that_waited_for_the_lock_has_the_time_it_got_it_at() {
    let home = tempfile::tempdir().unwrap();
    let (read, was_read) = channel();
    let clock = Arc::new(Told {
        ms: AtomicI64::new(1_000),
        read,
    });
    let store = Store::files(home.path());
    let clocks = Arc::clone(&clock) as Arc<dyn Clock>;
    let shared = Shared::new(state(home.path()), store, clocks);
    let shared = Arc::new(shared);
    let waited = shared.locked(|_, _| {
        was_read.recv().expect("this call's own");
        let behind = Arc::clone(&shared);
        let waited = thread::spawn(move || behind.locked(|_, now| now));
        // It waits now. One that read the clock first is found out here; one
        // that didn't has nothing to tell, and is right however late it is.
        let _ = was_read.recv_timeout(Duration::from_millis(200));
        clock.ms.store(2_000, Ordering::SeqCst);
        waited
    });
    assert_eq!(waited.join().unwrap().as_millisecond(), 2_000);
}

/// The phone's door may still be open then: the relay hears of it only after
/// the link's next look.
#[test]
fn a_phone_thats_to_be_removed_isnt_let_in() {
    let home = tempfile::tempdir().unwrap();
    with_phones(home.path(), "127.0.0.1:9", 1);
    let now = "2026-12-24T18:00:00Z".parse().unwrap();
    let mut state = state(home.path());
    let door = state.paired.phones()[0].door;
    // It can't be removed while nothing can be written. It came in before,
    // so that alone wouldn't keep it out.
    may_write(home.path(), false);
    let opened_before = state.opened(1, door, now);
    let before = state.came_in(1, now);
    let answered_before = state.is_paired(1);
    state.ended(Over::NotBack(1));
    let answered_after = state.is_paired(1);
    let opened_after = state.opened(2, door, now);
    let after = state.came_in(1, now);
    may_write(home.path(), true);
    assert!(matches!(opened_before, Some(Expected::Phone(1, _))));
    assert!(before, "it's let in as long as it's to stay");
    assert!(answered_before);
    assert!(!answered_after, "it would still be answered");
    assert_eq!(opened_after, None, "its door was opened");
    assert!(!after, "it was let in");
    assert!(!state.came_in(1, now));
    assert_eq!(Paired::open(home.path()).unwrap().phones(), []);
}

/// Phone 1, paired without an answer key, and phones 2 and 3, each with the
/// one that's given back for it.
fn with_answer_keys(home: &Path) -> (State, [PublicKey; 2]) {
    with_phones(home, "relay.example", 1);
    let mut paired = Paired::open(home).unwrap();
    let keys = [2, 3].map(|number| {
        let key = || MacKey::generate().unwrap().public_key();
        let answer_key = key();
        let phone = NewPhone {
            name: Name::claimed("iPhone 15"),
            key: key(),
            answer_key: Some(answer_key),
            door: Hex([number; 16]),
        };
        let added = paired.add(&relay(), phone, at(0)).unwrap();
        assert_eq!(added, u32::from(number));
        paired.saw(added, at(0)).unwrap();
        answer_key
    });
    (state(home), keys)
}

#[test]
fn a_signed_answer_is_held_against_its_own_phones_key_and_this_macs() {
    let home = tempfile::tempdir().unwrap();
    let (mut state, [second, third]) = with_answer_keys(home.path());
    // Nobody is connected yet, so the Mac's key wasn't looked up.
    assert_eq!(state.signer(2).mac, None);
    let way = way();
    let mac = way.keys.mac.public_key().hash();
    state.way = Some(way);
    for (number, key) in [(2, second), (3, third)] {
        let signer = state.signer(number);
        assert_eq!(signer.key, Some(key), "phone {number}");
        assert_eq!(signer.mac, Some(mac), "phone {number}");
    }
}

#[test]
fn a_phone_without_an_answer_key_and_one_that_isnt_there_have_none() {
    let home = tempfile::tempdir().unwrap();
    let (state, _) = with_answer_keys(home.path());
    assert!(state.is_paired(1), "it's there, and has no answer key");
    for number in [0, 1, 4, u32::MAX] {
        assert_eq!(state.signer(number).key, None, "phone {number}");
    }
}

/// At once, also while it can't be taken out of the file.
#[test]
fn a_removed_phones_answer_key_counts_no_more() {
    for can_write in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let (mut state, [second, third]) = with_answer_keys(home.path());
        assert_eq!(state.signer(2).key, Some(second));
        may_write(home.path(), can_write);
        let removed = state.remove(2, oneshot::channel().0, at(0));
        let (its, others) = (state.signer(2).key, state.signer(3).key);
        may_write(home.path(), true);
        assert_eq!(removed.is_ok(), can_write);
        let is_in_the_file = state.paired.phones().iter().any(|p| p.number == 2);
        assert_eq!(is_in_the_file, !can_write);
        assert_eq!(its, None, "{can_write}");
        assert_eq!(others, Some(third), "{can_write}");
    }
}

/// `seconds` after the pairings here begin.
pub(super) fn at(seconds: i64) -> Timestamp {
    let start: Timestamp = "2026-12-24T18:00:00Z".parse().unwrap();
    start + SignedDuration::from_secs(seconds)
}

fn relay() -> RelayAddress {
    "relay.example".parse().unwrap()
}

pub(super) type Begins = oneshot::Receiver<Result<Begun, WontStart>>;

pub(super) fn start(typed: Option<Pass>) -> (Start, Begins) {
    let (done, begins) = oneshot::channel();
    let relay = relay();
    (Start { relay, typed, done }, begins)
}

fn not_begun(begins: Begins) -> String {
    let said = begins.blocking_recv().expect("an answer");
    said.err().expect("a refusal").to_string()
}

fn way() -> Way {
    Way {
        relay: relay(),
        pass: Pass(Hex([0xa1; 32])),
        keys: Keys {
            mac: MacKey::generate().unwrap(),
            place: PlaceKey::generate().unwrap(),
        },
    }
}

/// With a phone on channel 1 that asks since second 0, in this pairing.
pub(super) fn asking(home: &Path) -> (State, AttemptId) {
    let mut state = state(home);
    let (start, begins) = start(None);
    state.begin(start, way(), at(0));
    let begun = begins.blocking_recv().unwrap().expect("it's open");
    let secret = begun.code.secret;
    let who = state.opened(1, secret.door(), at(0));
    assert_eq!(who, Some(Expected::Pairing));
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "session.hello", "params": {
        "client": "forge-ios/test", "phone": 1,
        "pair": { "secret": secret.to_hex().to_string(), "name": "iPhone 15" } } });
    let key = MacKey::generate().unwrap().public_key();
    state.line(1, &hello.to_string(), key, at(0));
    assert!(matches!(state.asks(begun.id, at(0)), Ok(Ok(_))));
    (state, begun.id)
}

/// The timer may be late, so each call looks at the time itself. This one
/// was paired by the forged that runs.
#[test]
fn a_phone_that_comes_back_too_late_isnt_let_in() {
    let paired = |home: &Path| {
        let (mut state, id) = asking(home);
        state.confirm(id, true, at(0)).unwrap();
        state
    };
    let home = tempfile::tempdir().unwrap();
    assert!(paired(home.path()).came_in(1, at(29)));

    let home = tempfile::tempdir().unwrap();
    assert!(!paired(home.path()).came_in(1, at(30)));
    assert_eq!(Paired::open(home.path()).unwrap().phones(), []);

    let home = tempfile::tempdir().unwrap();
    let mut state = paired(home.path());
    let door = state.paired.phones()[0].door;
    assert_eq!(state.opened(2, door, at(30)), None);
}

/// And this one by a forged that stopped before it came back.
#[test]
fn a_phone_that_comes_back_too_late_after_a_restart_isnt_let_in() {
    let restarted = |home: &Path| {
        let (mut before, id) = asking(home);
        before.confirm(id, true, at(0)).unwrap();
        let mut state = state(home);
        state.doors_are_open(at(60));
        state
    };
    let home = tempfile::tempdir().unwrap();
    assert!(restarted(home.path()).came_in(1, at(89)));

    let home = tempfile::tempdir().unwrap();
    assert!(!restarted(home.path()).came_in(1, at(90)));
    assert_eq!(Paired::open(home.path()).unwrap().phones(), []);

    let home = tempfile::tempdir().unwrap();
    let mut state = restarted(home.path());
    let door = state.paired.phones()[0].door;
    assert_eq!(state.opened(1, door, at(90)), None);
}

#[test]
fn digits_arent_shown_once_the_time_is_up() {
    let home = tempfile::tempdir().unwrap();
    let (mut state, id) = asking(home.path());
    assert!(matches!(state.asks(id, at(119)), Ok(Ok(_))));
    assert!(!matches!(state.asks(id, at(120)), Ok(Ok(_))));
}

/// On the next connection channel 1 is another phone's, and a yes has the
/// new phone's door in it.
#[test]
fn an_answer_goes_with_the_connection_it_was_for() {
    for yes in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let (mut state, id) = asking(home.path());
        state.confirm(id, yes, at(1)).unwrap();
        state.cut();
        assert_eq!(state.look(at(1)).answers.len(), 0, "{yes}");
    }
}

/// Whoever wanted it left before there was a code: nobody would see who asks.
#[test]
fn a_pairing_nobody_waits_for_isnt_open() {
    let home = tempfile::tempdir().unwrap();
    let mut state = state(home.path());
    let (start, begins) = start(None);
    drop(begins);
    state.begin(start, way(), at(0));
    assert_eq!(state.look(at(0)).doors, []);
}

#[test]
fn of_two_that_want_to_start_the_first_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let mut state = state(home.path());
    let (first, begins) = start(None);
    state.ask_for(first);
    state.ask_for(start(None).0);
    assert_eq!(not_begun(begins), "a pairing is still open; try again");
    assert!(state.look(at(0)).starts, "the second still waits");
}

/// The pass may go between the question whether there's one and the start.
#[test]
fn without_a_pass_nothing_connects() {
    let needs = "relay.example takes a Mac by its pass, and none is kept for it here";
    let home = tempfile::tempdir().unwrap();
    let mut fresh = state(home.path());
    let (start, begins) = start(None);
    fresh.ask_for(start);
    run_errands(&mut fresh, home.path());
    assert!(fresh.take_ready().is_none());
    assert_eq!(not_begun(begins), needs);

    with_phones(home.path(), "relay.example", 1);
    let mut paired = state(home.path());
    pass::forget(&Store::files(home.path())).unwrap();
    assert!(matches!(paired.way(), Ok(None)), "it's looked up first");
    run_errands(&mut paired, home.path());
    let refused = paired.way().err().expect("no way there");
    assert_eq!(refused.to_string(), needs);
}

/// Its digits would be made of a key the Mac has no more.
#[test]
fn a_pairing_isnt_opened_with_keys_that_went_meanwhile() {
    for goes in [false, true] {
        let home = tempfile::tempdir().unwrap();
        with_phones(home.path(), "relay.example", 1);
        let mut state = state(home.path());
        let (start, begins) = start(None);
        state.ask_for(start);
        run_errands(&mut state, home.path());
        let (start, way) = state.take_ready().expect("its way is there");
        if goes {
            state.removed_now(1, at(0));
            run_errands(&mut state, home.path());
            Keys::read(&Store::files(home.path())).expect("not deleted under it");
        }
        state.begin(start, way, at(0));
        if goes {
            run_errands(&mut state, home.path());
            let gone = "the last phone was removed, and this Mac's keys with it; start again";
            assert_eq!(not_begun(begins), gone);
            Keys::read(&Store::files(home.path())).unwrap_err();
        } else {
            begins.blocking_recv().unwrap().expect("it's open");
        }
    }
}

/// The Mac's key, which can't be deleted until [`Stuck::comes_loose`].
struct Stuck(std::path::PathBuf);

impl Stuck {
    fn in_home(home: &Path) -> Self {
        let file = home.join("secrets/phone/mac-key");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        Self(file)
    }

    fn comes_loose(self) {
        std::fs::remove_dir(&self.0).unwrap();
        std::fs::write(&self.0, "left over").unwrap();
    }
}

/// After a minute, and not over and over.
#[test]
fn keys_that_cant_be_deleted_are_tried_again() {
    let home = tempfile::tempdir().unwrap();
    with_phones(home.path(), "relay.example", 1);
    let mut state = state(home.path());
    let stuck = Stuck::in_home(home.path());
    state.removed_now(1, at(0));
    run_errands(&mut state, home.path());
    assert_eq!(state.look(at(0)).until, Some(at(60)));
    assert!(!state.has_errand());
    assert!(state.next_errand(at(59)).is_none());

    // Still stuck: another minute.
    let store = Store::files(home.path());
    let again = state.next_errand(at(60)).expect("it's tried again");
    assert_eq!(state.look(at(60)).until, None, "it's being done");
    state.done(again.run(&store), at(60));
    assert!(state.next_errand(at(119)).is_none());

    stuck.comes_loose();
    let again = state.next_errand(at(120)).expect("it's tried again");
    state.done(again.run(&store), at(120));
    assert_eq!(store.get("phone/mac-key").unwrap(), None);
    assert!(state.next_errand(at(600)).is_none(), "they're gone");
    assert_eq!(state.look(at(600)).until, None);
}

/// forged stopped after the last phone was removed, and before its keys went.
#[test]
fn a_forged_that_starts_again_deletes_the_keys_that_were_left() {
    let home = tempfile::tempdir().unwrap();
    let mut never_paired = state(home.path());
    assert!(never_paired.next_errand(at(0)).is_none());

    with_phones(home.path(), "relay.example", 1);
    let mut paired = state(home.path());
    assert!(paired.next_errand(at(0)).is_none(), "its phone needs them");
    paired.removed_now(1, at(0));
    drop(paired);
    Keys::read(&Store::files(home.path())).expect("they were left");

    let mut again = state(home.path());
    assert!(again.has_errand());
    run_errands(&mut again, home.path());
    let store = Store::files(home.path());
    for account in ["phone/mac-key", "phone/place-key"] {
        assert_eq!(store.get(account).unwrap(), None, "{account}");
    }
}

/// The relay took it, but forged couldn't connect with it again.
#[test]
fn a_typed_pass_that_cant_be_kept_opens_no_pairing() {
    let home = tempfile::tempdir().unwrap();
    let mut state = state(home.path());
    let (start, begins) = start(Some(way().pass));
    state.ask_for(start);
    run_errands(&mut state, home.path());
    let (start, way) = state.take_ready().expect("its way is there");
    std::fs::create_dir(home.path().join("secrets/phone/relay-pass")).unwrap();
    state.begin(start, way, at(0));
    run_errands(&mut state, home.path());
    let why = not_begun(begins);
    assert!(why.starts_with("the secret's file: "), "{why}");
    assert_eq!(state.look(at(0)).doors, []);
    Keys::read(&Store::files(home.path())).unwrap_err();
}

/// What nobody needs is gone by the time you hear that no pairing came of it.
#[test]
fn that_no_pairing_came_is_said_once_the_keys_are_gone() {
    let home = tempfile::tempdir().unwrap();
    let mut state = state(home.path());
    let (start, mut begins) = start(Some(way().pass));
    state.ask_for(start);
    run_errands(&mut state, home.path());
    let (start, _) = state.take_ready().expect("its way is there");
    state.failed(start, WontStart::PassRefused(relay()));
    assert!(begins.try_recv().is_err(), "the keys are still there");
    run_errands(&mut state, home.path());
    Keys::read(&Store::files(home.path())).unwrap_err();
    assert_eq!(not_begun(begins), "relay.example refused the pass");
}
