//! A Mac that slept: its clock went on, and its timers didn't
//! (docs/spec-relay.md §3.4, §5.2).

use super::*;
use crate::phone::awake::LATE;
use crate::phone::keys::Keys;
use forge_phone::link::MacLink;
use forge_proto::PhoneConnection;

impl Mac {
    /// Start again as a forged that notices sleep, as every real one does.
    async fn may_sleep(&mut self) {
        self.late = LATE;
        self.restart(Within::default()).await;
    }
}

/// When the connection there is now was made, by the Mac's clock.
async fn connected_since(mac: &Mac) -> i64 {
    soon(
        async || match mac.daemon.phones.listed().await.unwrap().connection {
            PhoneConnection::Connected { since_ms } => Some(since_ms),
            _ => None,
        },
    )
    .await
}

/// The old one looks open still, as the relay answers its pings.
#[tokio::test]
async fn a_mac_that_slept_connects_again_and_its_phones_come_back() {
    let mut mac = Mac::new().await;
    let phone = mac.paired().await;
    mac.may_sleep().await;
    let before = connected_since(&mac).await;
    let mut its = soon(async || phone.connect().await.ok()).await;

    mac.later(3600);
    let ended = timeout(SOON, its.next_event()).await.expect("it's cut off");
    assert!(matches!(ended, Err(PhoneError::Link(_))), "{ended:?}");
    soon(async || phone.connect().await.ok()).await;
    assert_eq!(connected_since(&mac).await, before + 3_600_000);
}

/// Short ones add up to more than the 30 seconds it has to wait, and took no
/// time of those.
#[tokio::test]
async fn sleep_before_another_mac_came_doesnt_shorten_the_wait_after_it() {
    let mut mac = Mac::new().await;
    let phone = mac.paired().await;
    mac.may_sleep().await;
    let mut its = soon(async || phone.connect().await.ok()).await;
    for _ in 0..4 {
        mac.later(9);
        // The link has seen the time once this is answered.
        its.call(method::PING, json!({})).await.unwrap();
    }
    let keys = Keys::read(&Store::files(mac.home.path())).unwrap();
    let copy = MacLink::connect(&mac.relay.named(), "a test", &PASS, &keys.place).await;
    let (mut copy, _outbox) = copy.expect("the relay can't tell them apart");
    soon(async || {
        let status = mac.daemon.phones.listed().await.unwrap();
        status.another_mac_ms
    })
    .await;
    let thrown_out = timeout(Duration::from_millis(300), copy.next()).await;
    assert!(thrown_out.is_err(), "{thrown_out:?}");
}

/// It had 30 seconds to wait for another Mac at its place, and slept through
/// them. Nobody rings: its own timer sees that, within 5 seconds.
#[tokio::test]
async fn a_mac_that_slept_while_it_waited_connects_at_once() {
    let mut mac = Mac::new().await;
    mac.paired().await;
    mac.may_sleep().await;
    let before = connected_since(&mac).await;
    let keys = Keys::read(&Store::files(mac.home.path())).unwrap();
    let copy = MacLink::connect(&mac.relay.named(), "a test", &PASS, &keys.place).await;
    let _copy = copy.expect("the relay can't tell them apart");
    soon(async || {
        let status = mac.daemon.phones.listed().await.unwrap();
        status.another_mac_ms
    })
    .await;
    mac.clock.0.fetch_add(60_000, Ordering::SeqCst);
    assert_eq!(connected_since(&mac).await, before + 60_000);
}
