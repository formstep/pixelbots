//! What a paired phone answers (docs/spec-relay.md §6.1, §6.2), through a
//! relay on this Mac: an ask that it signed for, once and as it was shown,
//! and a bot's question. Whoever has a signature has it for that one answer.
//! Every key, pass and address is made here.

use crate::gates::{at_the_gate, gate};
use crate::harness::{
    Daemon, MAIN, approval, bot_toml, call, command, event, events, last_results, next_ask,
    next_ask_id, next_ask_of, next_event, post, qa_bot, resolve, rpc, run_detail, writes,
};
use crate::phone_pairing::PASS;
use crate::phone_writes::{connected, refusal, says, via, write};
use crate::workflows::until;
use forge::Client;
use forge_llm::FakeTurn;
use forge_phone::answer::Answer;
use forge_proto::{
    ApprovalKind, ApprovalStatus, GrantScope, Notification, RunStatus, Said, WorkflowStatus, code,
    method,
};
use forge_testkit::fake_phone::{Connected, FakePhone, PhoneError};
use forge_testkit::relay::Relay;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

const NO_MATCH: &str = "the answer's signature doesn't match";
const CHANGED: &str = "the ask changed since it was shown; look again";
const NOT_WHOLE: &str = "a phone isn't shown all of this ask; answer it on the Mac";

/// Ask `id` as the phone is sent it.
async fn sees(phone: &mut Connected, id: u64) -> Value {
    let ask = phone.call(method::APPROVAL_GET, json!({ "id": id })).await;
    ask.expect("the ask")
}

fn signs(phone: &FakePhone, ask: &Value, answer: Answer) -> Value {
    phone.answers(MAIN, ask, answer).expect("signed")
}

async fn sends(phone: &mut Connected, answer: Value) -> Result<Value, PhoneError> {
    phone.call(method::APPROVAL_RESOLVE, answer).await
}

/// Look at ask `id` on the phone and answer it there.
async fn answers(
    (phone, connected): (&FakePhone, &mut Connected),
    id: u64,
    answer: Answer,
) -> Value {
    let ask = sees(connected, id).await;
    let sent = sends(connected, signs(phone, &ask, answer)).await;
    sent.expect("taken")
}

/// The phone that the log says answered ask `id`: only its number, as the
/// signature is nobody's to read there.
async fn answered_by(notes: &mut UnboundedReceiver<Notification>, id: u64) -> Option<u64> {
    let answered = next_event(notes, "the answer", |e| {
        e.kind == "approval.resolved" && e.data["id"] == id
    });
    via(&answered.await)
}

async fn switch(client: &Client, is_on: bool) {
    let _: Value = call(
        client,
        method::PHONE_SET,
        json!({ "signed_answers": is_on }),
    )
    .await;
}

/// The run goes on as you said, and what was signed is kept with the answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_allows_one_permission_ask_and_denies_another() {
    let turns = [
        command("touch allowed"),
        command("touch denied"),
        FakeTurn::text("Done."),
    ];
    let mut d = Daemon::start(turns).await;
    let dir = d.new_project(&[]).await;
    let (_client, mut notes) = d.watcher().await;
    let (_relay, phone, mut connected) = connected(&d).await;
    says(&mut connected, "all", "@developer touch both").await;

    let mut kept = Vec::new();
    for (answer, status) in [(Answer::Once, "approved"), (Answer::Deny, "rejected")] {
        let id = next_ask(&mut notes).await;
        let ask = sees(&mut connected, id).await;
        let signed = signs(&phone, &ask, answer);
        kept.push((id, signed["signed"].clone()));
        let answered = sends(&mut connected, signed).await.expect("taken");
        assert_eq!(answered["status"], status);
        assert_eq!(answered.get("shown"), None, "it waits no more");
        assert_eq!(answered_by(&mut notes, id).await, Some(1));
    }
    event(&mut notes, "run.completed", "run:1").await;
    let told = last_results(&d).pop().expect("a result");
    assert!(told.starts_with("You denied this"), "{told}");
    assert!(dir.path().join("allowed").exists());
    assert!(!dir.path().join("denied").exists());

    d.stop().await;
    for (id, signed) in kept {
        let id = i64::try_from(id).expect("a number");
        let read = move |c: &_| forge_store::approvals::get(c, id);
        let approval = d.stopped_store().read(read).await.expect("read");
        let via = approval.and_then(|a| a.via).expect("from a phone");
        assert_eq!(via.phone, 1);
        let with = via.signed.expect("with what it signed");
        assert_eq!(
            signed,
            json!({ "shown": with.shown, "signature": with.signature })
        );
    }
}

