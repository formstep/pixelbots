//! What a paired phone writes (docs/spec-relay.md §5.5, §5.8, §6.1), through
//! a relay on this Mac: once each, said to be from the phone, and of what
//! waits on you without a signature only a mention; what it signs is in
//! [`crate::phone_answers`]. Every key, pass and address is made here.

use crate::card_work::{export, ready};
use crate::done_asks::next_done;
use crate::harness::{
    Daemon, WAIT, all_approvals, approval, call, command, event, events, eventually, history,
    next_ask, next_ask_id, next_event, post, resolve, run_detail,
};
use crate::phone_pairing::{PASS, paired_phone};
use crate::phone_reads::Seen;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalKind, ApprovalStatus, EventRecord, GrantScope, PostResult, RunStatus, RunSummary, code,
    method,
};
use forge_testkit::fake_phone::{Connected, FakePhone, PhoneError, request_id};
use forge_testkit::relay::Relay;
use serde_json::{Value, json};
use tokio::time::timeout;

const REPLY: &str = "Hi! The orders are in orders.csv.";

/// Phone 1, paired and connected, and the relay it needs.
pub async fn connected(d: &Daemon) -> (Relay, FakePhone, Connected) {
    let relay = Relay::start(&[PASS]).await;
    let phone = paired_phone(d, &relay).await;
    let connected = phone.connect().await.expect("in");
    (relay, phone, connected)
}

/// Write from the phone, each time as something new.
pub async fn write(
    phone: &mut Connected,
    method: &str,
    mut params: Value,
) -> Result<Value, PhoneError> {
    params["request_id"] = json!(request_id());
    let answer = timeout(WAIT, phone.call(method, params)).await;
    answer.expect("in time")
}

/// Post from the phone.
pub async fn says(phone: &mut Connected, place: &str, text: &str) -> PostResult {
    let params = json!({ "channel": place, "text": text });
    let posted = write(phone, method::CHANNEL_POST, params).await;
    serde_json::from_value(posted.expect("posted")).expect("what a post gives")
}

/// Stop `run` by the phone's button.
async fn stops(phone: &mut Connected, run: u64) {
    let stopped = write(phone, method::RUN_CANCEL, json!({ "run": run })).await;
    let stopped: RunSummary = serde_json::from_value(stopped.expect("stopped")).expect("a run");
    assert_eq!(stopped.number, run);
}

pub fn refusal(said: Result<Value, PhoneError>) -> (i64, String) {
    match said {
        Err(PhoneError::Refused { code, message }) => (code, message),
        other => panic!("not refused: {other:?}"),
    }
}

/// The phone an event says it came from.
pub fn via(event: &EventRecord) -> Option<u64> {
    let via = event.data.get("via")?;
    assert_eq!(via.as_object().map(serde_json::Map::len), Some(1), "{via}");
    Some(via["phone"].as_u64().expect("a number"))
}

/// How often you said `text` in the lead's chat.
async fn count(client: &Client, text: &str) -> usize {
    let said = history(client, "all").await;
    said.iter().filter(|m| m.text == text).count()
}

/// Its answer was lost with the connection, so the app sends it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_from_a_phone_is_answered_as_it_streams_and_sent_again_is_one() {
    let mut d = Daemon::start([FakeTurn::text(REPLY)]).await;
    let (_client, mut notes) = d.watcher().await;
    let (_relay, phone, mut first) = connected(&d).await;
    let follow = json!({ "deltas": true });
    first.call(method::SUBSCRIBE, follow).await.expect("yes");

    let hi = json!({ "channel": "all", "text": "@developer hi", "request_id": request_id() });
    let posted = first.call(method::CHANNEL_POST, hi.clone()).await;
    let posted = posted.expect("posted");
    let mut seen = Seen::default();
    seen.until_done(&mut first).await;
    seen.until_written(&mut first, REPLY).await;
    first.close().await;

    let mut second = phone.connect().await.expect("in again");
    let again = second.call(method::CHANNEL_POST, hi.clone()).await;
    assert_eq!(again.expect("known"), posted);
    // Nor is it done again by a forged that started anew.
    second.close().await;
    d.restart().await;
    let client = d.client().await;
    let back = async || phone.connect().await.ok();
    let mut third = eventually("it's let in again", back).await;
    let again = third.call(method::CHANNEL_POST, hi.clone()).await;
    assert_eq!(again.expect("known"), posted);
    assert_eq!(count(&client, "@developer hi").await, 1);
    let mut other = hi;
    other["text"] = json!("@developer bye");
    let other = refusal(third.call(method::CHANNEL_POST, other).await);
    let used = "this request_id was used for another request";
    assert_eq!(other, (code::CONFLICT, used.to_string()));
    assert_eq!(count(&client, "@developer bye").await, 0);
    assert_eq!(d.fake.requests().len(), 1, "one run read it");

    let from = next_event(&mut notes, "what you said", |e| {
        e.kind == "message.posted" && e.data["text"] == "@developer hi"
    })
    .await;
    assert_eq!(via(&from), Some(1));
    d.stop().await;
}

