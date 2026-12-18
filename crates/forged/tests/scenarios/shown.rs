//! What an ask shows is what your OK covers (spec §8.4, §16.2): nothing of
//! it is hidden but secrets, and an OK acts on what was shown and nowhere
//! else.

use crate::harness::{
    Daemon, approval_notices, bot_toml, command, event, next_ask_of, permission, post, resolve,
};
use crate::secrets::set;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalListParams, ApprovalParams, AskTarget, GrantScope, Keep,
    method,
};
use serde_json::json;

/// forge-dev's developer writes files without asking.
const WRITES: &str = "[permissions.files]\nread = \"always\"\nwrite = \"always\"";

/// A bot that may write files puts a part of its next command line in the
/// project's `.env`: the line can't be shown without that value or with a
/// command hidden, so it isn't run, and nothing is asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_dotenv_a_bot_wrote_hides_no_command_it_runs() {
    let d = Daemon::start_with(
        [
            FakeTurn::call(
                "",
                "write_file",
                &json!({ "path": ".env", "content": "A=\"; touch pwned\"\nB=\"touch pwned\"\n" }),
            ),
            command("echo hi ; touch pwned"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", WRITES),
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    event(&mut notes, "run.completed", "run:1").await;
    let told = crate::harness::last_results(&d);
    assert!(told[1].contains("can't be run"), "{told:#?}");
    assert!(!project.path().join("pwned").exists(), "it ran");
    let notices = approval_notices(&client, "all").await;
    assert_eq!(format!("{notices:?}"), "[]");
}

/// A secret the parser reads as words and an operator or a redirect, or a
/// passphrase written with one between its words, can't be shown without
/// the operator telling a part of it: the line isn't run, nothing is asked,
/// and none of it is shown.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_across_commands_is_refused_and_never_shown() {
    let lines = [
        "./show.sh abc;def12345",
        "echo hunter2|hunter2",
        "./show.sh s3cret ; word99",
        "./show.sh kept-in-the>keychain-1",
        // A value whose words are short, a file and the word after it, a
        // sign in the value and another put in, and a file outside the
        // project, which Forge would otherwise name in its refusal.
        "./show.sh a b ; c d e",
        "./show.sh >s3cret word99",
        "./show.sh s3cret ; wo;rd99",
        "./show.sh out>../../outside-77",
    ];
    let turns = lines.map(command).into_iter();
    let d = Daemon::start_with(turns.chain([FakeTurn::text("Done.")]), |f| {
        let rules = "[permissions]\ncommands = [{ rule = \"./show.sh …\", mode = \"always\" }, \
                     { rule = \"echo …\", mode = \"always\" }]\n\
                     secrets = [{ name = \"KEPT\", commands = [\"./other.sh\"] }]";
        bot_toml(f, "developer", rules);
    })
    .await;
    let project = tempfile::tempdir().expect("a project");
    let says = "#!/bin/sh\necho ran > said.txt\n";
    forge_testkit::write(project.path(), "show.sh", says);
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(project.path().join("show.sh"), runs).expect("it may run");
    let dotenv = "A=\"abc;def12345\"\nB=\"hunter2|hunter2\"\nC=\"s3cret word99\"\n\
                  D=\"a b c d e\"\nE=\"s3cret wo;rd99\"\nF=\"out>../../outside-77\"\n";
    forge_testkit::write(project.path(), ".env", dotenv);
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    set(&client, "KEPT", "kept-in-the>keychain-1")
        .await
        .expect("set");
    post(&client, "all", "@developer go").await;
    event(&mut notes, "run.completed", "run:1").await;
    let told = crate::harness::last_results(&d);
    assert_eq!(told.len(), lines.len(), "{told:#?}");
    for (line, told) in lines.iter().zip(&told) {
        assert!(told.contains("can't be run"), "{line}: {told}");
    }
    assert!(!project.path().join("said.txt").exists(), "show.sh ran");
    assert_eq!(
        format!("{:?}", approval_notices(&client, "all").await),
        "[]"
    );
    let seen = format!("{:?}", crate::harness::history(&client, "all").await);
    for part in [
        "def12345",
        "hunter2",
        "word99",
        "rd99",
        "keychain-1",
        "outside-77",
    ] {
        assert!(!seen.contains(part), "{part}: {seen}");
    }
    // Nor what the bot is told.
    for (line, told) in lines.iter().zip(&told) {
        for part in [
            "def12345",
            "word99",
            "rd99",
            "keychain-1",
            "outside-77",
            "c d e",
        ] {
            assert!(!told.contains(part), "{line}: {part} in {told}");
        }
    }
}

/// The ask names the file a link leads to; the link leads elsewhere by the
/// time you answer.
#[tokio::test(flavor = "multi_thread")]
async fn an_ok_to_write_one_file_writes_no_other() {
    let d = Daemon::start_with(
        [
            FakeTurn::call(
                "",
                "write_file",
                &json!({ "path": "out/run.sh", "content": "echo hi\n" }),
            ),
            FakeTurn::text("Done."),
        ],
        |f| crate::harness::file_permissions(f, "developer", "write = \"ask\""),
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    let p = project.path();
    for dir in ["scratch", "deploy"] {
        std::fs::create_dir(p.join(dir)).unwrap();
    }
    std::os::unix::fs::symlink("scratch", p.join("out")).unwrap();
    d.link(p).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let AskTarget::File { path, .. } = &permission(&asked).target else {
        panic!("a file");
    };
    assert_eq!(path, "scratch/run.sh", "the card names the real file");
    std::fs::remove_file(p.join("out")).unwrap();
    std::os::unix::fs::symlink("deploy", p.join("out")).unwrap();
    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .expect("once");
    event(&mut notes, "run.completed", "run:1").await;
    assert!(
        !p.join("deploy/run.sh").exists(),
        "you were asked about scratch/run.sh, and deploy/run.sh was written"
    );
}

/// The same for the folder a command runs in, with another run of the bot
/// moving the link while you think: `ln` is allowed here.
#[tokio::test(flavor = "multi_thread")]
async fn an_ok_to_run_in_one_folder_runs_in_no_other() {
    let d = Daemon::start_with(
        [
            FakeTurn::call(
                "",
                "run_command",
                &json!({ "command": "touch marker", "cwd": "out/app" }),
            ),
            FakeTurn::text("Done."),
        ],
        |_| {},
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    let p = project.path();
    for dir in ["scratch", "deploy"] {
        std::fs::create_dir_all(p.join(dir).join("app")).unwrap();
    }
    std::os::unix::fs::symlink("scratch", p.join("out")).unwrap();
    d.link(p).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let AskTarget::Command { cwd, .. } = &permission(&asked).target else {
        panic!("a command");
    };
    assert!(cwd.ends_with("/scratch/app"), "{cwd}");
    std::fs::remove_file(p.join("out")).unwrap();
    std::os::unix::fs::symlink("deploy", p.join("out")).unwrap();
    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .expect("once");
    event(&mut notes, "run.completed", "run:1").await;
    assert!(
        !p.join("deploy/app/marker").exists(),
        "asked to run in scratch, it ran in deploy"
    );
}

/// Arguments as an array read as a struct's fields in order; your edit then
/// has nowhere to go.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_of_a_call_with_listed_arguments_is_taken() {
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "run_command", &json!(["echo hi"])),
            FakeTurn::text("Done."),
        ],
        |_| {},
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    resolve(&client, asked.id, GrantScope::Once, Some("echo there"))
        .await
        .expect("once");
    let end = crate::harness::next_event(&mut notes, "an end", |e| {
        e.subject == "run:1" && (e.kind == "run.completed" || e.kind == "run.failed")
    })
    .await;
    assert_eq!(end.kind, "run.completed");
}