/// Its signature is for one answer to one ask in one request: with anything
/// of that changed it's refused, and the ask waits on.
#[tokio::test(flavor = "multi_thread")]
async fn a_signature_answers_nothing_but_what_was_signed() {
    let turns = [
        command("echo a"),
        command("echo b"),
        FakeTurn::text("Done."),
    ];
    let mut d = Daemon::start(turns).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, phone, mut connected) = connected(&d).await;
    says(&mut connected, "all", "@developer echo").await;
    let first = next_ask(&mut notes).await;
    let first_ask = sees(&mut connected, first).await;

    let mut flipped = signs(&phone, &first_ask, Answer::Deny);
    flipped["answer"] = json!("once");
    let mut in_another_request = signs(&phone, &first_ask, Answer::Once);
    in_another_request["request_id"] = signs(&phone, &first_ask, Answer::Once)["request_id"].take();
    let mut edited = signs(&phone, &first_ask, Answer::Once);
    edited["command"] = json!("echo c");
    let mut keeps_a_rule = signs(&phone, &first_ask, Answer::Once);
    keeps_a_rule["answer"] = json!("run");
    let mut with_words = signs(&phone, &first_ask, Answer::Deny);
    with_words["words"] = json!("Use printf.");
    for (answer, why) in [
        (flipped, NO_MATCH),
        (in_another_request, NO_MATCH),
        (edited, "a phone can't edit a command"),
        (
            keeps_a_rule,
            "a phone answers once or deny; keep a rule on the Mac",
        ),
        (
            with_words,
            "a phone's answer takes no words; say why on the Mac",
        ),
    ] {
        let said = refusal(sends(&mut connected, answer).await);
        assert_eq!(said, (code::FORBIDDEN, why.to_string()));
    }
    let waits = approval(&client, first).await.status;
    assert_eq!(waits, ApprovalStatus::Pending);

    let used = signs(&phone, &first_ask, Answer::Once);
    sends(&mut connected, used.clone()).await.expect("taken");
    let second = next_ask(&mut notes).await;
    let second_ask = sees(&mut connected, second).await;
    // On the next ask, as it was signed and with what that one shows.
    let mut elsewhere = signs(&phone, &second_ask, Answer::Once);
    elsewhere["signed"] = used["signed"].clone();
    let said = refusal(sends(&mut connected, elsewhere).await);
    assert_eq!(said, (code::CONFLICT, CHANGED.to_string()));
    let mut as_shown = signs(&phone, &second_ask, Answer::Once);
    as_shown["signed"]["signature"] = used["signed"]["signature"].clone();
    let said = refusal(sends(&mut connected, as_shown).await);
    assert_eq!(said, (code::FORBIDDEN, NO_MATCH.to_string()));
    let waits = approval(&client, second).await.status;
    assert_eq!(waits, ApprovalStatus::Pending);
    d.stop().await;
}

/// The app sends its line again if the answer to it was lost.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_sent_again_is_one_and_another_comes_too_late() {
    let mut d = Daemon::start([command("echo a"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, phone, mut connected) = connected(&d).await;
    says(&mut connected, "all", "@developer echo").await;
    let id = next_ask(&mut notes).await;
    let ask = sees(&mut connected, id).await;
    let once = signs(&phone, &ask, Answer::Once);
    let first = sends(&mut connected, once.clone()).await.expect("taken");
    event(&mut notes, "run.completed", "run:1").await;
    let again = sends(&mut connected, once).await;
    assert_eq!(again.expect("known"), first);
    let answers = events(&client).await.into_iter();
    let answers = answers.filter(|e| e.kind == "approval.resolved").count();
    assert_eq!(answers, 1);

    let no = signs(&phone, &ask, Answer::Deny);
    let said = refusal(sends(&mut connected, no).await);
    let late = format!("approval {id} is already approved");
    assert_eq!(said, (code::CONFLICT, late));
    d.stop().await;
}

/// A long change is cut for the screen, so nobody saw all a yes would do.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_a_phone_isnt_shown_whole_is_answered_at_the_mac() {
    let short = "one line\n";
    let long = "a line of it\n".repeat(3_000);
    let turns = [
        writes("short.txt", short),
        writes("long.txt", &long),
        FakeTurn::text("Done."),
    ];
    let mut d = Daemon::start(turns).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, phone, mut connected) = connected(&d).await;
    says(&mut connected, "all", "@developer write").await;
    let id = next_ask(&mut notes).await;
    answers((&phone, &mut connected), id, Answer::Once).await;

    let id = next_ask(&mut notes).await;
    let mut ask = sees(&mut connected, id).await;
    assert_eq!(ask.get("shown"), None);
    ask["shown"] = json!("00".repeat(32));
    let said = refusal(sends(&mut connected, signs(&phone, &ask, Answer::Once)).await);
    assert_eq!(said, (code::FORBIDDEN, NOT_WHOLE.to_string()));
    let yes = resolve(&client, id, GrantScope::Once, None).await;
    yes.expect("the Mac answers it");
    event(&mut notes, "run.completed", "run:1").await;
    d.stop().await;
}