/// forged was killed after it did the write and before it kept the result.
#[tokio::test(flavor = "multi_thread")]
async fn a_write_that_forged_was_stopped_at_isnt_done_again_or_said_to_be_done() {
    let mut d = Daemon::start([]).await;
    let (_relay, phone, mut connected) = connected(&d).await;
    let stop = json!({ "channel": "all", "text": "stop", "request_id": request_id() });
    let posted = connected.call(method::CHANNEL_POST, stop.clone()).await;
    posted.expect("posted");
    connected.close().await;

    d.stop().await;
    let lost = |tx: &mut forge_store::Tx<'_>| {
        let lost = "UPDATE phone_requests SET result_json = NULL";
        Ok(tx.conn().execute(lost, [])?)
    };
    let (lost, _) = d.stopped_store().write(0, lost).await.expect("lost");
    assert_eq!(lost, 1);
    d.boot().await;
    let back = async || phone.connect().await.ok();
    let mut connected = eventually("it's let in again", back).await;
    let again = refusal(connected.call(method::CHANNEL_POST, stop).await);
    let why = "Forge stopped or failed while it did this; look whether it was done before you \
               send it again";
    assert_eq!(again, (code::CONFLICT, why.to_string()));
    assert_eq!(count(&d.client().await, "stop").await, 1);
    d.stop().await;
}

/// By its button and by a message, and the log tells it from the Mac's.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_stopped_from_a_phone_says_so_and_one_stopped_at_the_mac_doesnt() {
    let mut d = Daemon::start([command("ls"), command("ls"), command("ls")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, _phone, mut phone) = connected(&d).await;
    for (how, from) in [("button", Some(1)), ("message", Some(1)), ("mac", None)] {
        let run = post(&client, "all", "@developer look").await.runs[0].number;
        next_ask(&mut notes).await;
        match how {
            "button" => stops(&mut phone, run).await,
            "message" => assert_eq!(says(&mut phone, "all", "stop").await.runs, []),
            _ => {
                let _: RunSummary = call(&client, method::RUN_CANCEL, json!({ "run": run })).await;
            }
        }
        let ended = event(&mut notes, "run.cancelled", &format!("run:{run}")).await;
        assert_eq!(via(&ended), from, "{how}");
        let status = run_detail(&client, run).await.run.status;
        assert_eq!(status, RunStatus::Cancelled, "{how}");
    }
    let none = write(&mut phone, method::RUN_CANCEL, json!({ "run": 99 })).await;
    assert_eq!(refusal(none).0, code::NOT_FOUND);
    d.stop().await;
}

