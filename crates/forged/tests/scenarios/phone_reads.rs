//! What a paired phone reads (docs/spec-relay.md §5.4, §5.6), through a
//! relay on this Mac: the same as a client at the Mac, and no more. It
//! changes nothing. Every key, pass and address is made here.

use crate::harness::{
    Daemon, MAC, MAIN, WAIT, call, events, history, is_for_a_phone, post, rpc, run_to_end,
};
use crate::phone_pairing::{PASS, paired_phone};
use crate::routines::with;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{CardInfo, Notification, RunDelta, code, method, notify, phone};
use forge_testkit::fake_phone::{Connected, PhoneError};
use forge_testkit::relay::Relay;
use serde_json::{Value, json};
use tokio::time::timeout;

const REPLY: &str = "The orders are in orders.csv.";

/// Each read with params that find something, but for those of the
/// connection itself.
fn reads() -> Vec<(&'static str, Value)> {
    let reads = vec![
        (method::FACTORY_LIST, json!({})),
        (method::BOT_LIST, json!({})),
        (method::PROJECT_LIST, json!({})),
        (
            method::CHANNEL_HISTORY,
            json!({ "channel": "all", "limit": 50 }),
        ),
        (
            method::CHANNEL_PREVIEW,
            json!({ "channel": "all", "text": "@developer again" }),
        ),
        (method::BOARD_LIST, json!({})),
        (method::BOARD_SHOW, json!({ "project": MAIN })),
        (method::CARD_SHOW, json!({ "number": 1 })),
        (method::RUN_LIST, json!({ "limit": 30 })),
        (method::RUN_GET, json!({ "run": 1 })),
        (method::ROUTINE_LIST, json!({})),
        (
            method::ROUTINE_HISTORY,
            json!({ "name": "leap-day", "limit": 20 }),
        ),
        (method::USAGE_SUMMARY, json!({})),
        (method::USAGE_LIMITS, json!({})),
        (method::SETTINGS_GET, json!({})),
        (method::APPROVAL_LIST, json!({ "all": true, "limit": 50 })),
        (method::APPROVAL_GET, json!({ "id": 1 })),
    ];
    let of_the_connection = [method::HELLO, method::SUBSCRIBE, method::PING];
    for name in phone::READS {
        let is_there = reads.iter().any(|(read, _)| read == name);
        assert!(is_there || of_the_connection.contains(name), "{name}");
    }
    reads
}

