//! Writes as the gate gives them on, done by forged's own handlers. Most
//! post `stop`, a message that starts no run.

use super::*;
use crate::testing::{forged_with_factory, new_run};
use forge_core::approval::{Ask, MentionAsk, Via};
use forge_core::caller::Caller;
use forge_core::chat::LEAD_CHAT;
use forge_core::run::RunStatus;
use forge_store::approvals::{self, NewApproval};
use forge_store::messages::{self, Message};
use forge_store::runs::{self, NewRun, StartedBy};
use serde_json::json;

const FIRST: &str = "0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e01";
const SECOND: &str = "0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e02";
const USED: &str = "this request_id was used for another request";
const UNFINISHED: &str = "Forge stopped or failed while it did this; look whether it was done \
                          before you send it again";

/// forged with a factory, and what its phones wrote.
struct Mac {
    _home: tempfile::TempDir,
    daemon: Arc<Daemon>,
    host: Arc<FactoryHost>,
    writes: Arc<Writes>,
}

impl Mac {
    async fn new() -> Self {
        let (home, daemon, host) = forged_with_factory().await;
        Self {
            _home: home,
            daemon,
            host,
            writes: Arc::default(),
        }
    }

    fn begin(&self, phone: u32, write: Write) -> Called {
        self.writes.begin(&self.daemon, phone, write)
    }

    /// What phone 1 is told of `write`.
    async fn does(&self, write: Write) -> Result<Value, RpcError> {
        self.begin(1, write).await.map(|answer| answer.result)
    }

    /// What you said, without what Forge says to it.
    async fn said(&self) -> Vec<Message> {
        let read = |c: &forge_store::Connection| messages::history(c, LEAD_CHAT, None, 100);
        let mut said = self.host.store.read(read).await.unwrap();
        said.retain(|message| message.author_kind == "you");
        said
    }

    /// Keep that a write of phone 1 under `id` was begun, as a forged that
    /// stopped at it leaves it.
    async fn begun(&self, id: &str, write: &Write) {
        let (digest, key) = (write.digest(), key(id));
        let begin = move |tx: &mut forge_store::Tx<'_>| phone_requests::begin(tx, &key, &digest);
        self.host.write(1, begin).await.unwrap();
    }
}

fn key(id: &str) -> RequestKey {
    RequestKey {
        phone: 1,
        request_id: id.into(),
    }
}

fn write(id: &str, method: &str, mut params: Value) -> Write {
    params["request_id"] = json!(id);
    Write::read(&Request::new(7, method, params)).expect("it has an id")
}

fn post(id: &str, text: &str) -> Write {
    let params = json!({ "channel": LEAD_CHAT, "text": text });
    write(id, method::CHANNEL_POST, params)
}

fn refusal(said: Result<Value, RpcError>) -> (i64, String) {
    let refused = said.expect_err("refused");
    (refused.code, refused.message)
}

