//! A forged that stops leaves its phones and the relay properly, and doesn't
//! wait for either for long (docs/spec-relay.md §4.2, §5.2).

use super::*;
use forge_phone::Error;
use tokio::time::pause;

impl Mac {
    /// forged stops as for `daemon.restart`, with no run to wait for.
    async fn drains(&mut self) {
        // What serves the phones may not have had its first turn yet.
        let serving = &self.daemon.phones.serving;
        soon(async || (!serving.is_empty()).then_some(())).await;
        let drained = self.daemon.drain(Duration::ZERO);
        timeout(SOON, drained).await.expect("it stops");
        let served = timeout(Duration::ZERO, &mut self.keeping).await;
        served.expect("nothing goes on").unwrap();
    }
}

#[tokio::test]
async fn a_forged_that_stops_ends_its_phones_connections_as_tls_does() {
    let mut mac = Mac::new().await;
    let phones = [mac.paired_as(1).await, mac.paired_as(2).await];
    let mut ends = Vec::new();
    for phone in &phones {
        let mut its = phone.connect().await.unwrap();
        ends.push(tokio::spawn(async move { its.next_event().await }));
    }
    mac.drains().await;
    for ended in ends {
        let ended = timeout(SOON, ended).await.unwrap().unwrap();
        let is_clean = matches!(
            ended,
            Err(PhoneError::Link(LinkError::Channel(Error::Closed)))
        );
        assert!(is_clean, "{ended:?}");
    }
    // The relay was left too, and nobody connects to it again.
    let refused = phones[0].connect().await.unwrap_err();
    let is_left = matches!(refused, PhoneError::Link(LinkError::Closed(Why::NoMac)));
    assert!(is_left, "{refused:?}");
}

#[tokio::test]
async fn a_forged_that_stops_doesnt_wait_for_a_relay_that_says_nothing() {
    let (mut mac, _silent) = by_a_silent_relay().await;
    let began = Instant::now();
    mac.drains().await;
    // It would wait 10 seconds for an answer.
    assert!(began.elapsed() < Duration::from_secs(4));
}

/// Whatever keeps the phones from being left.
#[tokio::test]
async fn a_forged_that_stops_doesnt_wait_for_its_phones_for_ever() {
    let mac = Mac::new().await;
    let serving = &mac.daemon.phones.serving;
    let hangs = tokio::spawn(serving.track_future(std::future::pending::<()>()));
    pause();
    let left = timeout(Duration::from_secs(60), mac.daemon.phones.leave()).await;
    left.expect("it waits for ever");
    hangs.abort();
}

#[tokio::test]
async fn a_forged_without_a_phone_stops_at_once() {
    let mut mac = Mac::new().await;
    let began = Instant::now();
    mac.drains().await;
    assert!(began.elapsed() < Duration::from_secs(4));
}
