//! A phone you remove, and what the Mac says of its phones, through a relay
//! (docs/spec-relay.md §4.6, §5.9).

use super::*;
use crate::phone::keys::Keys;
use forge_phone::link::MacLink;
use forge_proto::{PhoneConnection, PhoneStatus, PhoneUnfinished};
use tokio::time::pause;

impl Mac {
    async fn listed(&self) -> PhoneStatus {
        self.daemon.phones.listed().await.unwrap()
    }

    /// The status, once it's as `is_so` says.
    async fn stands(&self, is_so: impl Fn(&PhoneStatus) -> bool) -> PhoneStatus {
        soon(async || Some(self.listed().await).filter(|status| is_so(status))).await
    }

    fn file_of(&self, account: &str) -> std::path::PathBuf {
        self.home.path().join("secrets/phone").join(account)
    }
}

fn is_connected(status: &PhoneStatus) -> bool {
    matches!(status.connection, PhoneConnection::Connected { .. })
}

fn is_away(status: &PhoneStatus) -> bool {
    matches!(status.connection, PhoneConnection::Away { .. })
}

/// It's cut off where it is and isn't let in again; the other one stays.
#[tokio::test]
async fn a_removed_phone_is_cut_off_and_the_other_stays() {
    let mac = Mac::new().await;
    let (one, two) = (mac.paired_as(1).await, mac.paired_as(2).await);
    // Those they were paired on are gone.
    mac.stands(|status| status.phones.iter().all(|phone| !phone.is_here))
        .await;
    let mut its = one.connect().await.unwrap();
    let mut other = two.connect().await.unwrap();
    let status = mac
        .stands(|status| status.phones.iter().all(|phone| phone.is_here))
        .await;
    assert!(is_connected(&status), "{status:?}");
    assert_eq!(status.relay, Some(mac.relay.named().to_string()));

    let removed = mac.daemon.phones.remove(1).await.unwrap();
    assert_eq!(removed.name, "iPhone 15");
    assert_eq!(removed.unfinished, []);
    let ended = timeout(SOON, its.next_event()).await.expect("it's cut off");
    let by_its_door = matches!(ended, Err(PhoneError::Link(LinkError::Closed(Why::Door))));
    assert!(by_its_door, "{ended:?}");
    let refused = one.connect().await.unwrap_err();
    let has_no_door = matches!(refused, PhoneError::Link(LinkError::Closed(Why::Door)));
    assert!(has_no_door, "{refused:?}");

    other.call(method::PING, json!({})).await.unwrap();
    assert_eq!(mac.numbers(), [(2, true)]);
    assert!(mac.has_keys(), "phone 2 knows them");
    let left: Vec<u32> = mac.listed().await.phones.iter().map(|p| p.number).collect();
    assert_eq!(left, [2]);
}

#[tokio::test]
async fn with_the_last_phone_go_the_keys_and_the_connection() {
    let mac = Mac::new().await;
    let phone = mac.paired().await;
    let missing = mac.daemon.phones.remove(2).await.unwrap_err();
    assert_eq!(missing.code, code::NOT_FOUND);
    assert_eq!(missing.message, "phone 2 isn't paired");
    phone.connect().await.unwrap();

    let removed = mac.daemon.phones.remove(1).await.unwrap();
    assert_eq!(removed.unfinished, []);
    assert!(!mac.has_keys(), "it's said once they're gone");
    let status = mac.listed().await;
    assert_eq!(status.connection, PhoneConnection::Off);
    assert_eq!(status.phones, []);
    // Its place isn't there any more, or has no Mac.
    phone.connect().await.unwrap_err();
}