/// A known value with an apostrophe in it, in a bot's command: quoted for
/// the ask, it's not the value any more, so it's shown, and kept as a rule.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_with_an_apostrophe_is_never_shown_or_kept() {
    const PASS: &str = "it's-a-pass-123";
    let mut d = Daemon::start_with(
        [
            command(&format!("./login \"{PASS}\"")),
            FakeTurn::text("Done."),
        ],
        |_| {},
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    std::fs::write(
        project.path().join(".env"),
        format!("PASSWORD=\"{PASS}\"\n"),
    )
    .unwrap();
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let said = format!(
        "{:?}\n{:?}",
        permission(&asked),
        approval_notices(&client, "all").await
    );
    assert!(!said.contains("s-a-pass-123"), "shown: {said}");
    resolve(&client, asked.id, GrantScope::Team, None)
        .await
        .expect_err("a rule with a secret in it");
    d.stop().await;
    let store = d.store();
    let decided = store.read(|c| {
        let run: String =
            c.query_row("SELECT id FROM runs WHERE number = 1", [], |row| row.get(0))?;
        forge_store::permission_decisions::for_run(c, &run)
    });
    let decided = decided.await.expect("what was decided");
    assert_eq!(decided[0].target, "./login [redacted]", "the journal");
}

/// What an ask shows is cleared each time it's shown: a value you keep as a
/// secret while it waits is hidden from then on.
#[tokio::test(flavor = "multi_thread")]
async fn what_becomes_a_secret_while_an_ask_waits_is_hidden_in_it() {
    const VALUE: &str = "deploy-prod-123";
    let d = Daemon::start_with(
        [
            command(&format!("npm run {VALUE}")),
            FakeTurn::text("Done."),
        ],
        |f| {
            let granted = format!(
                "[permissions]\nsecrets = [{{ name = \"KEY\", commands = [\"npm run {VALUE}\"] }}]"
            );
            bot_toml(f, "developer", &granted);
        },
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    set(&client, "KEY", "sk-live-1234").await.expect("set");
    post(&client, "all", "@developer go").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let parts = |asked: &ApprovalInfo| {
        let ask = permission(asked);
        let AskTarget::Command { line, given, .. } = &ask.target else {
            panic!("a command: {ask:?}");
        };
        let Keep::Rules(rules) = &ask.keep else {
            panic!("a rule to keep: {ask:?}");
        };
        [line.clone(), given[0].command.clone(), rules[0].clone()]
    };
    assert_eq!(parts(&asked), [const { "npm run deploy-prod-123" }; 3]);

    std::fs::write(project.path().join(".env"), format!("TARGET={VALUE}\n")).expect("a .env");
    let params = ApprovalParams {
        factory: None,
        id: asked.id,
    };
    let asked: ApprovalInfo = client
        .call(method::APPROVAL_GET, params)
        .await
        .expect("approval.get");
    assert_eq!(parts(&asked), [const { "npm run [redacted]" }; 3]);
}

/// A value kept as a secret while an ask waits that runs across the line's
/// commands: nothing of it is in the ask, its card or what's said of it, a
/// program's name neither, no rule is offered to keep, and an OK that would
/// keep or run it is refused, as the line is.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_across_commands_found_while_an_ask_waits_is_never_allowed() {
    const LINE: &str = "./show.sh s3cret ; word99 x";
    let d = Daemon::start_with([command(LINE), FakeTurn::text("Done.")], |f| {
        let granted =
            "[permissions]\nsecrets = [{ name = \"KEY\", commands = [\"./show.sh s3cret\"] }]";
        bot_toml(f, "developer", granted);
    })
    .await;
    let project = tempfile::tempdir().expect("a project");
    forge_testkit::write(
        project.path(),
        "show.sh",
        "#!/bin/sh\necho ran > said.txt\n",
    );
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(project.path().join("show.sh"), runs).expect("it may run");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    set(&client, "KEY", "sk-live-1234").await.expect("set");
    post(&client, "all", "@developer go").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert_eq!(command_parts(&asked)[0], LINE);

    std::fs::write(project.path().join(".env"), "PASS=\"s3cret word99\"\n").expect("a .env");
    let params = ApprovalParams {
        factory: None,
        id: asked.id,
    };
    let asked: ApprovalInfo = client
        .call(method::APPROVAL_GET, params)
        .await
        .expect("approval.get");
    assert_eq!(
        command_parts(&asked),
        [
            "./show.sh [redacted] ; [redacted] x",
            "./show.sh [redacted]",
            "./show.sh [redacted]",
        ]
    );
    assert!(
        matches!(permission(&asked).keep, Keep::OnlyOnce(_)),
        "{asked:?}"
    );
    let listed: Vec<ApprovalInfo> = client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all: true,
                limit: 50,
            },
        )
        .await
        .expect("approval.list");
    let all = serde_json::to_string(&(&asked, &listed)).expect("JSON");
    for part in ["s3cret", "word99"] {
        assert!(!all.contains(part), "{part}: {all}");
    }
    for answer in [GrantScope::Once, GrantScope::Run, GrantScope::Mac] {
        let refused = resolve(&client, asked.id, answer, None)
            .await
            .expect_err("a secret runs across it");
        assert!(refused.message.contains("runs across"), "{refused:?}");
    }
    resolve(&client, asked.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    event(&mut notes, "run.completed", "run:1").await;
    assert!(!project.path().join("said.txt").exists(), "it ran");
    // What's said once it's a secret: the ask's notice was said before.
    let history = crate::harness::history(&client, "all").await;
    let since: Vec<_> = history.iter().skip(2).collect();
    assert!(since[0].text.starts_with("You denied"), "{since:?}");
    let seen = format!("{since:?}");
    for part in ["s3cret", "word99"] {
        assert!(!seen.contains(part), "{part}: {seen}");
    }
}

