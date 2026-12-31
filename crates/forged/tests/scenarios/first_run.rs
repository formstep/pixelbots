//! A new factory's first conversation (spec §13.1): nothing runs and nothing
//! of your code is read before you've answered whether the lead may read it.
//! A yes is for reading and nothing else. Your answer starts the lead, which
//! asks what you want; only what you write then may start a run that proposes
//! bots. What keeps the lead from starting is said in the chat.

use crate::bot_refusals::{docs, propose_bot};
use crate::harness::{
    Daemon, MAIN, all_approvals, all_results, approvals, command, event, eventually, git, history,
    last_results, next_ask_of, post, resolve, run_detail, runs,
};
use crate::phone_writes::{connected, refusal};
use crate::plans::{plan, propose, yes};
use crate::starting::{bots, init, made_for};
use forge::Client;
use forge_llm::{FakeTurn, LlmError};
use forge_phone::answer::Answer;
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalNotice, ApprovalResolveParams, ApprovalStatus, Ask,
    GrantScope, Notification, ReadCodeAsk, RunStatus, RunSummary, code, method,
};
use serde_json::json;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

const ASKS_WHAT: &str = "It's a shop in Rust. What do you want help with first?";

/// A repository with one commit and a README.
fn shop() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a folder");
    let top = dir.path();
    git(top, &["init", "-q", "-b", "main"]);
    forge_testkit::write(top, "README.md", "# Shop\n\nSells shirts.\n");
    git(top, &["add", "README.md"]);
    git(top, &["commit", "-q", "-m", "Say what it is"]);
    dir
}

fn reads(path: &str) -> FakeTurn {
    FakeTurn::call("", "read_file", &json!({ "path": path }))
}

/// A new factory for [`shop`], with these `turns` scripted, and the ask it
/// begins with.
struct New {
    d: Daemon,
    code: tempfile::TempDir,
    client: Client,
    notes: UnboundedReceiver<Notification>,
    ask: ApprovalInfo,
}

impl New {
    async fn factory(turns: impl IntoIterator<Item = FakeTurn>) -> Self {
        Self::on(Daemon::without_a_factory(turns).await).await
    }

    async fn on(d: Daemon) -> Self {
        let code = shop();
        made_for(&d, &d.client().await, code.path()).await;
        let (client, notes) = d.watcher().await;
        let [ask] = <[_; 1]>::try_from(approvals(&client).await).expect("one ask");
        Self {
            d,
            code,
            client,
            notes,
            ask,
        }
    }

    async fn answers(&self, answer: GrantScope) {
        let kept = resolve(&self.client, self.ask.id, answer, None).await;
        kept.expect("answered");
    }

    /// The first run, once it has ended.
    async fn first_run(&mut self) -> RunSummary {
        event(&mut self.notes, "run.completed", "run:1").await;
        run_detail(&self.client, 1).await.run
    }

    /// As if forged was killed before it kept your answer.
    fn forget_what_it_keeps(&self) {
        let local = self.d.factory_data().join("local.toml");
        let text = std::fs::read_to_string(&local).expect("local.toml");
        let mut table: toml::Table = toml::from_str(&text).expect("TOML");
        table.remove("grants");
        std::fs::write(local, table.to_string()).expect("local.toml");
    }

    /// What this Mac keeps for the lead.
    fn kept(&self) -> String {
        let local = self.d.factory_data().join("local.toml");
        let text = std::fs::read_to_string(local).unwrap_or_default();
        let table: toml::Table = toml::from_str(&text).expect("TOML");
        let grants = table.get("grants").and_then(|grants| grants.get("lead"));
        grants.map(ToString::to_string).unwrap_or_default()
    }
}

/// Reading files and Git's history, and nothing more.
const READING: &str = r#"[{ kind = "files", mode = "always", op = "read" }, { action = "read", kind = "git", mode = "always" }]"#;

#[tokio::test(flavor = "multi_thread")]
async fn a_new_factory_asks_whether_its_lead_may_read_your_code_and_runs_nothing() {
    let new = New::factory([]).await;
    let folder = new.code.path().canonicalize().expect("the code");
    let about = ReadCodeAsk {
        bot: "lead".into(),
        folder: folder.display().to_string(),
    };
    assert_eq!(new.ask.ask, Ask::ReadCode(about));
    assert_eq!((new.ask.run, &*new.ask.requested_by), (None, "forge"));
    let said = history(&new.client, "all").await;
    let [notice] = said.as_slice() else {
        panic!("one line: {said:?}")
    };
    let says = format!("May lead read your code in {}?", folder.display());
    assert!(notice.text.starts_with(&says), "{}", notice.text);
    let id = new.ask.id;
    let asks = ApprovalNotice::Asks { id, what: says };
    assert_eq!(notice.approval, Some(asks));
    assert_eq!(bots(&new.client).await, ["lead"]);

    // Not even one of the lead's own reports, which come in half a minute.
    new.d.clock.sleep(Duration::from_secs(3600));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(runs(&new.client).await, []);
    assert!(new.d.fake.requests().is_empty());
    assert_eq!(new.kept(), "");
}

