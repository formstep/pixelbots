//! A door that somebody has without its phone's key (docs/spec-relay.md
//! §5.7): it stays open for the phone, whatever they do there.

use super::*;
use forge_proto::PhoneFailed;

/// Come in by the door of `phone` with another key, and be refused.
async fn a_stranger_tries(phone: &FakePhone) {
    let refused = async {
        let key = Arc::new(MacKey::generate().unwrap());
        let mut link = PhoneLink::connect(phone.way(), "a stranger", key).await?;
        link.next_line().await
    };
    let refused = timeout(SOON, refused).await.expect("it's refused");
    refused.expect_err("without the key nobody gets in");
}

/// Onur decided so (#206): nobody who has a door can lock its phone out, nor
/// have the relay cut the Mac off for all it closes (#259).
#[tokio::test]
async fn a_phone_gets_in_after_hundreds_of_failures_by_its_own_door() {
    const TRIES: u32 = 620;
    let mac = Mac::new().await;
    let phone = mac.paired().await;
    for _ in 0..TRIES {
        a_stranger_tries(&phone).await;
    }
    let connected = timeout(SOON, phone.connect()).await;
    let mut connected = connected.expect("at once").expect("it's let in");
    connected.call(method::PING, json!({})).await.unwrap();

    // The last may still be on its way. That the phone came in hides none.
    let listed = async || {
        let failed = mac.daemon.phones.listed().await.unwrap().failed;
        let is_all = failed.first().is_some_and(|its| its.times >= TRIES);
        is_all.then_some(failed)
    };
    let all = PhoneFailed {
        number: 1,
        times: TRIES,
        last_ms: mac.clock.now_ms(),
    };
    assert_eq!(soon(listed).await, [all]);
}

/// The relay says that it left, and nothing else.
#[tokio::test]
async fn a_connection_that_breaks_off_before_tls_is_counted() {
    let mac = Mac::new().await;
    let phone = mac.paired().await;
    let before_its_end = timeout(Duration::from_millis(100), mute(phone.way())).await;
    before_its_end.expect_err("it has 10 seconds");
    soon(async || {
        let failures = mac.shared().with(|state, _| state.failures()).await;
        (failures == 1).then_some(())
    })
    .await;
}
