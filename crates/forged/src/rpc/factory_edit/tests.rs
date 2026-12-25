//! Making a brief, a glossary term or a decision you accepted: only for an
//! approval still waiting, never over a file, and answered when it was
//! written before its answer. And changing a file that's there: over
//! nothing you haven't seen, through no link, one change at a time.

use super::*;
use crate::testing::forged_with_factory;
use forge_core::approval::{Ask, BriefAsk, DecisionAsk, TermAsk, YesNo};
use forge_proto::{RpcError, code};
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
    let file = host.path.join(BOT);
    let was = std::fs::read_to_string(&file).unwrap();
    let yours = format!("{was}description = \"Mine.\"\n");
    let refused = change(&daemon, &host, BOT, None, |was, _factory| {
        std::fs::write(&file, &yours).expect("saved");
        Ok((format!("{was}# Forge's\n"), ()))
    })
    .await
    .expect_err("saved meanwhile")
    .into_rpc();
    assert_eq!(refused.code, code::CONFLICT);
    assert!(refused.message.contains("just now"), "{refused:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), yours);

    // As it was, it's changed.
    std::fs::write(&file, was).unwrap();
    add(&daemon, &host, "# Forge's\n").await.expect("changed");
    let now = std::fs::read_to_string(&file).unwrap();
    assert!(now.ends_with("# Forge's\n"), "{now}");
}

/// A file that decides what a bot may do.
const BOT: &str = "bots/developer/bot.toml";

/// Add `line` to [`BOT`], as Forge changes a factory file.
async fn add(daemon: &Daemon, host: &FactoryHost, line: &str) -> Result<(), RpcError> {
    let edit = |was: &str, _: &Factory| Ok((format!("{was}{line}"), ()));
    let changed = change(daemon, host, BOT, None, edit).await;
    changed.map_err(Failure::into_rpc)
}

/// The trust asks waiting for you, each with the file it's about.
async fn trust_asks(host: &FactoryHost) -> Vec<(i64, String)> {
    let pending = |c: &_| approvals::with_status(c, ApprovalStatus::Pending, 100);
    let asks = host.store.read(pending).await.expect("read").into_iter();
    asks.filter_map(|a| match a.ask {
        Ask::Trust(ask) => Some((a.id, ask.path)),
        _ => None,
    })
    .collect()
}