/// The whole way: yes, the lead reads and asks what you want, you say so,
/// it proposes a project with its first bot, and your yes makes both.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_conversation_ends_in_the_bots_and_the_project_you_said_yes_to() {
    let mut proposal = plan(&[]);
    proposal["folder"] = "shop".into();
    proposal["bots"] = json!(["docs"]);
    proposal["new_bots"] = json!([docs()]);
    let turns = [
        reads("README.md"),
        command("git log --oneline"),
        FakeTurn::text(ASKS_WHAT),
        propose(&proposal),
        FakeTurn::text("That's my plan."),
    ];
    let mut new = New::factory(turns).await;
    new.answers(GrantScope::Once).await;
    let run = new.first_run().await;
    assert_eq!((&*run.bot, run.status), ("lead", RunStatus::Completed));
    let told = all_results(&new.d).concat();
    assert!(told.contains("Sells shirts."), "{told}");
    assert!(told.contains("Say what it is"), "{told}");
    let said = history(&new.client, "all").await;
    let said: Vec<_> = said.iter().map(|m| (&*m.author, &*m.text)).collect();
    let yes_said = ("forge", "You said yes: lead may read your code.");
    assert_eq!(said[1..], [yes_said, ("lead", ASKS_WHAT)]);
    assert_eq!(approvals(&new.client).await, [], "it asked for nothing");

    let run = post(&new.client, "all", "CSV export, and someone for the docs").await;
    assert_eq!(run.runs[0].bot, "lead");
    let asked = next_ask_of(&new.client, &mut new.notes, ApprovalKind::Plan).await;
    event(&mut new.notes, "run.completed", "run:2").await;
    assert_eq!(bots(&new.client).await, ["lead"]);
    yes(&new.client, asked.id).await.expect("it's made");
    assert_eq!(bots(&new.client).await, ["docs", "lead"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_is_kept_for_reading_alone() {
    let turns = [
        reads("README.md"),
        crate::harness::writes("README.md", "# Mine\n"),
        FakeTurn::text(ASKS_WHAT),
    ];
    let mut new = New::factory(turns).await;
    new.answers(GrantScope::Once).await;
    let asked = next_ask_of(&new.client, &mut new.notes, ApprovalKind::Permission).await;
    assert!(asked.id > new.ask.id, "it asks before it writes");
    assert_eq!(new.kept(), READING);
    let no = resolve(&new.client, asked.id, GrantScope::Deny, None).await;
    no.expect("denied");
    new.first_run().await;
}

/// With a no, the lead starts all the same, and asks as it needs to read.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_no_the_lead_starts_and_asks_before_it_reads() {
    let turns = [reads("README.md"), FakeTurn::text(ASKS_WHAT)];
    let mut new = New::factory(turns).await;
    new.answers(GrantScope::Deny).await;
    let asked = next_ask_of(&new.client, &mut new.notes, ApprovalKind::Permission).await;
    assert_eq!(new.kept(), "");
    let told = crate::harness::asked(&new.d, 0);
    assert!(told.contains("read none of it in this run"), "{told}");
    let no = resolve(&new.client, asked.id, GrantScope::Deny, None).await;
    no.expect("denied");
    new.first_run().await;
    let told = last_results(&new.d).concat();
    assert!(!told.contains("Sells shirts."), "{told}");
    let said = history(&new.client, "all").await;
    let no_said = "You said not now: lead asks before it reads any code.";
    assert!(said.iter().any(|m| m.text == no_said), "{said:?}");
}

/// There's nothing to ask: your first message starts the lead.
#[tokio::test(flavor = "multi_thread")]
async fn without_code_there_is_no_ask_and_your_message_starts_the_lead() {
    let empty = tempfile::tempdir().expect("a folder");
    git(empty.path(), &["init", "-q"]);
    let folder = json!({ "folder": { "name": "shop", "path": empty.path() } });
    for more in [json!({}), folder] {
        let d = Daemon::without_a_factory([FakeTurn::text("Hello!")]).await;
        let made = init(&d, &d.client().await, more).await;
        made.expect("a new factory");
        let (client, mut notes) = d.watcher().await;
        assert_eq!(approvals(&client).await, []);
        assert_eq!(history(&client, "all").await, []);
        assert_eq!(runs(&client).await, []);
        let run = &post(&client, "all", "I want to sell shirts").await.runs[0];
        assert_eq!(run.bot, "lead");
        event(&mut notes, "run.completed", "run:1").await;
    }
}

/// You may write before you answer. The answer is kept then, and starts
/// nothing: the lead is under way.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_after_you_wrote_to_the_lead_starts_no_second_run() {
    for (answer, kept) in [(GrantScope::Once, READING), (GrantScope::Deny, "")] {
        let mut new = New::factory([FakeTurn::text("Hello!")]).await;
        post(&new.client, "all", "hello?").await;
        new.first_run().await;
        new.answers(answer).await;
        assert_eq!(new.kept(), kept);
        assert_eq!(runs(&new.client).await.len(), 1);
        assert_eq!(approvals(&new.client).await, []);
    }
}

