//! Making a brief, a glossary term or a decision you accepted: only for an
//! approval still waiting, never over a file, and answered when it was
//! written before its answer.

use super::*;
use crate::testing::forged_with_factory;
use forge_core::approval::{Ask, BriefAsk, DecisionAsk, TermAsk, YesNo};
use forge_proto::code;
use forge_store::approvals::NewApproval;
use std::sync::atomic::{AtomicBool, Ordering};

const TEXT: &str = "# Export\n\nA CSV of the board.\n";

/// A brief `export` waiting for an answer.
async fn asked(daemon: &Daemon, host: &FactoryHost) -> i64 {
    let name = Slug::new("export").expect("a slug");
    let ask = Ask::Brief(BriefAsk::new("lead", &name, "a spec", false));
    asked_for(daemon, host, ask).await
}

/// `ask` waiting for an answer.
async fn asked_for(daemon: &Daemon, host: &FactoryHost, ask: Ask) -> i64 {
    host.write(daemon.now_ms(), move |tx| {
        let new = NewApproval {
            ask: &ask,
            run_id: None,
            call_key: None,
            requested_by: "lead",
            channel: None,
        };
        approvals::ask(tx, new).map(|a| a.id)
    })
    .await
    .expect("asked")
}

async fn accept(daemon: &Daemon, host: &FactoryHost, id: i64) -> Result<(), Failure> {
    let name = Slug::new("export").expect("a slug");
    let answering = Answering {
        id,
        resolution: Resolution::yes_no(YesNo::Yes),
    };
    make_brief(
        daemon,
        host,
        &name,
        async { Ok(TEXT.to_string()) },
        answering,
    )
    .await
}

async fn status(host: &FactoryHost, id: i64) -> ApprovalStatus {
    let approval = host.store.read(move |c| approvals::get(c, id)).await;
    approval.expect("read").expect("there").status
}

/// An approval answered already makes nothing, and its text isn't read:
/// the check is made under the lock, before anything else.
#[tokio::test(flavor = "multi_thread")]
async fn a_brief_is_made_only_for_an_approval_still_waiting() {
    let (_home, daemon, host) = forged_with_factory().await;
    let id = asked(&daemon, &host).await;
    answer(&daemon, &host, id, Resolution::yes_no(YesNo::No))
        .await
        .expect("rejected");
    let read = Arc::new(AtomicBool::new(false));
    let reading = Arc::clone(&read);
    let name = Slug::new("export").expect("a slug");
    let answering = Answering {
        id,
        resolution: Resolution::yes_no(YesNo::Yes),
    };
    let text = async move {
        reading.store(true, Ordering::SeqCst);
        Ok(TEXT.to_string())
    };
    let e = make_brief(&daemon, &host, &name, text, answering)
        .await
        .expect_err("answered")
        .into_rpc();
    assert_eq!(e.code, code::CONFLICT);
    assert!(e.message.contains("isn't waiting for an answer"), "{e:?}");
    assert!(!read.load(Ordering::SeqCst), "its text was read");
    assert!(!host.path.join("knowledge").exists());
    assert_eq!(status(&host, id).await, ApprovalStatus::Rejected);
}

/// A glossary term or a decision, as a brief: an approval answered
/// already writes nothing, and what it would write isn't read.
#[tokio::test(flavor = "multi_thread")]
async fn a_term_or_a_decision_is_written_only_for_an_approval_still_waiting() {
    let (_home, daemon, host) = forged_with_factory().await;
    let entry = Entry::new("Order", "What a customer buys.", &[]).expect("an entry");
    let name = Slug::new("store-events").expect("a slug");
    let asks = [
        Ask::Term(TermAsk::new("domain-expert", &entry, "said", false)),
        Ask::Decision(DecisionAsk::new("domain-expert", &name, "decided", false)),
    ];
    for ask in asks {
        let term = matches!(ask, Ask::Term(_));
        let id = asked_for(&daemon, &host, ask).await;
        answer(&daemon, &host, id, Resolution::yes_no(YesNo::No))
            .await
            .expect("rejected");
        let read = Arc::new(AtomicBool::new(false));
        let reading = Arc::clone(&read);
        let answering = Answering {
            id,
            resolution: Resolution::yes_no(YesNo::Yes),
        };
        let made = if term {
            let entry = entry.clone();
            let entry = async move {
                reading.store(true, Ordering::SeqCst);
                Ok(entry)
            };
            write_term(&daemon, &host, entry, answering).await
        } else {
            let text = async move {
                reading.store(true, Ordering::SeqCst);
                Ok(TEXT.to_string())
            };
            make_decision(&daemon, &host, &name, text, answering).await
        };
        let e = made.expect_err("answered").into_rpc();
        assert_eq!(e.code, code::CONFLICT, "{term}");
        assert!(e.message.contains("isn't waiting for an answer"), "{e:?}");
        assert!(
            !read.load(Ordering::SeqCst),
            "{term}: what it would write was read"
        );
        assert!(!host.path.join("knowledge").exists(), "{term}");
        assert_eq!(status(&host, id).await, ApprovalStatus::Rejected);
    }
}