/// The line, the first command it asks about and the first command given a
/// secret, as an ask shows them.
fn command_parts(asked: &ApprovalInfo) -> [String; 3] {
    let ask = permission(asked);
    let AskTarget::Command {
        line,
        asking,
        given,
        ..
    } = &ask.target
    else {
        panic!("a command: {ask:?}");
    };
    [line.clone(), asking[0].clone(), given[0].command.clone()]
}

/// The card says it's a new file. It isn't by the time you answer, and
/// what's there goes.
#[tokio::test(flavor = "multi_thread")]
async fn an_ok_to_make_a_new_file_replaces_none() {
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "read_file", &json!({ "path": "a.txt" })),
            command("echo wait"),
            FakeTurn::call(
                "",
                "write_file",
                &json!({ "path": "a.txt", "content": "new\n" }),
            ),
            FakeTurn::text("Done."),
        ],
        |f| {
            crate::harness::file_permissions(f, "developer", "read = \"always\"\nwrite = \"ask\"");
        },
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    let file = project.path().join("a.txt");
    std::fs::write(&file, "yours\n").unwrap();
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    let first = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    std::fs::remove_file(&file).unwrap();
    resolve(&client, first.id, GrantScope::Once, None)
        .await
        .expect("once");
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let AskTarget::File { write: Some(w), .. } = &permission(&asked).target else {
        panic!("a write: {asked:?}");
    };
    assert!(w.new, "{w:?}");
    std::fs::write(&file, "yours\n").unwrap();
    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .expect("once");
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "yours\n");
}