/// It's told to stop and ends itself, where one that waits on an ask is
/// ended in the store.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_stopped_from_a_phone_while_its_command_is_under_way_says_so() {
    let long = "touch begun && sleep 600";
    let mut d = Daemon::start([command(long), command(long)]).await;
    let dir = d.new_project(&[]).await;
    let begun = dir.path().join("begun");
    let (client, mut notes) = d.watcher().await;
    let (_relay, _phone, mut phone) = connected(&d).await;
    for how in ["button", "message"] {
        let run = post(&client, "all", "@developer wait").await.runs[0].number;
        let id = next_ask(&mut notes).await;
        let yes = resolve(&client, id, GrantScope::Once, None).await;
        yes.expect("allowed");
        eventually("its command is under way", async || {
            begun.exists().then_some(())
        })
        .await;
        let status = run_detail(&client, run).await.run.status;
        assert_eq!(status, RunStatus::Running, "{how}");
        match how {
            "button" => stops(&mut phone, run).await,
            _ => assert_eq!(says(&mut phone, "all", "stop").await.runs, []),
        }
        let ended = event(&mut notes, "run.cancelled", &format!("run:{run}")).await;
        assert_eq!(via(&ended), Some(1), "{how}");
        std::fs::remove_file(&begun).expect("removed");
    }
    d.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_dismisses_a_mention() {
    let mut d = Daemon::start([FakeTurn::text("@you, CSV or JSON?")]).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, _phone, mut phone) = connected(&d).await;
    says(&mut phone, "all", "@developer export").await;
    let id = next_ask_id(&mut notes, ApprovalKind::Mention).await;
    let deny = json!({ "id": id, "answer": "deny" });
    let done = write(&mut phone, method::APPROVAL_RESOLVE, deny).await;
    assert_eq!(done.expect("dismissed")["status"], "rejected");
    let answered = next_event(&mut notes, "the answer", |e| {
        e.kind == "approval.resolved" && e.data["id"] == id
    })
    .await;
    assert_eq!(via(&answered), Some(1));
    let asked = approval(&client, id).await;
    assert_eq!(asked.status, ApprovalStatus::Rejected);
    d.stop().await;
}

/// Neither way, nor with another command; it still waits for the Mac.
#[tokio::test(flavor = "multi_thread")]
async fn a_permission_ask_cant_be_answered_from_a_phone_that_signed_nothing() {
    let mut d = Daemon::start([command("echo hi"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, _phone, mut phone) = connected(&d).await;
    let posted = says(&mut phone, "all", "@developer look").await;
    let id = next_ask(&mut notes).await;
    let before = events(&client).await.len();
    let keep = "a phone answers once or deny; keep a rule on the Mac";
    let unsigned = "this answer needs Face ID on the phone";
    for (answer, command, why) in [
        ("once", None, unsigned),
        ("deny", None, unsigned),
        ("run", None, keep),
        ("mac", None, keep),
        ("team", None, keep),
        ("once", Some("ls"), "a phone can't edit a command"),
    ] {
        let mut params = json!({ "id": id, "answer": answer });
        if let Some(command) = command {
            params["command"] = json!(command);
        }
        let said = refusal(write(&mut phone, method::APPROVAL_RESOLVE, params).await);
        assert_eq!(said, (code::FORBIDDEN, why.to_string()), "{answer}");
    }
    assert_eq!(events(&client).await.len(), before);
    assert_eq!(approval(&client, id).await.status, ApprovalStatus::Pending);

    let run = format!("run:{}", posted.runs[0].number);
    let yes = resolve(&client, id, GrantScope::Once, None).await;
    yes.expect("the Mac answers it");
    event(&mut notes, "run.completed", &run).await;
    let all = all_approvals(&client).await;
    assert_eq!(all.len(), 1, "{all:?}");
    d.stop().await;
}

/// What you write on a finished card says what's missing, on the phone as at
/// the Mac: the ask whether it's done ends with a no, which says from where.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_comments_on_a_card_and_its_bot_works_on() {
    let turns = [FakeTurn::text("One."), FakeTurn::text("Two.")];
    let (mut d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, _phone, mut phone) = connected(&d).await;
    let card = export(&client).await;
    ready(&client, &card).await;
    let asked = next_done(&client, &mut notes).await;
    // A yes needs Face ID; a chat message remains an unsigned no.
    let yes = json!({ "id": asked.id, "answer": "once" });
    let said = refusal(write(&mut phone, method::APPROVAL_RESOLVE, yes).await);
    assert_eq!(
        said,
        (
            code::FORBIDDEN,
            "this answer needs Face ID on the phone".to_string()
        )
    );

    let posted = says(&mut phone, "#1", "The header is missing.").await;
    assert_eq!(posted.message.channel, "#1");
    let from = next_event(&mut notes, "the comment", |e| {
        e.kind == "message.posted" && e.data["text"] == "The header is missing."
    })
    .await;
    assert_eq!(via(&from), Some(1));
    let no = next_event(&mut notes, "the no", |e| {
        e.kind == "approval.resolved" && e.data["id"] == asked.id
    })
    .await;
    assert_eq!(via(&no), Some(1));
    let status = approval(&client, asked.id).await.status;
    assert_eq!(status, ApprovalStatus::Rejected);
    let asks_again = next_done(&client, &mut notes).await;
    assert_ne!(asks_again.id, asked.id);
    d.stop().await;
}
