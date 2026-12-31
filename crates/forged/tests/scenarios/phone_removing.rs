//! `phone.status` and `phone.remove` through forged's socket and a relay on
//! this Mac (docs/spec-relay.md §4.6, §5.9): the Mac's alone, and a phone
//! that's removed stays out. Every key, pass and address is made here.

use crate::harness::{Daemon, WAIT, call, eventually, post, rpc};
use crate::phone_pairing::{PASS, paired_as, paired_phone};
use forge_phone::link::LinkError;
use forge_phone::relay::Why;
use forge_proto::{PhoneRemoved, PhoneStatus, code, method, notify};
use forge_testkit::fake_phone::{Connected, PhoneError};
use forge_testkit::relay::Relay;
use serde_json::{Value, json};
use tokio::time::timeout;

/// What a phone is sent until it's cut off, and how that ended.
async fn until_cut_off(phone: &mut Connected) -> (Vec<Value>, PhoneError) {
    let mut sent = Vec::new();
    loop {
        match timeout(WAIT, phone.next_event()).await.expect("in time") {
            Ok(note) => sent.push(note),
            Err(ended) => return (sent, ended),
        }
    }
}

fn is_shut_out(ended: &PhoneError) -> bool {
    matches!(ended, PhoneError::Link(LinkError::Closed(Why::Door)))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_can_neither_list_the_phones_nor_change_anything_of_them() {
    let mut d = Daemon::start([]).await;
    let relay = Relay::start(&[PASS]).await;
    let mut phone = paired_phone(&d, &relay).await.connect().await.expect("in");
    for (name, params) in [
        (method::PHONE_STATUS, json!({})),
        (method::PHONE_REMOVE, json!({ "number": 1 })),
        (method::PHONE_REMOVE, json!({ "number": 2 })),
        (method::PHONE_SET, json!({ "signed_answers": false })),
        (method::PHONE_SET, json!({ "signed_answers": true })),
    ] {
        let refused = phone.call(name, params).await;
        let Err(PhoneError::Refused { code, message }) = refused else {
            panic!("{name} wasn't refused: {refused:?}");
        };
        assert_eq!(code, code::FORBIDDEN, "{name}");
        assert_eq!(message, format!("a phone can't call `{name}`"));
    }
    let status: PhoneStatus = call(&d.client().await, method::PHONE_STATUS, json!({})).await;
    let phones: Vec<(u32, bool)> = status
        .phones
        .iter()
        .map(|p| (p.number, p.is_here))
        .collect();
    assert_eq!(phones, [(1, true)], "it's still paired");
    assert!(status.signed_answers, "nor is the switch another");
    d.stop().await;
}

/// It follows a chat as it's removed, and what's written after that isn't
/// sent. Nor is it let in by the forged that comes after this one.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_phone_gets_no_more_events_and_stays_out() {
    let mut d = Daemon::start([]).await;
    let relay = Relay::start(&[PASS]).await;
    let phone = paired_phone(&d, &relay).await;
    let mut connected = phone.connect().await.expect("in");
    let follow = json!({ "deltas": true });
    connected
        .call(method::SUBSCRIBE, follow)
        .await
        .expect("followed");
    let client = d.client().await;
    post(&client, "all", "Before.").await;
    let before = timeout(WAIT, connected.next_event()).await;
    let before = before.expect("in time").expect("an event");
    assert_eq!(before["method"], notify::EVENT);
    assert!(before.to_string().contains("Before."), "{before}");

    let missing = client.call::<_, Value>(method::PHONE_REMOVE, json!({ "number": 7 }));
    let missing = rpc(missing.await.expect_err("there's none"));
    assert_eq!(missing.code, code::NOT_FOUND);
    assert_eq!(missing.message, "phone 7 isn't paired");
    connected
        .call(method::PING, json!({}))
        .await
        .expect("nothing changed");

    let gone: PhoneRemoved = call(&client, method::PHONE_REMOVE, json!({ "number": 1 })).await;
    assert_eq!(gone.name, "iPhone 15");
    assert_eq!(gone.unfinished, []);
    post(&client, "all", "After.").await;
    let (sent, ended) = until_cut_off(&mut connected).await;
    let is_told = sent.iter().any(|note| note.to_string().contains("After."));
    assert!(!is_told, "{sent:?}");
    assert!(
        matches!(ended, PhoneError::Link(LinkError::Closed(_))),
        "{ended:?}"
    );
    phone.connect().await.expect_err("it's shut out");

    let another = paired_as(2, &d, &relay).await;
    d.restart().await;
    eventually("the other one is let in", async || {
        another.connect().await.ok()
    })
    .await;
    phone.connect().await.expect_err("still");
    d.stop().await;
}

/// Its door is closed while another phone keeps the place open.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_phones_door_is_closed_beside_another_phones() {
    let mut d = Daemon::start([]).await;
    let relay = Relay::start(&[PASS]).await;
    let one = paired_phone(&d, &relay).await;
    let two = paired_as(2, &d, &relay).await;
    let mut its = one.connect().await.expect("in");
    let client = d.client().await;
    let _: PhoneRemoved = call(&client, method::PHONE_REMOVE, json!({ "number": 1 })).await;
    let (_, ended) = until_cut_off(&mut its).await;
    assert!(is_shut_out(&ended), "{ended:?}");
    let refused = one.connect().await.expect_err("it's shut out");
    assert!(is_shut_out(&refused), "{refused:?}");
    two.connect().await.expect("the other one is let in");
    d.stop().await;
}