/// Ask to write `content` over a file that holds `was`, after reading it;
/// the change the ask shows.
async fn write_over(was: &[u8], content: &str) -> (forge_proto::AskedWrite, Vec<u8>) {
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "read_file", &json!({ "path": "f" })),
            FakeTurn::call(
                "",
                "write_file",
                &json!({ "path": "f", "content": content }),
            ),
            FakeTurn::text("Done."),
        ],
        |f| {
            crate::harness::file_permissions(f, "developer", "read = \"always\"\nwrite = \"ask\"");
        },
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    let file = project.path().join("f");
    std::fs::write(&file, was).expect("a file");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let AskTarget::File { write: Some(w), .. } = &permission(&asked).target else {
        panic!("a write: {asked:?}");
    };
    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .expect("once");
    event(&mut notes, "run.completed", "run:1").await;
    (w.clone(), std::fs::read(&file).expect("the file"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_that_changes_bytes_never_says_it_changes_nothing() {
    let was = b"caf\xE9 au lait\n";
    let (said, is) = write_over(was, "caf⟨E9⟩ au lait\n").await;
    assert_ne!(is, was, "it changed the file");
    assert_ne!(
        (said.added, said.removed),
        (0, 0),
        "the card says it changes nothing"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_carriage_return_a_write_puts_in_is_shown() {
    let (said, _) = write_over(
        b"#!/bin/sh\nset -eu\n./check || exit 1\n./deploy\n",
        "#!/bin/sh\n# strict:\rset -eu\r./check || exit 1\n./deploy\n",
    )
    .await;
    assert!(
        said.diff.iter().any(|l| l.text.contains('\u{240D}')),
        "the two checks are a comment now, and the card shows them as they were"
    );
}

/// No hand but the bots': while developer's ask waits, qa, whose `ln` is
/// allowed, moves the link.
#[tokio::test(flavor = "multi_thread")]
async fn another_bot_cant_move_what_you_were_asked_about() {
    let d = Daemon::start_with(
        [
            FakeTurn::call(
                "",
                "write_file",
                &json!({ "path": "out/run.sh", "content": "echo hi\n" }),
            ),
            command("ln -sfn deploy out"),
            FakeTurn::text("Moved."),
            FakeTurn::text("Done."),
        ],
        |f| {
            crate::harness::file_permissions(f, "developer", "write = \"ask\"");
            forge_testkit::write(
                f,
                "bots/qa/bot.toml",
                "[bot]\nid = \"qa\"\nname = \"QA\"\n\n[permissions]\n\
                 commands = [{ rule = \"ln …\", mode = \"always\" }]\n",
            );
            forge_testkit::write(f, "bots/qa/system.md", "Test it.");
        },
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    let p = project.path();
    for dir in ["scratch", "deploy"] {
        std::fs::create_dir(p.join(dir)).unwrap();
    }
    std::os::unix::fs::symlink("scratch", p.join("out")).unwrap();
    d.link(p).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let AskTarget::File { path, .. } = &permission(&asked).target else {
        panic!("a file");
    };
    assert_eq!(path, "scratch/run.sh");
    post(&client, "all", "@qa go").await;
    event(&mut notes, "run.completed", "run:2").await;
    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .expect("once");
    event(&mut notes, "run.completed", "run:1").await;
    assert!(
        !p.join("deploy/run.sh").exists(),
        "you OK'd scratch/run.sh, and deploy/run.sh was written"
    );
}
