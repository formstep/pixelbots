//! Which ends of a channel count as a handshake that failed by a phone's
//! door (docs/spec-relay.md §5.7): each that somebody at the other end
//! brings about before the phone's key is proven, and no other.

use super::*;
use crate::phone::pairing::AttemptId;

impl Near {
    /// How many are counted, by whichever phone's door.
    async fn failures(&self) -> u32 {
        let shared = &self.connection.shared;
        shared.with(|state, _| state.failures()).await
    }

    /// How many failed by the pairing door.
    async fn pairing_failures(&self) -> u32 {
        let shared = &self.connection.shared;
        shared.with(|state, _| state.pairing_failures()).await
    }

    /// Somebody has the door and not the key.
    fn has_another_key(&mut self) {
        let mac = self.connection.way.keys.mac.public_key().hash();
        let key = Arc::new(MacKey::generate().unwrap());
        self.phone = Channel::phone(mac, key).unwrap();
    }

    /// Shake hands as far as the phone's end sees, which is done first.
    async fn shakes_hands(&mut self) {
        self.phone_sends().await;
        while !self.phone.is_open() {
            self.phone_takes().await;
        }
        self.phone_sends().await;
    }

    /// Say hello on channel 1, which is open.
    async fn is_in(&mut self) {
        let said = self.hears(HELLO).await;
        assert!(said.contains("studio"), "{said}");
    }
}

/// Another key, no TLS at all, and nothing for 10 seconds: its own task ends
/// each.
#[tokio::test]
async fn a_handshake_that_fails_or_takes_too_long_counts() {
    for what in ["another key", "no TLS", "nothing"] {
        let mut near = Near::new().await;
        near.connection.opened(1, DOOR).await;
        match what {
            "another key" => {
                near.has_another_key();
                near.shakes_hands().await;
            }
            "no TLS" => near.connection.piece(1, b"GET /".to_vec()).await,
            _ => tokio::time::pause(),
        }
        assert!(near.closes().await.contains(&1), "{what}");
        assert_eq!(near.failures().await, 1, "{what}");
    }
}

/// The link ends these.
#[tokio::test]
async fn whoever_leaves_or_is_replaced_before_it_proved_a_key_counts() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    near.connection.opened(2, DOOR).await;
    assert_eq!(near.failures().await, 1, "a newer connection came");
    near.connection.channels.end(2, End::Left).await;
    assert_eq!(near.failures().await, 2, "it left");
    near.connection.opened(1, DOOR).await;
    while near.channels() == [1] {
        near.connection.piece(1, vec![0x16]).await;
    }
    assert_eq!(near.failures().await, 3, "it sent too much");
}

/// Until then it's a failed handshake, and the log has a limit for those.
#[tokio::test]
async fn sending_too_much_has_a_warning_of_its_own_only_once_the_key_is_proven() {
    for is_proven in [false, true] {
        let mut near = Near::new().await;
        let log = crate::log::InMemory::default();
        let to = log.clone();
        let secrets = near.connection.daemon.cfg.secrets.clone();
        let subscriber = crate::log::subscriber(move || to.clone(), secrets);
        let _logging = tracing::subscriber::set_default(subscriber);
        near.connection.opened(1, DOOR).await;
        if is_proven {
            near.is_in().await;
        }
        while near.channels() == [1] {
            near.connection.piece(1, vec![0x16]).await;
        }
        let said = log.text();
        let warned = "a phone's channel was closed: it sent too much at once number=1";
        assert_eq!(said.contains(warned), is_proven, "{said}");
        assert_eq!(near.failures().await, u32::from(!is_proven));
    }
}

/// The relay's word that it left may come before the link sees that its task
/// is done.
#[tokio::test]
async fn one_that_failed_and_then_left_counts_once() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    near.has_another_key();
    near.shakes_hands().await;
    let close = async {
        while near.connection.queue.recv().await != Some(Out::Say(FromMac::Close { ch: 1 })) {}
    };
    timeout(SOON, close).await.expect("its task ends");
    near.connection.channels.end(1, End::Left).await;
    assert_eq!(near.failures().await, 1);
}

/// What ends it after that is no handshake's failure.
#[tokio::test]
async fn a_phone_that_proved_its_key_never_counts() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    near.is_in().await;
    near.connection.channels.end(1, End::Left).await;

    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    near.is_in().await;
    near.connection.opened(2, DOOR).await;
    assert_eq!(near.failures().await, 0, "it was replaced");
    near.connection.channels.end_all().await;

    // Neither what isn't TLS nor a hello that never came. That one is last:
    // it pauses the time, and connecting to a relay then is soon too late.
    for says_nothing in [false, true] {
        let mut near = Near::new().await;
        near.connection.opened(1, DOOR).await;
        near.shakes_hands().await;
        let is_here = async {
            while !near.connection.shared.here.has(1) {
                sleep(Duration::from_millis(1)).await;
            }
        };
        timeout(SOON, is_here).await.expect("its key is proven");
        if says_nothing {
            tokio::time::pause();
        } else {
            near.connection.piece(1, b"GET /".to_vec()).await;
        }
        assert!(near.closes().await.contains(&1));
        assert_eq!(near.failures().await, 0, "{says_nothing}");
    }
}