/// What the Mac's client is answered, and the phone.
async fn both(
    client: &Client,
    phone: &mut Connected,
    method: &str,
    params: Value,
) -> [Result<Value, (i64, String)>; 2] {
    let at_the_mac = client.call(method, params.clone()).await;
    let at_the_mac = at_the_mac.map_err(rpc).map_err(|e| (e.code, e.message));
    let on_the_phone = phone.call(method, params).await.map_err(|e| match e {
        PhoneError::Refused { code, message } => (code, message),
        other => panic!("{method}: {other}"),
    });
    [at_the_mac, on_the_phone]
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_reads_what_the_mac_does_and_changes_nothing() {
    let leap_day = "[trigger]\non = \"schedule\"\ncron = \"0 2 29 2 *\"\n\n[action]\n\
                    bot = \"developer\"\ninstruction = \"Run the suite.\"\n";
    let routines = [("leap-day", leap_day)];
    let mut d = Daemon::start_with([FakeTurn::text(REPLY)], with(MAC, &routines)).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer export", "completed").await;
    let _: CardInfo = call(&client, method::CARD_CREATE, json!({ "title": "Export" })).await;

    let relay = Relay::start(&[PASS]).await;
    let mut phone = paired_phone(&d, &relay).await.connect().await.expect("in");
    for (method, params) in reads() {
        let [at_the_mac, on_the_phone] = both(&client, &mut phone, method, params).await;
        assert_eq!(on_the_phone, at_the_mac, "{method}");
        // There's no ask here to get.
        let is_there = method != method::APPROVAL_GET;
        assert_eq!(on_the_phone.is_ok(), is_there, "{method}: {on_the_phone:?}");
    }

    let before = (
        events(&client).await.len(),
        history(&client, "all").await.len(),
    );
    for (method, params) in [
        (
            method::CHANNEL_POST,
            json!({ "channel": "all", "text": "@developer again" }),
        ),
        (method::RUN_CANCEL, json!({ "run": 1 })),
        (
            method::APPROVAL_RESOLVE,
            json!({ "id": 1, "answer": "once" }),
        ),
        (method::CARD_CREATE, json!({ "title": "Another" })),
        (method::SETTINGS_SET, json!({ "go_on_after_limit": true })),
        (method::BOTS_AT_ONCE_GET, json!({})),
        (method::BOTS_AT_ONCE_SET, json!({ "runs": 6 })),
        (method::EVENT_QUERY, json!({ "limit": 10 })),
    ] {
        let refused = phone.call(method, params).await;
        let Err(PhoneError::Refused { code, .. }) = refused else {
            panic!("{method} wasn't refused: {refused:?}");
        };
        assert_eq!(code, code::FORBIDDEN, "{method}");
    }
    let after = (
        events(&client).await.len(),
        history(&client, "all").await.len(),
    );
    assert_eq!(before, after);
    d.stop().await;
}

/// What a phone was sent.
#[derive(Debug, Default)]
struct Seen {
    events: Vec<Value>,
    /// What bots wrote.
    written: String,
}

impl Seen {
    /// Take what comes until the run ended.
    async fn until_done(&mut self, phone: &mut Connected) {
        loop {
            let note = timeout(WAIT, phone.next_event()).await.expect("in time");
            let note: Notification = serde_json::from_value(note.expect("one")).expect("one");
            if note.method == notify::RUN_DELTA {
                let piece: RunDelta = serde_json::from_value(note.params).expect("a piece");
                self.written.push_str(&piece.text);
                continue;
            }
            assert_eq!(note.method, notify::EVENT);
            let is_last = note.params["kind"] == "run.completed";
            self.events.push(note.params);
            if is_last {
                return;
            }
        }
    }

    fn last(&self) -> i64 {
        self.events
            .last()
            .and_then(|e| e["seq"].as_i64())
            .expect("a seq")
    }
}

/// What was missed, what comes, and after a new connection what was missed
/// again: each event of its groups once, in order, as the log has it.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_gets_each_event_of_its_groups_once() {
    let mut d = Daemon::start([
        FakeTurn::text("First."),
        FakeTurn::text(REPLY),
        FakeTurn::text("Third."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer one", "completed").await;

    let relay = Relay::start(&[PASS]).await;
    let phone = paired_phone(&d, &relay).await;
    let mut connected = phone.connect().await.expect("in");
    let follow = json!({ "since_seq": 0, "deltas": true });
    connected
        .call(method::SUBSCRIBE, follow)
        .await
        .expect("followed");
    let mut seen = Seen::default();
    seen.until_done(&mut connected).await;
    assert_eq!(seen.written, "", "that's stored by now");

    post(&client, "all", "@developer two").await;
    seen.until_done(&mut connected).await;
    if seen.written != REPLY {
        // The last piece may come after the end of its run.
        let rest = timeout(WAIT, connected.next_event())
            .await
            .expect("in time");
        let piece: RunDelta = serde_json::from_value(rest.expect("one")["params"].take()).unwrap();
        seen.written.push_str(&piece.text);
    }
    assert_eq!(seen.written, REPLY);
    connected.close().await;

    run_to_end(&client, &mut notes, "@developer three", "completed").await;
    let mut connected = phone.connect().await.expect("in again");
    let follow = json!({ "since_seq": seen.last(), "deltas": false });
    connected
        .call(method::SUBSCRIBE, follow)
        .await
        .expect("followed");
    seen.until_done(&mut connected).await;

    let log = events(&client).await;
    let last = seen.last();
    let is_sent = |e: &&forge_proto::EventRecord| e.seq <= last && is_for_a_phone(&e.kind);
    let sent: Vec<Value> = log
        .iter()
        .filter(is_sent)
        .map(|e| serde_json::to_value(e).expect("JSON"))
        .collect();
    assert_eq!(seen.events, sent);
    let is_kept = |e: &forge_proto::EventRecord| e.seq <= last && !is_for_a_phone(&e.kind);
    assert!(log.iter().any(is_kept), "some aren't a phone's");
    d.stop().await;
}
