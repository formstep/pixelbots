//! What a paired phone reads (docs/spec-relay.md §5.4, §5.6), through a
//! relay on this Mac: the same as a client at the Mac, and no more. What it
//! writes is in [`crate::phone_writes`]. Every key, pass and address is made
//! here.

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
        (method::FACTORY_WORK_STATE, json!({"factory": MAIN})),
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
        (method::RESULT_LIST, json!({ "factory": MAIN, "limit": 20 })),
        (
            method::RESULT_PICTURE,
            json!({ "factory": MAIN, "card": 1, "side": "after" }),
        ),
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
        // This chat run made no ask or result picture to get.
        let is_there = ![method::APPROVAL_GET, method::RESULT_PICTURE].contains(&method);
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
        (method::PROJECT_DELETION, json!({ "name": "faq" })),
        (method::PROJECT_DELETE, json!({ "name": "faq" })),
        (method::BOT_DELETION, json!({ "bot": "developer" })),
        (method::BOT_DELETE, json!({ "bot": "developer" })),
        (
            method::BOT_RENAME,
            json!({ "bot": "developer", "to": "backend-developer" }),
        ),
        (method::EVENT_QUERY, json!({ "limit": 10 })),
    ] {
        let refused = phone.call(method, params).await;
        let Err(PhoneError::Refused { code, .. }) = refused else {
            panic!("{method} wasn't refused: {refused:?}");
        };
        // The first three may be called, and not without a `request_id`.
        let expected = match phone::access(method) {
            Some(phone::Access::Write) => code::INVALID_PARAMS,
            _ => code::FORBIDDEN,
        };
        assert_eq!(code, expected, "{method}");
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
pub struct Seen {
    events: Vec<Value>,
    /// What bots wrote.
    written: String,
}

impl Seen {
    /// Take what comes until the run ended.
    pub async fn until_done(&mut self, phone: &mut Connected) {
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

    /// That bots wrote `reply` and nothing else: its last piece may come
    /// after the end of its run.
    pub async fn until_written(&mut self, phone: &mut Connected, reply: &str) {
        if self.written != reply {
            let rest = timeout(WAIT, phone.next_event()).await.expect("in time");
            let piece = rest.expect("one")["params"].take();
            let piece: RunDelta = serde_json::from_value(piece).expect("a piece");
            self.written.push_str(&piece.text);
        }
        assert_eq!(self.written, reply);
    }

    fn last(&self) -> i64 {
        self.events
            .last()
            .and_then(|e| e["seq"].as_i64())
            .expect("a seq")
    }
}

/// The next event a phone is sent, whatever it is.
async fn next(phone: &mut Connected) -> Value {
    let note = timeout(WAIT, phone.next_event()).await.expect("in time");
    let mut note = note.expect("one");
    assert_eq!(note["method"], notify::EVENT);
    note["params"].take()
}

/// It hears of it at once, and only what it may read with `project.list`.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_is_told_that_a_project_is_made_or_changed_and_no_more_than_it_may_read() {
    let mut d = Daemon::start([]).await;
    let _dir = d.new_project(&[]).await;
    let client = d.client().await;
    let relay = Relay::start(&[PASS]).await;
    let mut phone = paired_phone(&d, &relay).await.connect().await.expect("in");
    phone
        .call(method::SUBSCRIBE, json!({ "deltas": false }))
        .await
        .expect("followed");
    let main = |listed: &Value| {
        let all = listed.as_array().expect("a list").iter();
        let mut main = all.filter(|p| p["main"] == true);
        main.next().expect("the main one").clone()
    };
    let listed = phone.call(method::PROJECT_LIST, json!({})).await;
    let folder = main(&listed.expect("listed"))["folder"].clone();
    assert!(folder.is_string(), "{folder}");

    let about = "Nobody may read this in an event.";
    let new = json!({ "name": "incidents", "about": about, "bots": ["developer"],
        "folder": folder });
    let change = json!({ "name": "incidents", "about": "On call.", "folder": "clear" });
    for (method, params, kind) in [
        (method::PROJECT_NEW, new, "project.made"),
        (method::PROJECT_CHANGE, change, "project.changed"),
    ] {
        let _: Value = call(&client, method, params).await;
        let told = next(&mut phone).await;
        assert_eq!(told["kind"], kind);
        let listed = phone.call(method::PROJECT_LIST, json!({})).await;
        let listed = listed.expect("listed");
        let all = listed.as_array().expect("a list").iter();
        let mut its = all.filter(|p| p["name"] == "incidents");
        let its = its.next().expect("the phone reads it");
        for (field, value) in told["data"].as_object().expect("an object") {
            let field = if field == "project" { "name" } else { field };
            assert_eq!(its.get(field), Some(value), "{kind}: {field}");
        }
    }

    // That one is gone says which, and the phone reads it no more.
    let gone = json!({ "name": "incidents" });
    let _: Value = call(&client, method::PROJECT_DELETE, gone).await;
    let told = next(&mut phone).await;
    assert_eq!(told["kind"], "project.deleted");
    assert_eq!(told["data"], json!({ "project": "incidents" }));
    let listed = phone.call(method::PROJECT_LIST, json!({})).await;
    let listed = listed.expect("listed").to_string();
    assert!(!listed.contains("incidents"), "{listed}");
    d.stop().await;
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
    seen.until_written(&mut connected, REPLY).await;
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