/// It's a yes or a no, once. Anything else keeps nothing and starts nothing.
#[tokio::test(flavor = "multi_thread")]
async fn it_takes_a_yes_or_a_no_once_and_nothing_else() {
    let mut new = New::factory([FakeTurn::text(ASKS_WHAT)]).await;
    let id = new.ask.id;
    let answer = |answer, command: Option<&str>, words: Option<&str>| ApprovalResolveParams {
        factory: None,
        id,
        answer,
        command: command.map(Into::into),
        words: words.map(Into::into),
    };
    for refused in [
        answer(GrantScope::Run, None, None),
        answer(GrantScope::Mac, None, None),
        answer(GrantScope::Team, None, None),
        answer(GrantScope::Once, Some("ls"), None),
        answer(GrantScope::Once, None, Some("and the rest")),
        answer(GrantScope::Deny, None, Some("not that folder")),
    ] {
        let taken = new
            .client
            .call::<_, ApprovalInfo>(method::APPROVAL_RESOLVE, refused.clone());
        let why = taken.await.map_err(crate::harness::rpc);
        let why = why.expect_err("refused");
        let codes = [code::INVALID_PARAMS, code::CONFLICT];
        assert!(codes.contains(&why.code), "{refused:?}: {why:?}");
        assert_eq!(new.kept(), "", "{refused:?}");
        assert_eq!(runs(&new.client).await, [], "{refused:?}");
        assert_eq!(approvals(&new.client).await.len(), 1, "{refused:?}");
    }

    new.answers(GrantScope::Deny).await;
    let again = resolve(&new.client, id, GrantScope::Once, None).await;
    let again = again.map_err(|e| e.code);
    assert_eq!(again.expect_err("it's answered"), code::CONFLICT);
    new.first_run().await;
    assert_eq!(new.kept(), "", "the no stands");
    assert_eq!(runs(&new.client).await.len(), 1);
}

/// It's answered on the Mac alone, where the folder is.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_shows_the_ask_and_cant_answer_it() {
    let new = New::factory([]).await;
    let (_relay, phone, mut connected) = connected(&new.d).await;
    let id = new.ask.id;
    let ask = connected.call(method::APPROVAL_GET, json!({ "id": id }));
    let ask = ask.await.expect("the ask");
    assert_eq!(ask["ask"]["kind"], "read_code");
    let on_the_mac = (code::FORBIDDEN, "answer this on the Mac".to_string());
    for answer in [Answer::Once, Answer::Deny] {
        let signed = phone.answers(MAIN, &ask, answer).expect("signed");
        let mut unsigned = signed.clone();
        unsigned
            .as_object_mut()
            .expect("params")
            .remove("signature");
        for sent in [signed, unsigned] {
            let refused = connected.call(method::APPROVAL_RESOLVE, sent).await;
            assert_eq!(refusal(refused), on_the_mac);
        }
    }
    assert_eq!(new.kept(), "");
    assert_eq!(runs(&new.client).await, []);
    let status = approvals(&new.client).await[0].status;
    assert_eq!(status, ApprovalStatus::Pending);
}

/// No message of yours started it, so it proposes nothing, whichever way you
/// answered. Your reply starts the run that may.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_run_cant_propose_bots_or_projects() {
    for answer in [GrantScope::Once, GrantScope::Deny] {
        let mut proposal = plan(&[]);
        proposal["folder"] = "shop".into();
        proposal["bots"] = json!([]);
        let turns = [
            propose_bot(&docs()),
            propose(&proposal),
            FakeTurn::call("", "read_bot", &json!({ "bot": "lead" })),
            FakeTurn::text(ASKS_WHAT),
            propose_bot(&docs()),
            FakeTurn::text("I propose Docs."),
        ];
        let mut new = New::factory(turns).await;
        new.answers(answer).await;
        new.first_run().await;
        let told = last_results(&new.d);
        assert_eq!(told.len(), 3, "{told:?}");
        for refused in &told {
            let why = "Only a run the person started with their own message";
            assert!(refused.contains(why), "{refused}");
        }
        let kinds: Vec<_> = all_approvals(&new.client).await;
        assert_eq!(kinds.len(), 1, "it asked for nothing: {kinds:?}");

        post(&new.client, "all", "someone for the docs").await;
        next_ask_of(&new.client, &mut new.notes, ApprovalKind::NewBot).await;
        event(&mut new.notes, "run.completed", "run:2").await;
    }
}