/// The Mac's own connection went, or the Mac slept, or forged stops.
#[tokio::test]
async fn what_the_mac_ends_itself_doesnt_count() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    near.connection.channels.end_all().await;
    assert_eq!(near.failures().await, 0, "its connection went");

    near.connection.opened(1, DOOR).await;
    near.connection.shared.leaving.cancel();
    assert_eq!(near.closes().await, [1]);
    assert_eq!(near.failures().await, 0, "forged stops");
}

/// It's cut off in the middle of its handshake.
#[tokio::test]
async fn a_removed_phone_doesnt_count() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    let shared = Arc::clone(&near.connection.shared);
    let remove = |state: &mut State, now| state.remove(1, oneshot::channel().0, now);
    shared.with(remove).await.unwrap();
    let look = shared.look().await;
    near.connection.heed(look).await;
    assert_eq!(near.channels(), [0; 0]);
    assert_eq!(near.failures().await, 0);
}

/// Open a pairing: its id and its door.
async fn pairing(near: &Near) -> (AttemptId, Id) {
    let (done, begun) = oneshot::channel();
    let start = Start {
        relay: near.connection.way.relay.clone(),
        typed: None,
        done,
    };
    let way = near.connection.way.clone();
    let open = move |state: &mut State, now| state.begin(start, way, now);
    near.connection.shared.with(open).await;
    let begun = begun.await.unwrap().expect("open");
    (begun.id, begun.code.secret.door())
}

/// Each that somebody at the other end brings about, whether its task ends
/// it or the link. What's told of it has its limit in the state's log, and
/// there's no line beside that.
#[tokio::test]
async fn a_handshake_that_fails_at_the_pairing_door_is_told_the_state() {
    let mut near = Near::new().await;
    let log = crate::log::InMemory::default();
    let to = log.clone();
    let secrets = near.connection.daemon.cfg.secrets.clone();
    let subscriber = crate::log::subscriber(move || to.clone(), secrets);
    let _logging = tracing::subscriber::set_default(subscriber);
    let (_, door) = pairing(&near).await;
    near.connection.opened(1, door).await;
    near.connection.opened(2, door).await;
    assert_eq!(near.pairing_failures().await, 1, "a newer connection came");
    near.connection.piece(2, b"GET /".to_vec()).await;
    near.connection.out.clear();
    assert!(near.closes().await.contains(&2));
    assert_eq!(near.pairing_failures().await, 2, "it spoke no TLS");
    near.connection.opened(3, door).await;
    near.connection.channels.end(3, End::Left).await;
    assert_eq!(near.pairing_failures().await, 3, "it left");
    near.connection.opened(4, door).await;
    while near.channels() == [4] {
        near.connection.piece(4, vec![0x16]).await;
    }
    assert_eq!(near.pairing_failures().await, 4, "it sent too much");
    let said = log.text();
    assert!(!said.contains("a phone's channel was closed"), "{said}");

    // Last, as the time stands still from here.
    let mut near = Near::new().await;
    let (_, door) = pairing(&near).await;
    near.connection.opened(1, door).await;
    tokio::time::pause();
    assert!(near.closes().await.contains(&1));
    assert_eq!(near.pairing_failures().await, 1, "it said nothing");
}

/// It proved a key, or the Mac's connection went, forged stops, or you ended
/// the pairing.
#[tokio::test]
async fn what_ends_otherwise_at_the_pairing_door_is_no_failed_handshake() {
    let mut near = Near::new().await;
    let (_, door) = pairing(&near).await;
    near.connection.opened(1, door).await;
    near.shakes_hands().await;
    let is_proven = async {
        while !near.connection.channels.is_proven(1) {
            sleep(Duration::from_millis(1)).await;
        }
    };
    timeout(SOON, is_proven).await.expect("any key will do");
    near.connection.channels.end(1, End::Left).await;
    assert_eq!(near.pairing_failures().await, 0, "its key is proven");

    let mut near = Near::new().await;
    let (id, door) = pairing(&near).await;
    near.connection.opened(1, door).await;
    near.connection.channels.end_all().await;
    assert_eq!(near.pairing_failures().await, 0, "the connection went");
    near.connection.opened(1, door).await;
    let no = move |state: &mut State, now| state.confirm(id, false, now).map(drop);
    near.connection.shared.with(no).await.unwrap();
    let look = near.connection.shared.look().await;
    near.connection.heed(look).await;
    assert_eq!(near.channels(), [0; 0]);
    assert_eq!(near.pairing_failures().await, 0, "you ended the pairing");

    let mut near = Near::new().await;
    let (_, door) = pairing(&near).await;
    near.connection.opened(1, door).await;
    near.connection.shared.leaving.cancel();
    assert_eq!(near.closes().await, [1]);
    assert_eq!(near.pairing_failures().await, 0, "forged stops");
}

/// Whoever has the code may try as often as they like for its 2 minutes.
#[tokio::test]
async fn the_pairing_door_doesnt_count() {
    let mut near = Near::new().await;
    let (_, door) = pairing(&near).await;
    near.connection.opened(1, door).await;
    near.connection.opened(2, door).await;
    near.connection.piece(2, b"GET /".to_vec()).await;
    assert_eq!(near.channels(), [2]);
    near.connection.out.clear();
    assert!(near.closes().await.contains(&2));
    assert_eq!(near.failures().await, 0);
}
