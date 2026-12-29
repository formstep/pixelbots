//! A phone that you said yes to and that has to come back by its own door,
//! also after a restart (docs/spec-relay.md §4.5, step 7).

use super::*;

#[tokio::test]
async fn a_phone_that_doesnt_come_back_is_removed_again() {
    let mut mac = Mac::new().await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    let yes = mac.yes(&started.id);
    let phone = asking.wait().await.unwrap();
    mac.later(29);
    assert_eq!(mac.numbers(), [(1, false)]);
    mac.later(1);
    assert_eq!(
        why(came_of(yes).await),
        "the phone didn't come back; start again"
    );
    assert_eq!(mac.numbers(), []);
    phone.connect().await.unwrap_err();
    mac.noticed.try_recv().unwrap_err();
    assert!(!mac.has_keys());
}

#[tokio::test]
async fn a_phone_that_cant_be_removed_is_shut_out_and_tried_again() {
    let mac = Mac::new().await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    let yes = mac.yes(&started.id);
    let phone = asking.wait().await.unwrap();
    mac.may_write(false);
    mac.later(30);
    // The relay has its door no more, whatever forged would say to it.
    let shut_out = async || match phone.connect().await.unwrap_err() {
        PhoneError::Link(LinkError::Closed(Why::Door)) => Some(()),
        _ => None,
    };
    soon(shut_out).await;
    assert_eq!(mac.numbers(), [(1, false)]);
    assert!(!yes.is_finished(), "it isn't said before it's done");
    let refused = why(mac.start().await.map(|started| started.id));
    assert_eq!(
        refused,
        "the phone that didn't come back can't be removed yet; try again"
    );
    // Tried again by itself, a second later: nothing else happens now.
    sleep(Duration::from_millis(100)).await;
    mac.may_write(true);
    assert_eq!(
        why(came_of(yes).await),
        "the phone didn't come back; start again"
    );
    assert_eq!(mac.numbers(), []);
}

/// Said to be paired, it would be removed by a forged that starts again.
#[tokio::test]
async fn a_phone_isnt_paired_before_its_coming_is_saved() {
    let mac = Mac::new().await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    let yes = mac.yes(&started.id);
    let phone = asking.wait().await.unwrap();
    mac.may_write(false);
    phone.connect().await.unwrap_err();
    assert!(!yes.is_finished());
    mac.may_write(true);
    phone.connect().await.unwrap();
    assert_eq!(came_of(yes).await, Ok(Some(1)));
    assert_eq!(mac.numbers(), [(1, true)]);
}

/// A phone a stopped forged said yes to, and didn't see come back.
async fn cut_off(mac: &mut Mac) -> (FakePhone, String) {
    let (started, asking, _) = mac.asked("iPhone 15").await;
    let yes = mac.yes(&started.id);
    let phone = asking.wait().await.unwrap();
    yes.abort();
    mac.restart(Within::default()).await;
    // Its 30 seconds begin once its door is open.
    let opened = async || {
        let is_open = mac.shared().with(|state, _| state.is_waited_for(1));
        is_open.await.then_some(())
    };
    soon(opened).await;
    (phone, started.id)
}

#[tokio::test]
async fn after_a_restart_a_new_phone_has_30_seconds_to_come_back() {
    let mut mac = Mac::new().await;
    let (phone, id) = cut_off(&mut mac).await;
    assert_eq!(why(mac.daemon.phones.confirm(&id, true).await), OVER);
    mac.later(29);
    phone.connect().await.unwrap();
    assert_eq!(mac.numbers(), [(1, true)]);
    let notice = timeout(SOON, mac.noticed.recv()).await.unwrap().unwrap();
    assert!(notice.body.contains("phone 1"));
    mac.later(60);
    phone.connect().await.unwrap();
}

#[tokio::test]
async fn after_a_restart_a_phone_that_stays_away_is_removed() {
    let mut mac = Mac::new().await;
    let (phone, _) = cut_off(&mut mac).await;
    mac.may_write(false);
    mac.later(30);
    phone.connect().await.unwrap_err();
    assert_eq!(mac.numbers(), [(1, false)]);
    mac.may_write(true);
    mac.later(1);
    soon(async || mac.numbers().is_empty().then_some(())).await;
    soon(async || (!mac.has_keys()).then_some(())).await;
    phone.connect().await.unwrap_err();
}

/// The way on after a restart cut a pairing off, before the 30 seconds.
#[tokio::test]
async fn starting_again_after_a_restart_removes_the_phone_before() {
    let mut mac = Mac::new().await;
    let (phone, _) = cut_off(&mut mac).await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    assert_eq!(mac.numbers(), []);
    let yes = mac.yes(&started.id);
    let again = asking.wait().await.unwrap();
    phone.connect().await.unwrap_err();
    again.connect().await.unwrap();
    assert_eq!(came_of(yes).await, Ok(Some(2)));
}