#[tokio::test]
async fn paired_devices_pause_and_resume_once_without_replaying_an_old_pause() {
    let mac = Mac::new().await;
    let params = json!({"factory": mac.host.id});
    let paused = mac
        .does(write(FIRST, method::FACTORY_PAUSE, params.clone()))
        .await
        .unwrap();
    assert!(paused["paused_at_ms"].is_i64());
    let resumed = mac
        .begin(2, write(SECOND, method::FACTORY_RESUME, params.clone()))
        .await
        .unwrap()
        .result;
    assert!(resumed["paused_at_ms"].is_null());
    // A phone reconnecting and retrying its old request gets the old
    // answer, but does not pause a factory you have since resumed.
    assert_eq!(
        mac.does(write(FIRST, method::FACTORY_PAUSE, params))
            .await
            .unwrap(),
        paused
    );
    assert_eq!(
        mac.host
            .store
            .read(forge_store::pause::paused_at)
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn a_paired_devices_pause_calls_refuse_missing_scope_and_unknown_fields() {
    let mac = Mac::new().await;
    for name in [method::FACTORY_PAUSE, method::FACTORY_RESUME] {
        for params in [
            json!({}),
            json!({"factory": ""}),
            json!({"factory": mac.host.id, "project": "shop"}),
        ] {
            let error = mac.does(write(FIRST, name, params)).await.unwrap_err();
            assert_eq!(error.code, code::INVALID_PARAMS);
            assert_eq!(
                mac.host
                    .store
                    .read(forge_store::pause::paused_at)
                    .await
                    .unwrap(),
                None
            );
        }
    }
}

#[tokio::test]
async fn a_write_sent_twice_is_done_once_with_one_answer() {
    let mac = Mac::new().await;
    let first = mac.does(post(FIRST, "stop")).await.unwrap();
    let again = mac.does(post(FIRST, "stop")).await.unwrap();
    assert_eq!(first, again);
    assert_eq!(mac.said().await.len(), 1);
    // The app made another id: you wrote it again.
    let other = mac.does(post(SECOND, "stop")).await.unwrap();
    assert_ne!(first, other);
    assert_eq!(mac.said().await.len(), 2);
    // Another phone's ids are its own.
    mac.begin(2, post(FIRST, "stop")).await.map(drop).unwrap();
    assert_eq!(mac.said().await.len(), 3);
}

#[tokio::test]
async fn a_write_sent_again_while_its_done_waits_for_it() {
    let mac = Mac::new().await;
    let turn = mac.writes.turn(&mac.host, &key(FIRST));
    let doing = turn.lock().await;
    let mut waits = tokio::spawn(mac.begin(1, post(FIRST, "stop")));
    let short = Duration::from_millis(50);
    let early = tokio::time::timeout(short, &mut waits).await;
    assert!(early.is_err(), "the first is still being done");
    // Another write goes past it.
    mac.does(post(SECOND, "stop")).await.unwrap();
    assert_eq!(mac.said().await.len(), 1);
    drop(doing);
    waits.await.unwrap().map(drop).unwrap();

    let started = [(); 8].map(|()| tokio::spawn(mac.begin(1, post(FIRST, "stop"))));
    let mut answers = Vec::new();
    for one in started {
        answers.push(one.await.unwrap().map(|answer| answer.result).unwrap());
    }
    assert!(answers.iter().all(|answer| *answer == answers[0]));
    assert_eq!(mac.said().await.len(), 2);
}

#[tokio::test]
async fn an_id_used_for_another_request_is_refused() {
    let mac = Mac::new().await;
    mac.does(post(FIRST, "stop")).await.unwrap();
    let conflict = (code::CONFLICT, USED.to_string());
    let others = [
        post(FIRST, "@developer stop"),
        write(FIRST, method::CHANNEL_POST, json!({})),
        write(
            FIRST,
            method::RUN_CANCEL,
            json!({ "channel": LEAD_CHAT, "text": "stop" }),
        ),
    ];
    for other in others {
        assert_eq!(refusal(mac.does(other).await), conflict);
    }
    assert_eq!(mac.said().await.len(), 1);
}

/// Whether it was done isn't known, and is said: not done again, not
/// answered as if it was.
#[tokio::test]
async fn a_write_that_forged_stopped_at_is_refused() {
    let mac = Mac::new().await;
    mac.begun(FIRST, &post(FIRST, "stop")).await;
    let conflict = (code::CONFLICT, UNFINISHED.to_string());
    for _ in 0..2 {
        let said = mac.does(post(FIRST, "stop")).await;
        assert_eq!(refusal(said), conflict);
    }
    let other = mac.does(post(FIRST, "@developer stop")).await;
    assert_eq!(refusal(other), (code::CONFLICT, USED.to_string()));
    assert!(mac.said().await.is_empty());
}

/// Nothing was done: the same id is looked at anew.
#[tokio::test]
async fn a_write_its_handler_refuses_can_be_sent_again() {
    let mac = Mac::new().await;
    let empty = refusal(mac.does(post(FIRST, " ")).await);
    assert_eq!(empty.0, code::INVALID_PARAMS);
    let nowhere = write(FIRST, method::RUN_CANCEL, json!({ "run": 9 }));
    assert_eq!(refusal(mac.does(nowhere).await).0, code::NOT_FOUND);
    mac.does(post(FIRST, "stop")).await.unwrap();
    assert_eq!(mac.said().await.len(), 1);
}

/// Your message is kept, and what's said of the stop can't be.
#[tokio::test]
async fn a_stop_that_fails_once_its_message_is_kept_isnt_said_twice() {
    let mac = Mac::new().await;
    let stuck = mac.host.write(1, |tx| {
        Ok(tx.conn().execute_batch(
            "CREATE TRIGGER stuck BEFORE INSERT ON messages WHEN NEW.author_kind = 'forge'
             BEGIN SELECT RAISE(ABORT, 'stuck'); END",
        )?)
    });
    stuck.await.unwrap();
    let failed = refusal(mac.does(post(FIRST, "stop")).await);
    assert_eq!(failed.0, code::INTERNAL);
    assert!(failed.1.contains("stuck"), "{}", failed.1);
    let again = refusal(mac.does(post(FIRST, "stop")).await);
    assert_eq!(again, (code::CONFLICT, UNFINISHED.to_string()));
    assert_eq!(mac.said().await.len(), 1);
}

/// The run is cancelled, and the one its question started can't be: sent
/// again, it isn't told that a run that's over can't be stopped.
#[tokio::test]
async fn a_cancel_that_fails_once_the_run_is_cancelled_isnt_said_to_be_refused() {
    let mac = Mac::new().await;
    let made = mac.host.write(1, |tx| {
        forge_store::snapshots::put(tx, "snap", "{}")?;
        forge_store::channels::ensure(tx, LEAD_CHAT, "factory")?;
        let asker = runs::insert(tx, new_run("asker", "developer", LEAD_CHAT))?;
        let new = NewRun {
            started_by: StartedBy::Question(&asker),
            ..new_run("answer", "lead", LEAD_CHAT)
        };
        runs::insert(tx, new)?;
        forge_store::questions::link(tx, "answer", "asker/1/0")?;
        tx.conn().execute_batch(
            "CREATE TRIGGER stuck BEFORE UPDATE ON runs WHEN OLD.id = 'answer'
             BEGIN SELECT RAISE(ABORT, 'stuck'); END",
        )?;
        Ok(asker.number)
    });
    let number = made.await.unwrap();
    let cancel = || write(FIRST, method::RUN_CANCEL, json!({ "run": number }));
    assert_eq!(refusal(mac.does(cancel()).await).0, code::INTERNAL);
    let again = refusal(mac.does(cancel()).await);
    assert_eq!(again, (code::CONFLICT, UNFINISHED.to_string()));
    let asker = mac.host.store.read(|c| runs::get(c, "asker")).await;
    let asker = asker.unwrap().expect("the asker");
    assert_eq!(asker.status, RunStatus::Cancelled);
}

/// The phone left, or was removed: what it began is done to the end, and is
/// there for the same id.
#[tokio::test]
async fn a_write_whose_phone_left_is_still_done() {
    let mac = Mac::new().await;
    drop(mac.begin(1, post(FIRST, "stop")));
    let serving = &mac.daemon.phones.serving;
    serving.close();
    serving.wait().await;
    let said = mac.said().await;
    assert_eq!(said.len(), 1);
    let kept = mac.does(post(FIRST, "stop")).await.unwrap();
    assert_eq!(kept["message"]["id"], json!(said[0].id));
}

#[tokio::test]
async fn the_61st_write_in_a_minute_is_refused_and_another_phones_isnt() {
    let mac = Mac::new().await;
    for _ in 0..IN_A_MINUTE {
        // Sent again counts too: it's work for forged.
        mac.does(post(FIRST, "stop")).await.unwrap();
    }
    let said = refusal(mac.does(post(SECOND, "stop")).await);
    let too_many = "too many requests; wait a minute".to_string();
    assert_eq!(said, (code::TOO_MANY, too_many));
    assert_eq!(mac.said().await.len(), 1);
    mac.begin(2, post(SECOND, "stop")).await.map(drop).unwrap();
}

#[test]
fn a_phone_may_write_again_a_minute_after_its_first_write() {
    let mut minutes = Minutes::default();
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    for second in 0..60 {
        assert!(minutes.take(1, at(second)));
    }
    assert!(!minutes.take(1, at(59)));
    // One place for each that's a minute old, and none for a refused one.
    assert!(minutes.take(1, at(60)));
    assert!(!minutes.take(1, at(60)));
    assert!(minutes.take(1, at(61)));
}

/// The app may write its params in another order.
#[test]
fn the_same_params_are_the_same_request_in_any_order() {
    let digest = |line: &str| {
        let req: Request = serde_json::from_str(line).unwrap();
        Write::read(&req).unwrap().digest()
    };
    let one = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"channel.post","params":{{"channel":"all","text":"hi","request_id":"{FIRST}"}}}}"#
    );
    let other = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"channel.post","params":{{"request_id":"{FIRST}","text":"hi","channel":"all"}}}}"#
    );
    assert_eq!(digest(&one), digest(&other));
    assert_ne!(digest(&one), digest(&one.replace("hi", "ho")));
    assert_ne!(digest(&one), digest(&one.replace("channel.post", "x")));
}

