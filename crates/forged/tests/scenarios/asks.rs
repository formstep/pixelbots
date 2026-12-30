//! Permission asks (spec §8.4): a call the rules don't allow waits for your
//! answer, and the answer reaches exactly as far as you said.

use crate::harness::{
    Daemon, approval, approval_notices, approvals, bot_toml, event, events, history, last_results,
    next_ask, next_ask_of, permission, post, reload, resolve, resume_note, run_answering,
    run_detail,
};
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalKind, ApprovalNotice, ApprovalStatus, Ending, GrantScope, Keep, RunListParams,
    RunParams, RunStatus, RunSummary, code, method,
};
use serde_json::json;

/// The model asks to run `line`, saying why.
fn command(line: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "run_command",
        &json!({ "command": line, "reason": "to check" }),
    )
}

/// The line of a resume note for the command `line`, which a stopped
/// session asked about: what became of it.
fn ran(line: &str, result: &str) -> String {
    let call = json!({ "command": line, "reason": "to check" });
    format!("- `run_command` {call}:\n{result}")
}

const DENIED: &str =
    "You denied this; nothing was run. Don't try it another way; ask in the chat if you need it.";

/// A terminal drops an escape sequence with all it carries: between one's
/// start and its end a line could hold a whole command. The ask, and the
/// notice you may answer from, show it.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_hidden_in_an_escape_sequence_is_shown_in_its_ask() {
    let line = "echo '\u{1b}]0;' ; touch \u{202e}hidden ; echo '\u{7}'";
    let d = Daemon::start([
        FakeTurn::call(
            "",
            "run_command",
            &json!({ "command": line, "reason": "a\u{1b}]0;look\u{7}\nb" }),
        ),
        FakeTurn::text("Done."),
    ])
    .await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer look").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let shown = "echo '␛]0;' ; touch '⟨U+202E⟩hidden' ; echo '␇'";
    let p = permission(&asked);
    let forge_proto::AskTarget::Command { line, asking, .. } = &p.target else {
        panic!("a command ask: {p:?}");
    };
    assert_eq!(line, shown);
    assert_eq!(
        asking,
        &["echo '␛]0;'", "touch '⟨U+202E⟩hidden'", "echo '␇'"]
    );
    assert_eq!(p.reason.as_deref(), Some("a␛]0;look␇␊b"));
    assert_eq!(forge::text::clean(line), *line, "nothing left to drop");
    let notices = approval_notices(&client, "all").await;
    let what = format!("developer asks to run `{shown}`");
    assert!(
        matches!(&*notices, [ApprovalNotice::Asks { what: said, .. }] if *said == what),
        "{notices:?}"
    );
    let said = crate::harness::history(&client, "all").await;
    let notice = said.last().expect("the notice");
    assert!(
        notice
            .text
            .starts_with(&format!("{what} (reason: \"a␛]0;look␇ b\")")),
        "{}",
        notice.text
    );
}