/// An edit made outside Forge waits for you (spec §8.6), and Forge writes
/// nothing over it meanwhile: that would trust it unseen.
#[tokio::test(flavor = "multi_thread")]
async fn forge_writes_over_no_change_that_waits_for_you() {
    let (_home, daemon, host) = forged_with_factory().await;
    let file = host.path.join(BOT);
    let in_force = std::fs::read_to_string(&file).unwrap();
    let edited = format!("{in_force}description = \"untrusted\"\n");
    std::fs::write(&file, &edited).unwrap();
    let refused = add(&daemon, &host, "# Forge's\n").await.expect_err("held");
    assert_eq!(refused.code, code::CONFLICT);
    assert!(
        refused.message.contains("waits for your answer"),
        "{refused:?}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), edited);
    let asks = trust_asks(&host).await;
    assert_eq!(asks.len(), 1, "{asks:?}");
    assert_eq!(asks[0].1, BOT);

    // Deleted outside Forge, it waits too, and isn't written again.
    std::fs::remove_file(&file).unwrap();
    let refused = add(&daemon, &host, "# Forge's\n").await.expect_err("held");
    assert!(
        refused.message.contains("waits for your answer"),
        "{refused:?}"
    );
    assert!(!file.exists());

    // Put back as it was, nothing waits, and what Forge writes asks nothing.
    std::fs::write(&file, &in_force).unwrap();
    add(&daemon, &host, "# Forge's\n").await.expect("changed");
    assert_eq!(trust_asks(&host).await, []);
}

/// A change you refused stays on disk, refused: Forge says to put the
/// version in force back rather than write over it.
#[tokio::test(flavor = "multi_thread")]
async fn forge_writes_over_no_change_you_refused() {
    let (_home, daemon, host) = forged_with_factory().await;
    let file = host.path.join(BOT);
    let in_force = std::fs::read_to_string(&file).unwrap();
    let edited = format!("{in_force}description = \"untrusted\"\n");
    std::fs::write(&file, &edited).unwrap();
    let state = DiskState::of(Some(&Found::Bytes(edited.clone().into_bytes())));
    let refuse = host.write(daemon.now_ms(), move |tx| {
        factory_files::refuse(tx, BOT, &state)
    });
    refuse.await.expect("you refuse it");

    let refused = add(&daemon, &host, "# Forge's\n").await.expect_err("held");
    assert_eq!(refused.code, code::CONFLICT);
    let why = "you refused that change";
    assert!(refused.message.contains(why), "{refused:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), edited);

    std::fs::write(&file, &in_force).unwrap();
    add(&daemon, &host, "# Forge's\n").await.expect("put back");
}

/// A file made outside Forge where nobody trusted one is no version to
/// write on.
#[tokio::test(flavor = "multi_thread")]
async fn forge_writes_over_no_file_nobody_trusted() {
    let (_home, daemon, host) = forged_with_factory().await;
    let forget = |tx: &mut Tx<'_>| {
        let sql = "DELETE FROM factory_files WHERE path = ?1";
        tx.conn().execute(sql, [BOT])?;
        Ok(())
    };
    host.write(daemon.now_ms(), forget).await.expect("forgot");
    let file = host.path.join(BOT);
    let was = std::fs::read_to_string(&file).unwrap();
    let known = in_force(&host, BOT, Some(&was)).await;
    let refused = known.expect_err("nobody trusted it").into_rpc();
    assert_eq!(refused.code, code::CONFLICT);
    let why = format!("{BOT} isn't trusted yet");
    assert!(refused.message.starts_with(&why), "{refused:?}");
}

/// Nothing is read or written through a link, and what isn't a plain file
/// that Forge can read whole stays as it is.
#[tokio::test(flavor = "multi_thread")]
async fn forge_changes_no_file_that_isnt_plain_text_in_the_factory() {
    let (home, daemon, host) = forged_with_factory().await;
    let file = host.path.join(BOT);
    let refused = async |why: &str| {
        let refused = add(&daemon, &host, "# Forge's\n").await.expect_err(why);
        assert_eq!(refused.code, code::CONFLICT, "{refused:?}");
        assert!(refused.message.contains(why), "{refused:?}");
    };
    let big = format!("{}\n", "#".repeat(1024 * 1024)).into_bytes();
    for (bytes, why) in [(big, "too big"), (b"# caf\xe9\n".to_vec(), "can't read")] {
        std::fs::write(&file, &bytes).unwrap();
        refused(why).await;
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "left as it was");
    }

    let outside = home.path().join("elsewhere.toml");
    std::fs::write(&outside, "").unwrap();
    std::fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(&outside, &file).unwrap();
    refused("isn't a plain file").await;
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "");
    assert!(file.symlink_metadata().unwrap().is_symlink());

    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    refused("isn't a plain file").await;

    std::fs::remove_dir(&file).unwrap();
    nix::unistd::mkfifo(&file, nix::sys::stat::Mode::S_IRWXU).unwrap();
    refused("isn't a plain file").await;
}

/// A file is written beside its place first, then renamed over it: a link
/// put there is replaced, never followed, and a folder stops the write.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_left_where_forge_writes_first_isnt_written_through() {
    let (home, daemon, host) = forged_with_factory().await;
    let file = host.path.join(BOT);
    let next = file.with_file_name(".bot.toml.forge-new");
    let outside = home.path().join("elsewhere.toml");
    std::fs::write(&outside, "").unwrap();
    std::os::unix::fs::symlink(&outside, &next).unwrap();
    add(&daemon, &host, "# Forge's\n").await.expect("changed");
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "");
    next.symlink_metadata().expect_err("nothing left");

    let before = std::fs::read_to_string(&file).unwrap();
    std::fs::create_dir(&next).unwrap();
    let failed = add(&daemon, &host, "# Again\n")
        .await
        .expect_err("a folder");
    assert!(failed.message.contains("can't write"), "{failed:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn changes_made_at_once_are_all_kept() {
    let (_home, daemon, host) = forged_with_factory().await;
    let (one, two, three) = tokio::join!(
        add(&daemon, &host, "# one\n"),
        add(&daemon, &host, "# two\n"),
        add(&daemon, &host, "# three\n"),
    );
    for changed in [one, two, three] {
        changed.expect("changed");
    }
    let now = std::fs::read_to_string(host.path.join(BOT)).unwrap();
    for line in ["# one\n", "# two\n", "# three\n"] {
        assert!(now.contains(line), "{line} lost:\n{now}");
    }
}