/// No text runs a command, whatever it begins with.
#[tokio::test]
async fn text_that_looks_like_a_command_is_text_from_a_phone() {
    let mac = Mac::new().await;
    for (id, text) in [(FIRST, "/pause everything"), (SECOND, "!touch /tmp/x")] {
        mac.does(post(id, text)).await.unwrap();
        let said = mac.said().await;
        let kept = said.iter().find(|m| m.text == text).expect("it's kept");
        assert_eq!(kept.author_kind, "you", "{text}");
    }
}

/// It's no message: it would change what a bot runs with.
#[tokio::test]
async fn a_phone_chooses_no_model() {
    let mac = Mac::new().await;
    for text in [
        ":model",
        " :model default",
        ":model codex gpt-6.1-sol",
        ":model\tclaude opus",
        "\n:model @developer claude opus",
        ":model nonsense",
    ] {
        let said = refusal(mac.does(post(FIRST, text)).await);
        let why = "a phone can't choose a model; do that on the Mac";
        assert_eq!(said, (code::FORBIDDEN, why.to_string()), "{text:?}");
    }
    assert!(mac.said().await.is_empty());
    let chosen = crate::models::choice(&mac.daemon, &mac.host.id, None);
    assert_eq!(chosen.await.unwrap(), None);
}

