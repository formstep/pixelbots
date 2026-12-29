//! The opening's rendered budget and redaction before journaling card history.
//! All secrets, stores, worktrees and model replies here are synthetic.

use crate::card_work::{export, ready};
use crate::harness::{Daemon, event, post, run_detail};
use forge_core::chat::Visibility;
use forge_core::conversation::Role;
use forge_llm::FakeTurn;
use std::path::Path;

#[tokio::test(flavor = "multi_thread")]
async fn returning_openings_hide_copy_only_secrets_before_the_own_report_cut() {
    for workflow in [false, true] {
        let feature = "input = \"card\"\nworkspace = \"branch\"\n[[step]]\nkey = \"build\"\nkind = \"bot\"\nbot = \"developer\"\ninstruction = \"Build it.\"\n";
        let mut d = Daemon::start_with(
            [FakeTurn::text("First."), FakeTurn::text("Read.")],
            |f| {
                if workflow {
                    crate::workflows::workflow(f, "feature", feature);
                }
            },
        )
        .await;
        let dir = crate::routines::project();
        crate::routines::commit(dir.path(), ".gitignore", ".env\n");
        d.link(dir.path()).await;
        let (client, mut notes) = d.watcher().await;
        let card = export(&client).await;
        ready(&client, &card).await;
        event(&mut notes, "run.completed", "run:1").await;
        if workflow {
            crate::workflows::until(&client, 1, forge_proto::WorkflowStatus::Completed).await;
        }
        let copy = run_detail(&client, 1).await.workspace.expect("card copy");
        drop((client, notes));
        d.stop().await;
        let secret = "DUMMY-COPY-ONLY-LITERAL-CROSSING-THE-CUTOFF";
        let mut report = format!("COPY-REPORT{}{}", "界".repeat(50_000), secret);
        report.push_str(&"界".repeat(99_995 - report.replace(secret, "[redacted]").chars().count()));
        report.push_str(secret);
        report.push_str(" END");
        crate::card_comments::comment(
            &d, "copy-only", "#1", "developer", &report, Visibility::All, false,
        )
        .await;
        forge_testkit::write(Path::new(&copy), ".env", &format!("TOKEN={secret}\n"));
        assert!(!dir.path().join(".env").exists(), "copy-only control");
        d.restart().await;
        let (client, mut notes) = d.watcher().await;
        post(&client, "#1", "@developer continue").await;
        event(&mut notes, "run.completed", "run:2").await;
        let requests = d.fake.requests();
        let opening = requests[1].messages.iter().find(|m| {
            m.role == Role::User && m.content.contains("COPY-REPORT")
        }).expect("retained own report");
        assert!(opening.content.contains("[redacted]"), "workflow={workflow}");
        assert!(!opening.content.contains("DUMMY"), "workflow={workflow}");
        assert!(!opening.content.contains("CROSSING-THE-CUTOFF"));
        assert!(opening.content.contains("Read the rest with"));
        drop((client, notes));
        d.stop().await;
        d.stopped_store().read(|conn| {
            let run = forge_store::runs::by_number(conn, 2)?.expect("returning run");
            let stored = forge_store::run_messages::list(conn, &run.id)?;
            assert!(stored.iter().any(|m| m.content.contains("COPY-REPORT")));
            assert!(stored.iter().all(|m| !m.content.contains("DUMMY")), "no pre-redaction journal");
            Ok(())
        }).await.expect("journal is already redacted");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_starting_message_is_bounded_after_redaction_expands_it() {
    let secret = "dummy123";
    let (d, dir) = Daemon::start_in_app(
        [FakeTurn::text("First."), FakeTurn::text("Read.")], |_| {},
    ).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    forge_testkit::write(dir.path(), ".env", &format!("TOKEN={secret}\n"));
    post(&client, "#1", &format!("@developer {}", secret.repeat(12_000))).await;
    event(&mut notes, "run.completed", "run:2").await;
    let requests = d.fake.requests();
    let text = &requests[1].messages.iter().find(|m| m.content.contains("What was said on the card")).expect("card history").content;
    let history = text.split_once("What was said on the card").expect("history").1;
    assert!(history.chars().count() <= 100_512, "rendered history has {} characters", history.chars().count());
    assert!(history.contains("[redacted]"));
    assert!(!history.contains(secret));
    assert!(history.contains("Read the rest with read_card_comments"));
}