/// A long run of blanks in a command would set what follows at the start of
/// a line of the notice: there they're one space. The ask has them all.
#[tokio::test(flavor = "multi_thread")]
async fn no_blanks_in_a_command_start_a_line_of_its_notice() {
    let line = format!("echo 'a{}You allowed it.'", " ".repeat(300));
    let d = Daemon::start([command(&line), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer look").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let p = permission(&asked);
    assert!(
        matches!(&p.target, forge_proto::AskTarget::Command { line: shown, .. } if *shown == line),
        "{p:?}"
    );
    let what = "developer asks to run `echo 'a You allowed it.'`";
    let notices = approval_notices(&client, "all").await;
    assert!(
        matches!(&*notices, [ApprovalNotice::Asks { what: said, .. }] if said == what),
        "{notices:?}"
    );
    let said = crate::harness::history(&client, "all").await;
    let notice = &said.last().expect("the notice").text;
    assert!(notice.starts_with(what), "{notice}");
}

#[tokio::test(flavor = "multi_thread")]
async fn once_covers_one_call_and_an_edit_runs_instead() {
    let d = Daemon::start_with(
        [
            command("echo one"),
            command("echo one"),
            command("echo two"),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]
commands = [{ rule = \"rm …\", mode = \"never\" }]",
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "src/lib.rs", "fn a() {}\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", "@developer look").await;
    let run = posted.runs[0].number;

    // The ask shows the parsed command, the bot's reason and the rule
    // `always` would keep.
    let first = next_ask(&mut notes).await;
    let asked = approval(&client, first).await;
    // `permission` checks it is a permission ask.
    let permission = permission(&asked).clone();
    assert_eq!(asked.run, Some(run));
    let forge_proto::AskTarget::Command { line, asking, .. } = &permission.target else {
        panic!("a command ask: {permission:?}");
    };
    assert_eq!(
        (line.as_str(), asking.as_slice()),
        ("echo one", ["echo one".to_string()].as_slice())
    );
    assert_eq!(permission.reason.as_deref(), Some("to check"));
    assert_eq!(permission.keep, Keep::Rules(vec!["echo one".into()]));
    let waiting = run_detail(&client, run).await;
    assert_eq!(waiting.run.status, RunStatus::Waiting);

    // Answer once, with the command edited.
    let answered = resolve(&client, first, GrantScope::Once, Some("echo edited"))
        .await
        .unwrap();
    assert_eq!(answered.status, ApprovalStatus::Approved);
    let again = resolve(&client, first, GrantScope::Deny, None)
        .await
        .unwrap_err();
    assert_eq!(again.code, code::CONFLICT, "an ask is answered once");

    // The same command again asks again: `once` was for that call only.
    let second = next_ask(&mut notes).await;
    assert_ne!(second, first);
    resolve(&client, second, GrantScope::Deny, None)
        .await
        .unwrap();

    // Edits that can't run or that hold a `never` are refused; the ask stays.
    let third = next_ask(&mut notes).await;
    for (edit, code, says) in [
        ("echo $HOME", code::INVALID_PARAMS, "$"),
        ("echo [redacted]", code::INVALID_PARAMS, "how Forge shows"),
        ("echo two && rm -rf src", code::CONFLICT, "rule `rm …`"),
    ] {
        let bad = resolve(&client, third, GrantScope::Once, Some(edit))
            .await
            .unwrap_err();
        assert_eq!(bad.code, code, "{edit}: {}", bad.message);
        assert!(bad.message.contains(says), "{edit}: {}", bad.message);
    }
    resolve(&client, third, GrantScope::Once, None)
        .await
        .unwrap();

    event(&mut notes, "run.completed", &format!("run:{run}")).await;
    let results = last_results(&d);
    assert_eq!(
        results,
        [
            "You changed the command before allowing it.\n$ echo edited\nedited\n[exit code 0]",
            DENIED,
            "$ echo two\ntwo\n[exit code 0]",
        ]
    );
    assert!(dir.path().join("src/lib.rs").exists());
    assert_eq!(
        decisions(&client).await,
        [
            "ask null",
            "allow \"you\"",
            "ask null",
            "deny \"you\"",
            "ask null",
            "allow \"you\""
        ]
    );
    let answered = |answer, edited| Some(Ending::Answered { answer, edited });
    let (edited, no, once) = (
        answered(GrantScope::Once, true),
        answered(GrantScope::Deny, false),
        answered(GrantScope::Once, false),
    );
    // Of each, its ask and your answer.
    let said = [edited, edited, no, no, once, once];
    assert_eq!(how_asks_ended(&client).await, said);
}

/// How the ask that each notice in the lead's chat is about ended.
async fn how_asks_ended(client: &forge::Client) -> Vec<Option<Ending>> {
    let about = approval_notices(client, "all").await.len();
    let said = history(client, "all").await;
    let notices = said.iter().filter(|m| m.approval.is_some());
    let how: Vec<_> = notices.map(|m| m.ended.map(|e| e.how)).collect();
    assert_eq!(how.len(), about);
    how
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_and_your_answer_say_which_ask_they_are_about() {
    let token = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
    let d = Daemon::start([
        command(&format!("echo {token}")),
        command("echo two"),
        FakeTurn::text("Done."),
    ])
    .await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer look").await;
    let first = next_ask(&mut notes).await;
    resolve(&client, first, GrantScope::Once, None)
        .await
        .unwrap();
    let second = next_ask(&mut notes).await;
    resolve(&client, second, GrantScope::Deny, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:1").await;

    // What each ask asks is said in a line, without its reason, how to
    // answer or a secret.
    let asks = |id, line: &str| ApprovalNotice::Asks {
        id,
        what: format!("developer asks to run `{line}`"),
    };
    assert_eq!(
        approval_notices(&client, "all").await,
        [
            asks(first, "echo [redacted]"),
            ApprovalNotice::Answers { id: first },
            asks(second, "echo two"),
            ApprovalNotice::Answers { id: second },
        ]
    );
}

/// Every permission decision so far: its outcome and who decided.
async fn decisions(client: &forge::Client) -> Vec<String> {
    events(client)
        .await
        .into_iter()
        .filter(|e| e.kind == "permission.decided")
        .map(|e| {
            format!(
                "{} {}",
                e.data["outcome"].as_str().unwrap_or("?"),
                e.data["source"]
            )
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn grants_reach_only_where_they_were_given() {
    let d = Daemon::start([
        // Run 1, developer: `echo hello there …` allowed for the run, so
        // the second call doesn't ask.
        command("echo hello there a"),
        command("echo hello there b"),
        FakeTurn::text("1"),
        // Run 2, developer: the run grant is gone; allowed on this Mac.
        command("echo hello there c"),
        FakeTurn::text("2"),
        // Run 3, developer: your grant on this Mac applies.
        command("echo hello there d"),
        FakeTurn::text("3"),
        // Run 4, lead: your grant was for developer only.
        command("echo hello there e"),
        FakeTurn::text("4"),
        // Run 5, lead: shared with the team, as a proposal.
        command("ls"),
        FakeTurn::text("5"),
    ])
    .await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let run = GrantScope::Run;

    run_answering(
        &client,
        &mut notes,
        "@developer a",
        &[(run, None)],
        "completed",
    )
    .await;
    assert_eq!(
        last_results(&d),
        [
            "$ echo hello there a\nhello there a\n[exit code 0]",
            "$ echo hello there b\nhello there b\n[exit code 0]"
        ]
    );
    run_answering(
        &client,
        &mut notes,
        "@developer c",
        &[(GrantScope::Mac, None)],
        "completed",
    )
    .await;
    run_answering(&client, &mut notes, "@developer d", &[], "completed").await;
    assert_eq!(
        last_results(&d),
        ["$ echo hello there d\nhello there d\n[exit code 0]"]
    );
    let local = d.home.path().join("factories/test-factory/local.toml");
    let text = std::fs::read_to_string(local).unwrap();
    assert!(
        text.contains("[[grants.developer]]") && text.contains("echo hello there …"),
        "{text}"
    );

    run_answering(
        &client,
        &mut notes,
        "@lead e",
        &[(GrantScope::Deny, None)],
        "completed",
    )
    .await;
    assert_eq!(last_results(&d), [DENIED]);

    run_answering(
        &client,
        &mut notes,
        "@lead ls",
        &[(GrantScope::Team, None)],
        "completed",
    )
    .await;
    assert!(last_results(&d)[0].starts_with("$ ls\n"));
    let open = approvals(&client).await;
    assert_eq!(open.len(), 1, "{open:?}");
    assert_eq!(open[0].ask.kind(), ApprovalKind::Proposal);
    assert_eq!(open[0].requested_by, "lead");
    let text =
        std::fs::read_to_string(d.home.path().join("factories/test-factory/local.toml")).unwrap();
    assert!(
        !text.contains("lead"),
        "a team answer isn't a Mac grant: {text}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_cap_asks_again_after_a_grant() {
    let d = Daemon::start_with(
        [
            command("head -n 1 a.txt"),
            command("head -n 1 a.txt"),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]\ncommands = [{ rule = \"head …\", mode = \"always\" }]",
            );
            forge_testkit::write(
                f,
                "policies/caps.toml",
                "commands = [{ rule = \"head …\", mode = \"ask\" }]\n",
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "a.txt", "first\nsecond\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    // A grant could never lift the cap, so only once or deny is taken.
    post(&client, "all", "@developer look").await;
    let first = next_ask(&mut notes).await;
    for keep in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, first, keep, None).await.unwrap_err();
        assert_eq!(refused.code, code::CONFLICT);
        assert_eq!(
            refused.message,
            "a factory policy asks each time for this command; allow it once or deny it"
        );
    }
    resolve(&client, first, GrantScope::Once, None)
        .await
        .unwrap();
    let second = next_ask(&mut notes).await;
    resolve(&client, second, GrantScope::Deny, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(
        last_results(&d),
        ["$ head -n 1 a.txt\nfirst\n[exit code 0]", DENIED]
    );
    let local = d.home.path().join("factories/test-factory/local.toml");
    assert!(
        std::fs::read_to_string(local).map_or(true, |t| !t.contains("head")),
        "nothing was kept"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_outlives_a_restart_and_a_cancel_closes_it() {
    let mut d = Daemon::start([
        command("echo later"),
        FakeTurn::text("Done."),
        command("echo never"),
    ])
    .await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer one").await;
    let first = next_ask(&mut notes).await;
    drop((client, notes));

    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    let waiting = run_detail(&client, 1).await;
    assert_eq!(
        waiting.run.status,
        RunStatus::Waiting,
        "not interrupted by the restart"
    );
    resolve(&client, first, GrantScope::Once, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    assert!(resume_note(&d).ends_with(&ran("echo later", "$ echo later\nlater\n[exit code 0]")));

    post(&client, "all", "@developer two").await;
    let second = next_ask(&mut notes).await;
    let waits = how_asks_ended(&client).await;
    assert_eq!(
        waits.last(),
        Some(&None),
        "nothing is said of one that waits"
    );
    let _: RunSummary = client
        .call(
            method::RUN_CANCEL,
            RunParams {
                factory: None,
                run: 2,
            },
        )
        .await
        .unwrap();
    let late = resolve(&client, second, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(late.code, code::CONFLICT);
    let closed = approval(&client, second).await;
    assert_eq!(closed.status, ApprovalStatus::Expired);
    let how = how_asks_ended(&client).await;
    assert_eq!(how.last(), Some(&Some(Ending::Expired)));
    assert_eq!(
        run_detail(&client, 2).await.run.status,
        RunStatus::Cancelled
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_given_while_forged_was_down_goes_on_after_a_restart() {
    let mut d = Daemon::start([command("echo later"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer one").await;
    let asked = next_ask(&mut notes).await;
    drop((client, notes));
    d.stop().await;

    // As if forged stopped right after storing your answer.
    let id = i64::try_from(asked).unwrap();
    d.store()
        .write(0, move |tx| {
            forge_store::approvals::answer(
                tx,
                id,
                &forge_core::approval::Resolution {
                    answer: forge_core::approval::GrantScope::Once,
                    command: None,
                    rules: Vec::new(),
                    words: None,
                    said: None,
                },
                "you",
            )
        })
        .await
        .unwrap();
    d.restart().await;
    let (client, mut notes) = d.watcher_after(0).await;
    event(&mut notes, "run.completed", "run:1").await;
    assert!(resume_note(&d).ends_with(&ran("echo later", "$ echo later\nlater\n[exit code 0]")));
    let ran = events(&client)
        .await
        .into_iter()
        .filter(|e| e.kind == "permission.decided" && e.data["outcome"] == "allow")
        .count();
    assert_eq!(ran, 1, "the command ran once");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mac_answer_that_loses_the_race_grants_nothing() {
    // Distinct programs, so a grant for one never covers the next.
    const PROGRAMS: [&str; 6] = ["pwd", "date", "uname", "whoami", "hostname", "id"];
    let mut turns: Vec<FakeTurn> = PROGRAMS.iter().map(|p| command(p)).collect();
    turns.push(FakeTurn::text("Done."));
    let d = Daemon::start(turns).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let other = d.client().await;
    let local = d.home.path().join("factories/test-factory/local.toml");
    post(&client, "all", "@developer go").await;
    for program in PROGRAMS {
        let id = next_ask(&mut notes).await;
        let (deny, mac) = tokio::join!(
            resolve(&client, id, GrantScope::Deny, None),
            resolve(&other, id, GrantScope::Mac, None),
        );
        assert!(
            deny.is_ok() != mac.is_ok(),
            "one answer is taken: {program}"
        );
        let granted = std::fs::read_to_string(&local)
            .unwrap_or_default()
            .contains(&format!("\"{program}"));
        assert_eq!(
            granted,
            mac.is_ok(),
            "`{program}` is kept on this Mac only if that answer was taken"
        );
    }
    event(&mut notes, "run.completed", "run:1").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_for_a_run_that_stopped_waiting_is_refused() {
    let d = Daemon::start([command("echo never"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@developer one").await.runs[0].number;
    let asked = next_ask(&mut notes).await;
    d.stop_waiting(number).await;
    for answer in [GrantScope::Once, GrantScope::Mac, GrantScope::Deny] {
        let refused = resolve(&client, asked, answer, None).await.unwrap_err();
        assert_eq!(refused.code, code::CONFLICT);
        assert_eq!(
            refused.message,
            format!("the run that asked approval {asked} isn't waiting anymore")
        );
    }
    let local = d.home.path().join("factories/test-factory/local.toml");
    let kept = std::fs::read_to_string(local).unwrap_or_default();
    assert!(!kept.contains("echo"), "nothing kept on this Mac: {kept}");
    assert_eq!(
        run_detail(&client, number).await.run.status,
        RunStatus::Suspended,
        "and nothing ran"
    );
}

/// What waits for you is listed however many runs are newer.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_waits_is_listed_after_the_newest() {
    let d = Daemon::start([command("echo hi"), FakeTurn::text("Hello.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let waits = post(&client, "all", "@developer one").await.runs[0].number;
    next_ask(&mut notes).await;
    let done = post(&client, "all", "@developer two").await.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{done}")).await;
    let params = RunListParams {
        factory: None,
        limit: 1,
    };
    let listed: Vec<RunSummary> = client.call(method::RUN_LIST, params).await.unwrap();
    let listed: Vec<_> = listed.iter().map(|r| (r.number, r.status)).collect();
    let expected = [(done, RunStatus::Completed), (waits, RunStatus::Waiting)];
    assert_eq!(listed, expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_closed_without_an_answer_runs_nothing() {
    let mut d = Daemon::start([command("echo never"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer one").await;
    let asked = next_ask(&mut notes).await;
    drop((client, notes));
    d.stop().await;

    // Closed by something other than an answer while forged was down.
    let id = i64::try_from(asked).unwrap();
    d.store()
        .write(0, move |tx| {
            forge_store::approvals::close(tx, id, forge_core::approval::Closed::Superseded, "forge")
        })
        .await
        .unwrap();
    d.restart().await;
    let (client, mut notes) = d.watcher_after(0).await;
    event(&mut notes, "run.completed", "run:1").await;
    assert!(resume_note(&d).ends_with(&ran(
        "echo never",
        "This ask was closed without an answer; nothing was run."
    )));
    let ran = events(&client)
        .await
        .into_iter()
        .any(|e| e.kind == "permission.decided" && e.data["outcome"] == "allow");
    assert!(!ran, "nothing was allowed");
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_that_cant_be_taken_are_refused() {
    let d = Daemon::start_with(
        [
            // Run 1: a delete the bot may only do when you say so.
            FakeTurn::call("", "read_file", &json!({ "path": "a.txt" })),
            FakeTurn::call("", "read_file", &json!({ "path": "b.txt" })),
            FakeTurn::call("", "delete_file", &json!({ "path": "a.txt" })),
            FakeTurn::call("", "delete_file", &json!({ "path": "b.txt" })),
            FakeTurn::text("1"),
            // Run 2: a command written as `…`, which no rule can keep.
            command("echo …"),
            FakeTurn::text("2"),
            // Run 3: your edit writes outside the project.
            command("echo inside"),
            FakeTurn::text("3"),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]\nfiles = { read = \"always\", write = \"always\" }",
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    forge_testkit::write(&project, "a.txt", "a\n");
    forge_testkit::write(&project, "b.txt", "b\n");
    d.link(&project).await;
    let (client, mut notes) = d.watcher().await;

    let none = resolve(&client, 999, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(none.code, code::NOT_FOUND);

    // A file ask: no edit; allowed once, the next delete asks again.
    post(&client, "all", "@developer tidy").await;
    let delete = next_ask(&mut notes).await;
    let edit = resolve(&client, delete, GrantScope::Once, Some("rm a.txt"))
        .await
        .unwrap_err();
    assert_eq!(
        (edit.code, edit.message.as_str()),
        (code::INVALID_PARAMS, "only a command can be edited")
    );
    resolve(&client, delete, GrantScope::Once, None)
        .await
        .unwrap();
    let again = next_ask(&mut notes).await;
    assert_ne!(again, delete, "once covers one call");
    resolve(&client, again, GrantScope::Deny, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    assert!(!project.join("a.txt").exists() && project.join("b.txt").exists());

    // No rule can keep `echo …`: only once or deny.
    post(&client, "all", "@developer dots").await;
    let dots = next_ask(&mut notes).await;
    for keep in [GrantScope::Run, GrantScope::Mac] {
        let refused = resolve(&client, dots, keep, None).await.unwrap_err();
        assert_eq!(refused.code, code::CONFLICT);
        assert_eq!(
            refused.message,
            "this command can't be kept as a rule; allow it once or deny it"
        );
    }
    resolve(&client, dots, GrantScope::Deny, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:2").await;

    // An edit is checked where it would act: it can't write outside.
    post(&client, "all", "@developer out").await;
    let out = next_ask(&mut notes).await;
    resolve(&client, out, GrantScope::Once, Some("echo x > ../out"))
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:3").await;
    let result = last_results(&d).pop().unwrap();
    assert!(
        result.starts_with("You changed the command, and it can't run:"),
        "{result}"
    );
    assert!(!dir.path().join("out").exists(), "nothing was written");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_team_proposal_isnt_answered_as_an_ask() {
    let d = Daemon::start([command("ls"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    run_answering(
        &client,
        &mut notes,
        "@developer ls",
        &[(GrantScope::Team, None)],
        "completed",
    )
    .await;
    let open = approvals(&client).await;
    let proposal = open
        .iter()
        .find(|a| a.ask.kind() == ApprovalKind::Proposal)
        .unwrap();
    // It's accepted or rejected (`proposals`), never kept as a grant.
    for keep in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, proposal.id, keep, None).await.unwrap_err();
        assert_eq!(refused.code, code::CONFLICT, "{keep:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keep_answer_keeps_only_rules_you_were_shown() {
    let d = Daemon::start([command("echo same"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    let asked = next_ask(&mut notes).await;

    // The card shows the rules of the command as asked: an edit is allowed
    // once only.
    for keep in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let kept = resolve(&client, asked, keep, Some("echo other"))
            .await
            .expect_err("an edit can't keep a rule");
        assert_eq!(kept.code, code::CONFLICT);
        assert!(
            kept.message
                .contains("an edited command can be allowed once"),
            "{}",
            kept.message
        );
    }

    // Meanwhile the bot's own rules come to allow it.
    bot_toml(
        d.factory_path(),
        "developer",
        "[permissions]\ncommands = [{ rule = \"echo …\", mode = \"always\" }]",
    );
    reload(&client).await;
    let trust = next_ask_of(&client, &mut notes, ApprovalKind::Trust).await;
    resolve(&client, trust.id, GrantScope::Once, None)
        .await
        .unwrap();

    for keep in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, asked, keep, None).await.unwrap_err();
        assert_eq!(refused.code, code::CONFLICT);
        assert!(
            refused.message.contains("nothing in it needs a rule"),
            "{}",
            refused.message
        );
    }
    resolve(&client, asked, GrantScope::Once, None)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_cap_on_files_leaves_only_once_or_deny() {
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "read_file", &json!({ "path": "a.txt" })),
            FakeTurn::call("", "delete_file", &json!({ "path": "a.txt" })),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]\nfiles = { read = \"always\", delete = \"always\" }",
            );
            forge_testkit::write(f, "policies/caps.toml", "files = { delete = \"ask\" }\n");
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "a.txt", "a\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer tidy").await;
    let shown = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert!(!permission(&shown).keepable(), "the card offers no rule");
    let asked = shown.id;
    for keep in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, asked, keep, None).await.unwrap_err();
        assert_eq!(
            (refused.code, refused.message.as_str()),
            (
                code::CONFLICT,
                "a factory policy asks each time for files.delete; allow it once or deny it"
            )
        );
    }

    // The cap goes, and you trust that: the card still offered only once.
    std::fs::remove_file(d.factory_path().join("policies/caps.toml")).unwrap();
    reload(&client).await;
    let trust = next_ask_of(&client, &mut notes, ApprovalKind::Trust).await;
    resolve(&client, trust.id, GrantScope::Once, None)
        .await
        .unwrap();
    let refused = resolve(&client, asked, GrantScope::Mac, None)
        .await
        .unwrap_err();
    assert_eq!(
        (refused.code, refused.message.as_str()),
        (
            code::CONFLICT,
            "the card offered only once or deny; allow it once or deny it"
        )
    );
    resolve(&client, asked, GrantScope::Deny, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    // Your denial stands though the rules now allow deleting.
    assert_eq!(last_results(&d).last().map(String::as_str), Some(DENIED));
    assert!(dir.path().join("a.txt").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keep_answer_never_keeps_a_rule_the_card_didnt_show() {
    let d = Daemon::start_with([command("ls && echo two"), FakeTurn::text("Done.")], |f| {
        bot_toml(
            f,
            "developer",
            "[permissions]\ncommands = [{ rule = \"ls\", mode = \"always\" }]",
        );
    })
    .await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer look").await;
    let shown = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert_eq!(
        permission(&shown).keep,
        Keep::Rules(vec!["echo two".into()])
    );

    // While it waits, `ls` comes to need asking too.
    let path = d.factory_path().join("bots/developer/bot.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("mode = \"always\"", "mode = \"ask\"")).unwrap();
    reload(&client).await;
    let trust = next_ask_of(&client, &mut notes, ApprovalKind::Trust).await;
    resolve(&client, trust.id, GrantScope::Once, None)
        .await
        .unwrap();

    for keep in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, shown.id, keep, None).await.unwrap_err();
        assert_eq!(
            (refused.code, refused.message.as_str()),
            (
                code::CONFLICT,
                "the rules changed since you were asked, and `ls` would be kept too; \
                 allow it once or deny it"
            )
        );
    }
    let local = d.home.path().join("factories/test-factory/local.toml");
    let kept = std::fs::read_to_string(&local).unwrap();
    assert!(
        !kept.contains("echo two") && !kept.contains("rule"),
        "{kept}"
    );
    resolve(&client, shown.id, GrantScope::Once, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:1").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broken_factory_allows_nothing_but_takes_a_denial() {
    let d = Daemon::start([command("echo hi"), FakeTurn::text("Done.")]).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    let asked = next_ask(&mut notes).await;

    // You trust a bot.toml that doesn't load: the factory can't be used.
    bot_toml(d.factory_path(), "developer", "[[[");
    reload(&client).await;
    let trust = next_ask_of(&client, &mut notes, ApprovalKind::Trust).await;
    resolve(&client, trust.id, GrantScope::Once, None)
        .await
        .unwrap();

    for allow in [GrantScope::Once, GrantScope::Run, GrantScope::Mac] {
        let refused = resolve(&client, asked, allow, None).await.unwrap_err();
        assert_eq!(refused.code, code::CONFLICT);
        assert!(
            refused.message.starts_with("the factory can't be used"),
            "{}",
            refused.message
        );
    }
    resolve(&client, asked, GrantScope::Deny, None)
        .await
        .unwrap();
}