/// By its kind, through the door every answer takes: `answers` has the walk
/// over all of them.
#[tokio::test]
async fn a_phone_dismisses_a_mention_and_the_ask_says_on_which() {
    let mac = Mac::new().await;
    let asked = mac.host.write(1, |tx| {
        let ask = Ask::Mention(MentionAsk {
            bot: "developer".into(),
            channel: LEAD_CHAT.into(),
            run: 1,
            text: "@you look".into(),
            message: None,
            tainted: false,
        });
        let new = NewApproval {
            ask: &ask,
            run_id: None,
            call_key: None,
            requested_by: "developer",
            channel: Some(LEAD_CHAT),
        };
        approvals::ask(tx, new)
    });
    let id = asked.await.unwrap().id;
    let answer = |answer: &str| {
        let params = json!({ "id": id, "answer": answer });
        write(FIRST, method::APPROVAL_RESOLVE, params)
    };
    for keeps in ["run", "mac", "team"] {
        let said = refusal(mac.does(answer(keeps)).await);
        assert_eq!(said.0, code::FORBIDDEN, "{keeps}");
    }
    mac.does(answer("deny")).await.unwrap();
    let read = move |c: &forge_store::Connection| approvals::get(c, id);
    let kept = mac.host.store.read(read).await.unwrap().unwrap();
    assert_eq!(kept.via, Via::of(Caller::Phone(1)));
}