/// No relay is needed to shut a phone out.
#[tokio::test]
async fn a_phone_is_removed_while_the_relay_is_away() {
    let mut mac = Mac::new().await;
    mac.paired_as(1).await;
    mac.paired_as(2).await;
    // Another one, at another port: nobody answers where the first was.
    mac.relay = Relay::start(&[PASS]).await;
    let status = mac.stands(is_away).await;
    assert_eq!(status.unfinished, []);
    let removed = mac.daemon.phones.remove(1).await.unwrap();
    let untold = [PhoneUnfinished::Relay { number: 1 }];
    assert_eq!(removed.unfinished, untold);
    assert_eq!(mac.listed().await.unfinished, untold);
    assert_eq!(mac.numbers(), [(2, true)]);
}

/// Once the relay is back it hears of it, and that's no longer left to do.
#[tokio::test]
async fn a_relay_thats_back_hears_of_the_removal() {
    let mac = Mac::new().await;
    let (one, _two) = (mac.paired_as(1).await, mac.paired_as(2).await);
    let remove = |state: &mut State, now| {
        // As it is when the connection is lost just before.
        state.cut();
        state.lost(&LinkError::Lost, now);
        state.remove(1, oneshot::channel().0, now).unwrap();
        state.unfinished()
    };
    let unfinished = mac.shared().with(remove).await;
    assert_eq!(unfinished, [PhoneUnfinished::Relay { number: 1 }]);
    mac.relay.cut();
    mac.stands(|status| status.unfinished.is_empty()).await;
    one.connect().await.unwrap_err();
}

#[tokio::test]
async fn keys_that_cant_be_deleted_are_said_until_they_are() {
    let mac = Mac::new().await;
    let phone = mac.paired().await;
    let key = mac.file_of("mac-key");
    std::fs::remove_file(&key).unwrap();
    std::fs::create_dir(&key).unwrap();
    let removed = mac.daemon.phones.remove(1).await.unwrap();
    assert_eq!(removed.unfinished, [PhoneUnfinished::Keys]);
    assert_eq!(mac.listed().await.unfinished, [PhoneUnfinished::Keys]);
    assert_eq!(mac.numbers(), [], "the phone is out all the same");
    phone.connect().await.unwrap_err();

    std::fs::remove_dir(&key).unwrap();
    std::fs::write(&key, "left over").unwrap();
    mac.later(60);
    mac.stands(|status| status.unfinished.is_empty()).await;
    assert!(!mac.has_keys());
}

/// Nobody deletes them here, as while a Keychain waits for you.
#[tokio::test]
async fn a_removal_doesnt_wait_for_the_keys_for_ever() {
    let mut mac = Mac::new().await;
    mac.paired().await;
    mac.keeping.abort();
    let _ = (&mut mac.keeping).await;
    pause();
    let removed = timeout(Duration::from_secs(60), mac.daemon.phones.remove(1)).await;
    let removed = removed.expect("it waits for ever").unwrap();
    assert_eq!(removed.unfinished, [PhoneUnfinished::Keys]);
}

/// One with a copy of this Mac's keys.
#[tokio::test]
async fn another_mac_at_this_macs_place_is_said() {
    let mac = Mac::new().await;
    mac.paired().await;
    assert_eq!(mac.stands(is_connected).await.another_mac_ms, None);
    let keys = Keys::read(&Store::files(mac.home.path())).unwrap();
    let copy = MacLink::connect(&mac.relay.named(), "a test", &PASS, &keys.place).await;
    let _copy = copy.expect("the relay can't tell them apart");
    let status = mac.stands(|status| status.another_mac_ms.is_some()).await;
    assert!(is_away(&status), "it doesn't throw the other out at once");
    assert_eq!(status.another_mac_ms, Some(mac.clock.now_ms()));
}

/// It says so in place of a list.
#[tokio::test]
async fn a_phone_toml_that_doesnt_read_is_said() {
    let broken = |home: &Path| {
        let file = home.join("phone.toml");
        std::fs::write(&file, "relay = 5\n").unwrap();
        std::fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
    };
    let mac = Mac::with(broken).await;
    let said = "phone.toml doesn't read at line 1";
    assert_eq!(why(mac.daemon.phones.listed().await), said);
    assert_eq!(why(mac.daemon.phones.remove(1).await), said);
}
