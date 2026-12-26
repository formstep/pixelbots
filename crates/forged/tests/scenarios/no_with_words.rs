//! A no to a permission ask that says why (spec §8.4): the run reads your
//! words in the call's result, and they stand in the chat's line about it.

use crate::harness::{
    Daemon, approval, assert_refused, command, event, events, history, last_results, next_ask,
    post, resolve, resume_note, rpc,
};
use forge::Client;
use forge_core::approval::{GrantScope as Scope, Resolution};
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalResolveParams, ApprovalStatus, GrantScope, Notification, RpcError, code,
    method,
};
use tokio::sync::mpsc::UnboundedReceiver;

const DOTENV: &str = "database-password-42";

/// Answer ask `id` with `words`.
async fn saying(
    client: &Client,
    id: u64,
    answer: GrantScope,
    words: &str,
) -> Result<ApprovalInfo, RpcError> {
    let params = ApprovalResolveParams {
        factory: None,
        id,
        answer,
        command: None,
        words: Some(words.into()),
    };
    let answered = client.call(method::APPROVAL_RESOLVE, params).await;
    answered.map_err(rpc)
}

/// developer, asking to run `sed` in a project with a `.env`.
struct Asking {
    d: Daemon,
    _project: tempfile::TempDir,
    client: Client,
    notes: UnboundedReceiver<Notification>,
    ask: u64,
}

impl Asking {
    async fn start() -> Self {
        let d = Daemon::start([command("sed -i s/a/b/ x"), FakeTurn::text("Done.")]).await;
        let dotenv = format!("DB_PASSWORD={DOTENV}\n");
        let project = d.new_project(&[(".env", &dotenv)]).await;
        let (client, mut notes) = d.watcher().await;
        post(&client, "all", "@developer fix x").await;
        let ask = next_ask(&mut notes).await;
        Self {
            d,
            _project: project,
            client,
            notes,
            ask,
        }
    }

    /// What the run is told of its call, once it's done.
    async fn told(&mut self) -> String {
        event(&mut self.notes, "run.completed", "run:1").await;
        last_results(&self.d).pop().expect("a result")
    }

    /// What the lead's chat says of your answer.
    async fn line(&self) -> String {
        let said = history(&self.client, "all").await;
        let mut lines = said.into_iter().map(|m| m.text);
        lines
            .find(|text| text.starts_with("You denied"))
            .expect("the line")
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_run_reads_why_you_said_no_and_the_chat_says_it() {
    let mut run = Asking::start().await;
    let taken = saying(&run.client, run.ask, GrantScope::Deny, " use edit_file\n").await;
    assert_eq!(taken.expect("taken").status, ApprovalStatus::Rejected);
    assert_eq!(run.told().await, "The person said no: use edit_file");
    assert_eq!(
        run.line().await,
        "You denied `sed -i s/a/b/ x`, and developer is told why: \"use edit_file\"."
    );
    let id = i64::try_from(run.ask).expect("an id");
    let kept = run.d.store();
    let kept = kept.read(move |c| forge_store::approvals::get(c, id)).await;
    let kept = kept.expect("read").expect("the ask").resolution;
    assert_eq!(
        kept.and_then(|answer| answer.words).as_deref(),
        Some("use edit_file")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_without_words_is_told_as_before() {
    let mut run = Asking::start().await;
    let taken = resolve(&run.client, run.ask, GrantScope::Deny, None).await;
    taken.expect("taken");
    let told = run.told().await;
    assert!(
        told.starts_with("You denied this; nothing was run."),
        "{told}"
    );
    assert_eq!(
        run.line().await,
        "You denied `sed -i s/a/b/ x`; developer is told nothing ran."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn words_that_cant_be_taken_leave_the_ask_open() {
    let run = Asking::start().await;
    let long = "é".repeat(4_001);
    for (answer, words, why) in [
        (GrantScope::Deny, "", "the words are empty"),
        (GrantScope::Deny, " \n\t", "the words are empty"),
        (GrantScope::Deny, long.as_str(), "at most 4000 characters"),
        (GrantScope::Once, "go on", "a yes takes no words"),
        (GrantScope::Run, "go on", "a yes takes no words"),
        (GrantScope::Mac, "go on", "a yes takes no words"),
        (GrantScope::Team, "go on", "a yes takes no words"),
        (GrantScope::Once, "", "a yes takes no words"),
    ] {
        let refused = saying(&run.client, run.ask, answer, words).await;
        assert_refused(&refused.expect_err(why), code::INVALID_PARAMS, why);
    }
    let asked = approval(&run.client, run.ask).await;
    assert_eq!(asked.status, ApprovalStatus::Pending);
    let longest = saying(&run.client, run.ask, GrantScope::Deny, &long[2..]).await;
    longest.expect("as long as they may be");
}

/// The bot, the chat, the log and the database get them without it.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_in_the_words_is_hidden() {
    let mut run = Asking::start().await;
    let words = format!("log in with {DOTENV} instead");
    let taken = saying(&run.client, run.ask, GrantScope::Deny, &words).await;
    taken.expect("taken");
    assert_eq!(
        run.told().await,
        "The person said no: log in with [redacted] instead"
    );
    let line = run.line().await;
    assert!(
        line.ends_with("told why: \"log in with [redacted] instead\"."),
        "{line}"
    );
    let log = serde_json::to_string(&events(&run.client).await).expect("JSON");
    assert!(!log.contains(DOTENV), "the log has it");
    let db = run.d.stored();
    assert!(db.contains("log in with [redacted] instead"), "it's kept");
    assert!(!db.contains(DOTENV), "the database has it");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_words_stand_when_an_ask_is_answered_twice() {
    let mut run = Asking::start().await;
    let first = saying(&run.client, run.ask, GrantScope::Deny, "use edit_file").await;
    first.expect("taken");
    let second = saying(&run.client, run.ask, GrantScope::Deny, "use write_file").await;
    assert_refused(
        &second.expect_err("answered"),
        code::CONFLICT,
        "is already rejected",
    );
    assert_eq!(run.told().await, "The person said no: use edit_file");
}

/// As if forged stopped right after storing your answer: the run that goes
/// on after the restart still reads your words.
#[tokio::test(flavor = "multi_thread")]
async fn your_words_outlive_a_restart_before_the_run_goes_on() {
    let Asking {
        mut d,
        _project,
        client,
        notes,
        ask,
    } = Asking::start().await;
    drop((client, notes));
    d.stop().await;
    let id = i64::try_from(ask).expect("an id");
    let no = Resolution {
        answer: Scope::Deny,
        command: None,
        rules: Vec::new(),
        words: Some("use edit_file".into()),
    };
    let stored = d.store();
    let stored = stored.write(0, move |tx| {
        forge_store::approvals::answer(tx, id, &no, "you")
    });
    stored.await.expect("stored");
    d.restart().await;
    let (_client, mut notes) = d.watcher_after(0).await;
    event(&mut notes, "run.completed", "run:1").await;
    let note = resume_note(&d);
    assert!(
        note.ends_with(":\nThe person said no: use edit_file"),
        "{note}"
    );
}
