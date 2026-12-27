//! A no to a permission ask that says why (spec §8.4): the run reads your
//! words in the call's result, and they stand in the chat's line about it.

use crate::harness::{
    Daemon, approval, assert_refused, command, event, events, history, last_results, next_ask,
    next_ask_of, post, resolve, resume_note, rpc,
};
use crate::mcp_calls::okd;
use crate::secrets::trusted;
use forge::Client;
use forge_core::approval::{GrantScope as Scope, Resolution};
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalResolveParams, ApprovalStatus, GrantScope, Notification,
    RpcError, code, method,
};
use serde_json::json;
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
    project: tempfile::TempDir,
    client: Client,
    notes: UnboundedReceiver<Notification>,
    ask: u64,
}

impl Asking {
    async fn start() -> Self {
        Self::to(command("sed -i s/a/b/ x")).await
    }

    /// developer, asking to make `call`.
    async fn to(call: FakeTurn) -> Self {
        let d = Daemon::start([call, FakeTurn::text("Done.")]).await;
        let dotenv = format!("DB_PASSWORD={DOTENV}\n");
        let files = [(".env", dotenv.as_str()), ("sub/x", "a\n")];
        let project = d.new_project(&files).await;
        let (client, mut notes) = d.watcher().await;
        post(&client, "all", "@developer fix x").await;
        let ask = next_ask(&mut notes).await;
        Self {
            d,
            project,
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

/// Who decided what of the run's calls, in order.
async fn decided(client: &Client) -> Vec<(String, String)> {
    let word = |v: &serde_json::Value| v.as_str().unwrap_or("nobody").to_string();
    let log = events(client).await.into_iter();
    log.filter(|e| e.kind == "permission.decided")
        .map(|e| (word(&e.data["outcome"]), word(&e.data["source"])))
        .collect()
}

/// What the log has of a call no rule covers that you said no to.
fn asked_and_denied() -> [(String, String); 2] {
    [("ask", "nobody"), ("deny", "you")].map(|(what, who)| (what.into(), who.into()))
}

/// Told only that its folder is gone, the bot would try it from another.
#[tokio::test(flavor = "multi_thread")]
async fn your_words_are_told_though_the_commands_folder_is_gone() {
    let call = json!({ "command": "touch ../marker", "cwd": "sub" });
    let mut run = Asking::to(FakeTurn::call("", "run_command", &call)).await;
    std::fs::remove_dir_all(run.project.path().join("sub")).expect("removed");
    let taken = saying(&run.client, run.ask, GrantScope::Deny, "use write_file").await;
    taken.expect("taken");
    assert_eq!(run.told().await, "The person said no: use write_file");
    assert!(!run.project.path().join("marker").exists(), "it didn't run");
    assert_eq!(decided(&run.client).await, asked_and_denied());
}

/// Both refuse, but only your words say what to do instead.
#[tokio::test(flavor = "multi_thread")]
async fn your_words_are_told_though_a_never_came_to_cover_the_call() {
    let Asking {
        mut d,
        project,
        client,
        mut notes,
        ask,
    } = Asking::to(command("touch marker")).await;
    let path = d.factory_path().join("bots/developer/bot.toml");
    let never = "[bot]\nid = \"developer\"\nname = \"Developer\"\n\n[permissions]\n\
                 commands = [{ rule = \"touch …\", mode = \"never\" }]\n";
    trusted(&client, &mut notes, &path, never).await;
    drop((client, notes));
    // The run goes on with the factory's files as they are now.
    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    let yes = resolve(&client, ask, GrantScope::Once, None).await;
    assert_refused(
        &yes.expect_err("the rule is in force"),
        code::CONFLICT,
        "never",
    );
    let taken = saying(&client, ask, GrantScope::Deny, "use write_file").await;
    taken.expect("taken");
    event(&mut notes, "run.completed", "run:1").await;
    let note = resume_note(&d);
    assert!(
        note.ends_with(":\nThe person said no: use write_file"),
        "{note}"
    );
    assert!(!project.path().join("marker").exists(), "it didn't run");
    assert_eq!(decided(&client).await, asked_and_denied());
}

/// A server whose entry changed offers nothing until you OK it again, so the
/// call can't even be read as one.
#[tokio::test(flavor = "multi_thread")]
async fn your_words_are_told_though_the_tool_isnt_offered_any_more() {
    let (mut d, client, mut notes) = okd("").await;
    d.fake.push([
        FakeTurn::call("", "github__fail", &json!({})),
        FakeTurn::text("Done."),
    ]);
    let number = post(&client, "all", "@developer fail").await.runs[0].number;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let servers = d.factory_path().join("mcp/servers.toml");
    let entry = std::fs::read_to_string(&servers).expect("servers.toml");
    let changed = format!("{entry}env = [\"EXTRA\"]\n");
    trusted(&client, &mut notes, &servers, &changed).await;
    drop((client, notes));
    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    let taken = saying(&client, ask.id, GrantScope::Deny, "ask in the chat").await;
    taken.expect("taken");
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    let note = resume_note(&d);
    assert!(
        note.ends_with(":\nThe person said no: ask in the chat"),
        "{note}"
    );
    assert_eq!(decided(&client).await, asked_and_denied());
}

/// As if forged stopped right after storing your answer: the run that goes
/// on after the restart still reads your words.
#[tokio::test(flavor = "multi_thread")]
async fn your_words_outlive_a_restart_before_the_run_goes_on() {
    let Asking {
        mut d,
        project: _project,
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
        said: None,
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
