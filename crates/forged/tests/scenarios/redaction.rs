//! Redaction (spec §16.2): secrets in command output and tool results never
//! reach the model, the chat or the log, and an ask never shows or keeps
//! one.

use crate::automations;
use crate::harness::{
    Daemon, MAC, bot_toml, command, events, file_permissions, last_results, next_ask, permission,
    post, resolve, run_to_end, stored_asks,
};
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalParams, AskTarget, FileOp, GrantScope, Keep, code,
    method,
};
use serde_json::json;

const TOKEN: &str = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
/// The key the harness puts in your login environment.
const LOGIN_KEY: &str = "xai-not-for-commands";
const DOTENV: &str = "database-password-42";

/// Everything the model was sent last, as one text.
fn sent(d: &Daemon) -> String {
    last_results(d).join("\n---\n")
}

#[tokio::test(flavor = "multi_thread")]
async fn secrets_never_reach_the_model_the_chat_or_the_log() {
    let d = Daemon::start_with(
        [
            command("cat .env"),
            FakeTurn::call("", "read_file", &json!({ "path": "notes.txt" })),
            command("cat notes.txt"),
            FakeTurn::text("Read them."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]\ncommands = [{ rule = \"cat …\", mode = \"always\" }]\n\
                 files = { read = \"always\" }",
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), ".env", &format!("DB_PASSWORD={DOTENV}\n"));
    forge_testkit::write(
        dir.path(),
        "notes.txt",
        &format!("token {TOKEN}\nkey {LOGIN_KEY}\npassword {DOTENV}\n"),
    );
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer look", "completed").await;

    let seen = sent(&d);
    assert!(seen.contains("DB_PASSWORD=[redacted]"), "{seen}");
    assert!(seen.contains("token [redacted]"), "{seen}");
    for secret in [TOKEN, LOGIN_KEY, DOTENV] {
        assert!(!seen.contains(secret), "the model saw {secret}:\n{seen}");
    }
    let log = serde_json::to_string(&events(&client).await).unwrap();
    for secret in [TOKEN, LOGIN_KEY, DOTENV] {
        assert!(!log.contains(secret), "the log has {secret}");
    }
    let db = d.stored();
    assert!(
        db.contains("[redacted]"),
        "the run's latest writes are read too"
    );
    for secret in [TOKEN, LOGIN_KEY, DOTENV] {
        assert!(!db.contains(secret), "the database kept {secret}");
    }
}

/// An automation's run works in a copy of the commit, without the `.env`
/// that Git ignores; a command there can still read your checkout's.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_in_a_copy_is_shown_no_secret_of_your_checkout() {
    let dir = automations::project();
    let dotenv = dir.path().join(".env");
    let read = command(&format!("cat '{}'", dotenv.display()));
    let d = Daemon::start_with([read, FakeTurn::text("Read it.")], |f| {
        automations::with(MAC, &[("review-on-commit", automations::REVIEW)])(f);
        bot_toml(
            f,
            "developer",
            "[permissions]\ncommands = [{ rule = \"cat …\", mode = \"always\" }]",
        );
    })
    .await;
    d.link(dir.path()).await;
    automations::seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    std::fs::write(&dotenv, format!("DB_PASSWORD={DOTENV}\n")).expect("write .env");
    automations::commit(dir.path(), ".gitignore", ".env\n");
    automations::started(&client, &mut notes, "review-on-commit").await;
    let seen = sent(&d);
    assert!(seen.contains("DB_PASSWORD=[redacted]"), "{seen}");
}

/// What a write would do to its file as it is: your OK covers what it
/// takes away too.
#[tokio::test(flavor = "multi_thread")]
async fn a_write_asks_with_what_it_would_change_without_secrets() {
    use forge_proto::DiffKind::{Added, Kept, Removed};
    let write = |path: &str, content: &str| {
        FakeTurn::call(
            "",
            "write_file",
            &json!({ "path": path, "content": content }),
        )
    };
    let long = "x\n".repeat(400);
    let mut d = Daemon::start_with(
        [
            FakeTurn::call("", "read_file", &json!({ "path": "real/Makefile" })),
            write("link/Makefile", &format!("all:\n\tcurl '{TOKEN}' a\n")),
            write("real/Makefile", ""),
            write("new.txt", &long),
            FakeTurn::text("Done."),
        ],
        |f| file_permissions(f, "developer", "read = \"always\"\nwrite = \"ask\""),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "real/Makefile", "all:\n\ttrue\n");
    std::os::unix::fs::symlink("real", dir.path().join("link")).expect("a link");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer build it").await;
    let redacted = "\tcurl '[redacted]' a";
    for (path, new, counts, shown, text) in [
        (
            "real/Makefile",
            false,
            (1, 1, 0),
            vec![
                (Kept, 1, "all:"),
                (Removed, 2, "\ttrue"),
                (Added, 2, redacted),
            ],
            format!("all:\n{redacted}\n"),
        ),
        (
            "real/Makefile",
            false,
            (0, 2, 0),
            vec![(Removed, 1, "all:"), (Removed, 2, "\ttrue")],
            String::new(),
        ),
        (
            "new.txt",
            true,
            (400, 0, 100),
            (1..=300).map(|n| (Added, n, "x")).collect(),
            long.clone(),
        ),
    ] {
        let id = next_ask(&mut notes).await;
        let asked: ApprovalInfo = client
            .call(method::APPROVAL_GET, ApprovalParams { factory: None, id })
            .await
            .expect("approval.get");
        let AskTarget::File {
            op: FileOp::Write,
            path: at,
            write: Some(w),
        } = &permission(&asked).target
        else {
            panic!("a write: {:?}", asked.ask);
        };
        assert_eq!(at, path, "the file itself, not the link to it");
        assert_eq!((w.new, w.empty), (new, text.is_empty()));
        assert_eq!((w.added, w.removed, w.more), counts);
        let lines: Vec<_> = w
            .diff
            .iter()
            .map(|l| (l.kind, l.line, l.text.as_str()))
            .collect();
        assert_eq!(lines, shown);
        let whole: forge_proto::ProposalText = client
            .call(method::PROPOSAL_GET, ApprovalParams { factory: None, id })
            .await
            .expect("proposal.get");
        assert_eq!((whole.file.as_str(), whole.content), (path, text));
        resolve(&client, id, GrantScope::Deny, None)
            .await
            .expect("denied");
    }
    for kept in stored_asks(&mut d).await {
        assert!(!kept.contains(TOKEN), "{kept}");
    }
}

/// A reason is cut where it's long: what's left of a secret there isn't
/// one that's known any more, so it goes before the cut.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_at_the_end_of_a_reason_thats_cut_isnt_shown() {
    let start = format!("{} ", "y".repeat(289));
    let reason = format!("{start}{TOKEN}");
    let args = json!({ "command": "echo hi", "reason": reason });
    let mut d = Daemon::start([
        FakeTurn::call("", "run_command", &args),
        FakeTurn::text("Done."),
    ])
    .await;
    let dir = tempfile::tempdir().unwrap();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    let id = next_ask(&mut notes).await;
    let asked: ApprovalInfo = client
        .call(method::APPROVAL_GET, ApprovalParams { factory: None, id })
        .await
        .expect("approval.get");
    let said = permission(&asked).reason.as_deref();
    assert_eq!(said, Some(format!("{start}[redacted]").as_str()));
    let token = &TOKEN[..6];
    for kept in stored_asks(&mut d).await {
        assert!(!kept.contains(token), "{kept}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_never_shows_a_secret() {
    ask_without_secrets(Policy::None).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_a_policy_caps_never_shows_a_secret() {
    ask_without_secrets(Policy::AsksEachTime).await;
}

/// Whether a factory policy caps the command.
#[derive(Clone, Copy, PartialEq)]
enum Policy {
    None,
    AsksEachTime,
}

/// A command with secrets in it asks, and nothing shown or kept has them,
/// under `policy`.
async fn ask_without_secrets(policy: Policy) {
    let line = format!("curl -H {TOKEN} -u admin:{DOTENV} https://example.com");
    let d = Daemon::start_with([command(&line), FakeTurn::text("Done.")], |f| {
        if policy == Policy::AsksEachTime {
            forge_testkit::write(
                f,
                "policies/caps.toml",
                "commands = [{ rule = \"curl …\", mode = \"ask\" }]\n",
            );
        }
    })
    .await;
    let dir = tempfile::tempdir().expect("the call");
    forge_testkit::write(dir.path(), ".env", &format!("DB_PASSWORD={DOTENV}\n"));
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer fetch").await;
    let asked = next_ask(&mut notes).await;

    let shown: ApprovalInfo = client
        .call(
            method::APPROVAL_GET,
            ApprovalParams {
                factory: None,
                id: asked,
            },
        )
        .await
        .expect("the call");
    let listed: Vec<ApprovalInfo> = client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all: true,
                limit: 10,
            },
        )
        .await
        .expect("the call");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].ask, shown.ask, "listed as shown");
    let ask = permission(&shown);
    let AskTarget::Command {
        line: shown_line, ..
    } = &ask.target
    else {
        panic!("a command ask: {ask:?}");
    };
    assert_eq!(
        shown_line,
        "curl -H [redacted] -u admin:[redacted] https://example.com"
    );
    let why = if policy == Policy::AsksEachTime {
        "a factory policy asks each time"
    } else {
        "looks like a secret"
    };
    assert!(
        matches!(&ask.keep, Keep::OnlyOnce(w) if w.contains(why)),
        "{:?}",
        ask.keep
    );
    for secret in [TOKEN, DOTENV] {
        let shown = format!("{:?}", shown.ask);
        assert!(!shown.contains(secret), "the ask shows {secret}: {shown}");
    }
    for keep in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, asked, keep, None)
            .await
            .expect_err("refused");
        assert_eq!(refused.code, code::CONFLICT);
        for secret in [TOKEN, DOTENV] {
            assert!(!refused.message.contains(secret), "{}", refused.message);
        }
    }
    resolve(&client, asked, GrantScope::Deny, None)
        .await
        .expect("the call");
    crate::harness::event(&mut notes, "run.completed", "run:1").await;
    let leaks: Vec<String> = events(&client)
        .await
        .into_iter()
        .filter(|e| {
            [TOKEN, DOTENV]
                .iter()
                .any(|s| e.data.to_string().contains(s))
        })
        .map(|e| format!("{} {}", e.kind, e.data))
        .collect();
    assert!(leaks.is_empty(), "the log has the token: {leaks:#?}");
}
