//! What the lock and the state do by themselves, with no link beside them.

use super::*;
use crate::phone::tests::with_phones;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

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

fn state(home: &Path) -> State {
    let paired = Paired::open(home).unwrap();
    State::new(Store::files(home), paired, "studio".into())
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
    let shared = Shared::new(state(home.path()), Arc::clone(&clock) as Arc<dyn Clock>);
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
    let may_write = |mode| {
        std::fs::set_permissions(home.path(), Permissions::from_mode(mode)).unwrap();
    };
    let now = "2026-12-24T18:00:00Z".parse().unwrap();
    let mut state = state(home.path());
    // It can't be removed while nothing can be written. It came in before,
    // so that alone wouldn't keep it out.
    may_write(0o500);
    let before = state.came_in(1, now);
    state.ended(Over::NotBack(1));
    let after = state.came_in(1, now);
    may_write(0o700);
    assert!(before, "it's let in as long as it's to stay");
    assert!(!after, "it was let in");
    assert!(!state.came_in(1, now));
    assert_eq!(Paired::open(home.path()).unwrap().phones(), []);
}