/// `pixelbots phone answers off` and `on`: the hello says which, and forged goes
/// by it whatever the phone believes.
#[tokio::test(flavor = "multi_thread")]
async fn signed_answers_are_turned_off_and_on_at_the_mac() {
    async fn hello_says(phone: &mut Connected) -> Value {
        let hello = json!({ "client": "forge-ios/test", "phone": 1 });
        let said = phone.call(method::HELLO, hello).await.expect("answered");
        said["signed_answers"].clone()
    }

    let mut d = Daemon::start([command("echo a"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let off = json!({ "signed_answers": false });
    let unpaired = client.call::<_, Value>(method::PHONE_SET, off).await;
    let unpaired = rpc(unpaired.expect_err("there's no phone"));
    assert_eq!(unpaired.code, code::CONFLICT);
    assert_eq!(
        unpaired.message,
        "No phone is paired. Pair one with pixelbots phone pair."
    );

    let (_relay, phone, mut connected) = connected(&d).await;
    assert_eq!(hello_says(&mut connected).await, true);
    says(&mut connected, "all", "@developer echo").await;
    let id = next_ask(&mut notes).await;
    let ask = sees(&mut connected, id).await;
    switch(&client, false).await;
    assert_eq!(hello_says(&mut connected).await, false);
    for answer in [Answer::Once, Answer::Deny] {
        let said = refusal(sends(&mut connected, signs(&phone, &ask, answer)).await);
        let why = "this Mac takes that answer on the Mac only";
        assert_eq!(said, (code::FORBIDDEN, why.to_string()));
    }
    assert_eq!(approval(&client, id).await.status, ApprovalStatus::Pending);

    switch(&client, true).await;
    assert_eq!(hello_says(&mut connected).await, true);
    answers((&phone, &mut connected), id, Answer::Once).await;
    event(&mut notes, "run.completed", "run:1").await;
    d.stop().await;
}

/// A yes gives it as much again, and a no stops the run, which says from
/// where.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_answers_a_run_at_its_budget() {
    let turns = [
        command("echo a"),
        command("echo b"),
        command("echo c"),
        FakeTurn::text("Never said."),
    ];
    let mut d = Daemon::start_with(turns, |f| {
        let limits = "[permissions]\ncommands = [{ rule = \"echo …\", mode = \"always\" }]\n\
                      [budgets]\ntool_calls = 1";
        bot_toml(f, "developer", limits);
    })
    .await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, phone, mut connected) = connected(&d).await;
    says(&mut connected, "all", "@developer echo").await;
    for answer in [Answer::Once, Answer::Deny] {
        let ask = next_ask_of(&client, &mut notes, ApprovalKind::Budget).await;
        answers((&phone, &mut connected), ask.id, answer).await;
        if answer == Answer::Once {
            assert_eq!(answered_by(&mut notes, ask.id).await, Some(1));
        }
    }
    let stopped = event(&mut notes, "run.cancelled", "run:1").await;
    assert_eq!(via(&stopped), Some(1));
    let run = run_detail(&client, 1).await;
    assert_eq!(run.run.status, RunStatus::Cancelled);
    let used = run.steps.iter().filter(|step| step.tool.is_some()).count();
    assert_eq!(used, 2, "one more, and then none");
    // The fixtures of these events have all their fields.
    events(&client).await;
    d.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_lets_a_bot_start_another_or_not() {
    let asks = || FakeTurn::text("Exported. @qa check it");
    let mut d = Daemon::start_with([], qa_bot).await;
    d.fake.push_for("Developer", [asks(), asks()]);
    d.fake.push_for("QA", [FakeTurn::text("It's right.")]);
    let (client, mut notes) = d.watcher().await;
    let (_relay, phone, mut connected) = connected(&d).await;
    for (answer, runs) in [(Answer::Deny, 1), (Answer::Once, 3)] {
        says(&mut connected, "all", "@developer export").await;
        let id = next_ask_id(&mut notes, ApprovalKind::RunStart).await;
        answers((&phone, &mut connected), id, answer).await;
        assert_eq!(answered_by(&mut notes, id).await, Some(1));
        if answer == Answer::Once {
            event(&mut notes, "run.completed", "run:3").await;
        }
        assert_eq!(crate::harness::runs(&client).await.len(), runs);
    }
    assert_eq!(run_detail(&client, 3).await.run.bot, "qa");
    events(&client).await;
    d.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_passes_a_gate() {
    let turns = vec![FakeTurn::text("Built."), FakeTurn::text("Finished.")];
    let (mut d, _dir, client) = at_the_gate(turns).await;
    let (_relay, phone, mut connected) = connected(&d).await;
    let (id, _) = gate(&client).await;
    answers((&phone, &mut connected), id, Answer::Once).await;
    until(&client, 1, WorkflowStatus::Completed).await;
    events(&client).await;
    d.stop().await;
}

/// It needs no signature: the bot reads what you say, and nothing is
/// allowed by it.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_answers_a_bots_question_by_a_choice_and_by_words() {
    let question = |ask: Value| FakeTurn::call("", "ask_you", &ask);
    let turns = [
        question(json!({ "about": "the format", "question": "Which?",
            "choices": ["CSV", "JSON"] })),
        question(json!({ "about": "the name", "question": "What's it called?" })),
        FakeTurn::text("Done."),
    ];
    let mut d = Daemon::start(turns).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, phone, mut connected) = connected(&d).await;
    says(&mut connected, "all", "@developer export").await;
    for (given, said) in [
        (json!({ "choice": 2 }), Said::Choice(2)),
        (
            json!({ "text": "orders.json" }),
            Said::Text("orders.json".into()),
        ),
    ] {
        let id = next_ask_id(&mut notes, ApprovalKind::Question).await;
        let ask = sees(&mut connected, id).await;
        assert_eq!(ask.get("shown"), None);
        // A yes says nothing to a question.
        let yes = sends(&mut connected, signs(&phone, &ask, Answer::Once)).await;
        let how =
            format!("approval {id} is a question; answer it with pixelbots approval answer {id}");
        assert_eq!(refusal(yes), (code::INVALID_PARAMS, how));

        let mut params = given;
        params["id"] = json!(id);
        let taken = write(&mut connected, method::QUESTION_ANSWER, params).await;
        taken.expect("taken");
        assert_eq!(answered_by(&mut notes, id).await, Some(1));
        assert_eq!(approval(&client, id).await.said, Some(said));
    }
    event(&mut notes, "run.completed", "run:1").await;
    let told = last_results(&d).pop().expect("a result");
    assert_eq!(told, "They answered:\n<answer>\norders.json\n</answer>");
    events(&client).await;
    d.stop().await;
}

/// What a phone signs is nothing to the Mac's own clients: they're sent no
/// hash, and can't say that an answer was signed.
#[tokio::test(flavor = "multi_thread")]
async fn the_macs_clients_are_sent_no_hash_and_send_no_signature() {
    let mut d = Daemon::start([command("echo a"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, phone, mut connected) = connected(&d).await;
    post(&client, "all", "@developer echo").await;
    let id = next_ask(&mut notes).await;
    let ask = sees(&mut connected, id).await;
    assert!(ask["shown"].is_string(), "{ask}");
    let list = connected.call(method::APPROVAL_LIST, json!({})).await;
    assert_eq!(list.expect("the list")[0]["shown"], ask["shown"]);

    let mac: Value = call(&client, method::APPROVAL_GET, json!({ "id": id })).await;
    assert_eq!(mac.get("shown"), None);
    let mac: Value = call(&client, method::APPROVAL_LIST, json!({})).await;
    assert_eq!(mac[0].get("shown"), None);
    let mut signed = signs(&phone, &ask, Answer::Once);
    signed.as_object_mut().expect("params").remove("request_id");
    let sent = client.call::<_, Value>(method::APPROVAL_RESOLVE, signed);
    let refused = rpc(sent.await.expect_err("the Mac signs nothing"));
    assert_eq!(refused.code, code::INVALID_PARAMS);
    assert_eq!(approval(&client, id).await.status, ApprovalStatus::Pending);
    d.stop().await;
}

/// With two phones paired, each one's answers are its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_cant_send_what_another_phone_signed() {
    let mut d = Daemon::start([command("echo a"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let relay = Relay::start(&[PASS]).await;
    let one = crate::phone_pairing::paired_as(1, &d, &relay).await;
    let two = crate::phone_pairing::paired_as(2, &d, &relay).await;
    let mut connected = two.connect().await.expect("in");
    post(&client, "all", "@developer echo").await;
    let id = next_ask(&mut notes).await;
    let ask = sees(&mut connected, id).await;
    let said = refusal(sends(&mut connected, signs(&one, &ask, Answer::Once)).await);
    assert_eq!(said, (code::FORBIDDEN, NO_MATCH.to_string()));
    let taken = sends(&mut connected, signs(&two, &ask, Answer::Once)).await;
    taken.expect("its own");
    assert_eq!(answered_by(&mut notes, id).await, Some(2));
    d.stop().await;
}