/// The last thing Forge said in the chat, once the first run has failed.
async fn why_not(new: &mut New) -> String {
    event(&mut new.notes, "run.failed", "run:1").await;
    let said = history(&new.client, "all").await;
    let bots: Vec<_> = said.iter().filter(|m| m.author == "lead").collect();
    assert!(bots.is_empty(), "the lead said none of it: {bots:?}");
    let last = said.last().expect("a line");
    assert_eq!(last.author, "forge");
    last.text.clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn without_claude_code_the_chat_says_so_and_your_next_message_tries_again() {
    let mut d = Daemon::without_a_factory([FakeTurn::text("Hello!")]).await;
    let fake = d.claude.take().expect("the fake one");
    let bin = d.home.path().join("bin");
    std::fs::create_dir(&bin).expect("a folder on the PATH");
    d.restart().await;
    let mut new = New::on(d).await;
    new.answers(GrantScope::Once).await;
    let why = why_not(&mut new).await;
    assert_eq!(
        why,
        "run #1 failed: Claude Code isn't installed: there's no `claude` on your PATH. Install \
         it, run `claude` once in a terminal to log in, then ask again"
    );
    std::os::unix::fs::symlink(fake, bin.join("claude")).expect("installed");
    post(&new.client, "all", "and now?").await;
    event(&mut new.notes, "run.completed", "run:2").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_its_login_the_chat_says_so_and_your_next_message_tries_again() {
    let d = Daemon::without_a_factory([FakeTurn::text("Hello!")]).await;
    let logged_out = d.home.path().join("logged-out");
    std::fs::write(&logged_out, "").expect("logged out");
    let mut new = New::on(d).await;
    new.answers(GrantScope::Once).await;
    let why = why_not(&mut new).await;
    assert_eq!(
        why,
        "run #1 failed: Claude Code isn't logged in on this Mac. Run `claude` in a terminal and \
         log in, then ask again"
    );
    std::fs::remove_file(&logged_out).expect("logged in");
    post(&new.client, "all", "and now?").await;
    event(&mut new.notes, "run.completed", "run:2").await;
}

/// It waits for the reset and goes on by itself, still allowed to read.
#[tokio::test(flavor = "multi_thread")]
async fn at_your_limit_the_chat_says_so_and_the_lead_goes_on_once_its_over() {
    let limit = FakeTurn::Fail(LlmError::RateLimited { retry_after: None });
    let turns = [limit, reads("README.md"), FakeTurn::text(ASKS_WHAT)];
    let mut new = New::factory(turns).await;
    new.answers(GrantScope::Once).await;
    let says = "lead reached your Claude limit";
    eventually("the limit is said", async || {
        let said = history(&new.client, "all").await;
        said.into_iter().find(|m| m.text == says)
    })
    .await;
    assert_eq!(
        run_detail(&new.client, 1).await.run.status,
        RunStatus::Waiting
    );
    new.d.clock.sleep(Duration::from_secs(2 * 3600));
    new.first_run().await;
    let told = all_results(&new.d).concat();
    assert!(told.contains("Sells shirts."), "{told}");
}

/// The answer and the run are one write; what `local.toml` keeps comes after
/// it. A yes that forged was stopped before it kept is kept as it starts
/// again, if the run hasn't started: what you took back since stays so.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_that_wasnt_kept_yet_is_kept_as_forged_starts_again() {
    for (answer, first_run, kept) in [
        (GrantScope::Once, "queued", READING),
        (GrantScope::Deny, "queued", ""),
        (GrantScope::Once, "failed", ""),
    ] {
        // Its run can't start: there's no Claude Code yet.
        let mut d = Daemon::without_a_factory([FakeTurn::text(ASKS_WHAT)]).await;
        let fake = d.claude.take();
        d.restart().await;
        let mut new = New::on(d).await;
        new.answers(answer).await;
        event(&mut new.notes, "run.failed", "run:1").await;
        new.d.stop().await;
        new.forget_what_it_keeps();
        let as_it_was = move |tx: &mut forge_store::Tx<'_>| {
            let sql = "UPDATE runs SET status = ?1, error = NULL";
            Ok(tx.conn().execute(sql, [first_run]).map(drop)?)
        };
        let store = new.d.stopped_store();
        store.write(1, as_it_was).await.expect("as it was");
        drop(store);
        new.d.claude = fake;
        new.d.boot().await;
        assert_eq!(new.kept(), kept, "{answer:?}, {first_run}");
        if first_run == "queued" {
            let client = new.d.client().await;
            eventually("the first run is over", async || {
                let run = run_detail(&client, 1).await.run;
                (run.status == RunStatus::Completed).then_some(())
            })
            .await;
        }
    }
}