/// A plain file with the brief's text is the brief, written before forged
/// stopped or its answer failed: accepting answers it. Another text, or a
/// link to the same text, is refused and stays as it is; a copy a crash
/// left beside it is no matter.
#[tokio::test(flavor = "multi_thread")]
async fn a_brief_written_before_its_answer_is_answered_now() {
    let (_home, daemon, host) = forged_with_factory().await;
    let briefs = host.path.join("knowledge/briefs");
    std::fs::create_dir_all(&briefs).unwrap();
    let file = briefs.join("export.md");

    let id = asked(&daemon, &host).await;
    std::fs::write(&file, "# Export\n\nSomething else.\n").unwrap();
    let e = accept(&daemon, &host, id)
        .await
        .expect_err("another text")
        .into_rpc();
    assert_eq!(e.code, code::CONFLICT);
    assert!(e.message.contains("won't write over it"), "{e:?}");
    assert_eq!(status(&host, id).await, ApprovalStatus::Pending);

    std::fs::remove_file(&file).unwrap();
    let elsewhere = host.path.join("same.md");
    std::fs::write(&elsewhere, TEXT).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
    let e = accept(&daemon, &host, id)
        .await
        .expect_err("a link")
        .into_rpc();
    assert_eq!(e.code, code::CONFLICT);
    assert!(
        file.symlink_metadata().unwrap().is_symlink(),
        "left as it is"
    );
    assert_eq!(status(&host, id).await, ApprovalStatus::Pending);

    std::fs::remove_file(&file).unwrap();
    std::fs::write(&file, TEXT).unwrap();
    std::fs::write(briefs.join(".export.md.forge-new"), "half").unwrap();
    accept(&daemon, &host, id).await.expect("answered");
    assert_eq!(status(&host, id).await, ApprovalStatus::Approved);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), TEXT);
}

/// A copy a crash left beside the brief is written over, never followed.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_a_crash_left_is_replaced() {
    let (_home, daemon, host) = forged_with_factory().await;
    let briefs = host.path.join("knowledge/briefs");
    std::fs::create_dir_all(&briefs).unwrap();
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("target");
    std::fs::write(&target, "kept").unwrap();
    std::os::unix::fs::symlink(&target, briefs.join(".export.md.forge-new")).unwrap();
    let id = asked(&daemon, &host).await;
    accept(&daemon, &host, id).await.expect("made");
    assert_eq!(
        std::fs::read_to_string(briefs.join("export.md")).unwrap(),
        TEXT
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "kept");
    assert!(!briefs.join(".export.md.forge-new").exists());
    assert_eq!(status(&host, id).await, ApprovalStatus::Approved);
}

/// What you save in the file while Forge changes it, after Forge read it,
/// isn't lost: the change is refused and asks you to try again.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_saved_while_forge_changes_it_isnt_written_over() {
    let (_home, daemon, host) = forged_with_factory().await;
    let file = host.path.join("channels.toml");
    let yours = "[[channel]]\nname = \"all\"\n\n[[channel]]\nname = \"mine\"\n";
    let refused = change(&daemon, &host, "channels.toml", None, |was, _factory| {
        std::fs::write(&file, yours).expect("saved");
        Ok((format!("{was}# Forge's\n"), ()))
    })
    .await
    .expect_err("saved meanwhile")
    .into_rpc();
    assert_eq!(refused.code, code::CONFLICT);
    assert!(refused.message.contains("just now"), "{refused:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), yours);

    // As it was, it's changed.
    std::fs::write(&file, forge_testkit::CHANNELS_TOML).unwrap();
    change(&daemon, &host, "channels.toml", None, |was, _factory| {
        Ok((format!("{was}# Forge's\n"), ()))
    })
    .await
    .expect("changed");
    let now = std::fs::read_to_string(&file).unwrap();
    assert!(now.ends_with("# Forge's\n"), "{now}");
}
