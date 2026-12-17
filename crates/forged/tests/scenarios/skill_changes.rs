//! Changes a bot proposes to its skills (spec §5.2, M2's "qa's skill change
//! shows as a diff and applies only when you accept it"): the change waits
//! for you as a proposal, shown as a diff from the file as it is, while the
//! run goes on. Nothing changes until you accept it; rejecting it changes
//! nothing; you may replace its text with yours first. Only the bot's own
//! skills, only text that may be shared through Git, and only over the
//! version it was made to.

use crate::harness::{
    Daemon, approval_notices, bot_toml, command, event, last_results, next_ask, post, resolve,
    run_to_end, tool_results,
};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalNotice, ApprovalParams, ApprovalStatus, Ask,
    DiffKind, GrantScope, ProposalEditParams, ProposalText, RpcError, SkillChangeAsk, code, method,
};
use serde_json::json;
use std::path::PathBuf;

const SKILL: &str = "---\nname: test-design\ndescription: How to design tests.\n---\n# Test design\n\nOne behaviour per test.\n";
const NEW: &str = "---\nname: test-design\ndescription: How to design tests.\n---\n# Test design\n\nSeed the test database first.\nOne behaviour per test.\n";
const MINE: &str = "---\nname: test-design\ndescription: How to design tests.\n---\n# Test design\n\nReset the test database first.\nOne behaviour per test.\n";
const FILE: &str = "skills/test-design/SKILL.md";
const VALUE: &str = "tok-4f9a2c7e1b";

fn propose(content: &str, reason: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "propose_skill_change",
        &json!({ "skill": "test-design", "content": content, "reason": reason }),
    )
}

fn read() -> FakeTurn {
    FakeTurn::call("", "read_skill", &json!({ "skill": "test-design" }))
}

/// A daemon whose developer uses the skill `test-design`, with a linked
/// project whose `.env` holds a secret.
async fn daemon(turns: Vec<FakeTurn>) -> (Daemon, tempfile::TempDir) {
    let d = Daemon::start_with(turns, |f| {
        forge_testkit::write(f, FILE, SKILL);
        forge_testkit::write(
            f,
            "skills/secret-plans/SKILL.md",
            "---\nname: secret-plans\ndescription: Not the developer's.\n---\nNo.\n",
        );
        bot_toml(f, "developer", "[context]\nskills = [\"test-design\"]");
    })
    .await;
    let dir = tempfile::tempdir().expect("a project folder");
    std::fs::write(dir.path().join(".env"), format!("API_TOKEN={VALUE}\n")).expect("a .env");
    d.link(dir.path()).await;
    (d, dir)
}

fn skill_md(d: &Daemon) -> PathBuf {
    d.factory_path().join(FILE)
}

fn on_disk(d: &Daemon) -> String {
    std::fs::read_to_string(skill_md(d)).expect("SKILL.md")
}

async fn approvals(client: &Client, all: bool) -> Vec<ApprovalInfo> {
    client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all,
                limit: 100,
            },
        )
        .await
        .expect("approval.list")
}

/// The skill changes waiting on you.
async fn waiting(client: &Client) -> Vec<(u64, SkillChangeAsk)> {
    approvals(client, false)
        .await
        .into_iter()
        .filter_map(|a| match a.ask {
            Ask::SkillChange(s) => Some((a.id, s)),
            _ => None,
        })
        .collect()
}

/// The one skill change waiting on you.
async fn the_change(client: &Client) -> (u64, SkillChangeAsk) {
    let found = waiting(client).await;
    let [one] = found.as_slice() else {
        panic!("one skill change: {found:?}");
    };
    one.clone()
}

async fn status(client: &Client, id: u64) -> ApprovalStatus {
    let a: ApprovalInfo = client
        .call(method::APPROVAL_GET, ApprovalParams { factory: None, id })
        .await
        .expect("approval.get");
    a.status
}

async fn text_of(client: &Client, id: u64) -> Result<ProposalText, RpcError> {
    client
        .call(method::PROPOSAL_GET, ApprovalParams { factory: None, id })
        .await
        .map_err(rpc)
}

async fn edit(client: &Client, id: u64, content: &str) -> Result<ApprovalInfo, RpcError> {
    client
        .call(
            method::PROPOSAL_EDIT,
            ProposalEditParams {
                factory: None,
                id,
                content: content.into(),
            },
        )
        .await
        .map_err(rpc)
}

fn rpc(e: forge::ClientError) -> RpcError {
    match e {
        forge::ClientError::Rpc(rpc) => rpc,
        other => panic!("the call failed: {other}"),
    }
}

fn refused(e: &RpcError, code: i64, says: &str) {
    assert_eq!(e.code, code, "{}", e.message);
    assert!(e.message.contains(says), "{says}: {}", e.message);
}

/// The diff's changed lines, as `+ text` and `- text`.
fn changed(s: &SkillChangeAsk) -> Vec<String> {
    s.diff
        .iter()
        .filter_map(|l| match l.kind {
            DiffKind::Added => Some(format!("+ {}", l.text)),
            DiffKind::Removed => Some(format!("- {}", l.text)),
            DiffKind::Kept | DiffKind::Gap => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_skill_change_waits_as_a_diff_and_applies_only_when_accepted() {
    let (d, _dir) = daemon(vec![
        propose(NEW, "My first attempt failed on data it didn't create."),
        FakeTurn::text("Proposed."),
        read(),
        FakeTurn::text("Done."),
        read(),
        FakeTurn::text("Done."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    let offered = |d: &Daemon| -> Vec<String> {
        d.fake.requests()[0]
            .tools
            .iter()
            .map(|t| t.name.clone())
            .collect()
    };

    // The run goes on: proposing asks nothing and waits for nothing.
    run_to_end(&client, &mut notes, "@developer write tests", "completed").await;
    assert!(offered(&d).contains(&"propose_skill_change".to_string()));
    let (id, change) = the_change(&client).await;
    let said = tool_results(&d.fake.requests()[1].messages);
    assert_eq!(
        said,
        [format!(
            "Proposed the change to `test-design` (approval {id}). Nothing changes until the \
             person accepts it; go on with your work."
        )]
    );
    assert_eq!(
        (
            change.bot.as_str(),
            change.file.as_str(),
            change.tainted,
            change.stale
        ),
        ("developer", FILE, false, false)
    );
    assert_eq!(
        change.reason,
        "My first attempt failed on data it didn't create."
    );
    assert_eq!(changed(&change), ["+ Seed the test database first."]);
    let added = change.diff.iter().find(|l| l.kind == DiffKind::Added);
    assert_eq!(added.map(|l| l.line), Some(7), "numbered in the new text");
    let notices = approval_notices(&client, "all").await;
    assert!(
        notices.contains(&ApprovalNotice::Asks {
            id,
            what: "developer proposes a change to the skill test-design".into(),
        }),
        "{notices:?}"
    );

    // Nothing changed: the next run reads the skill as it was.
    assert_eq!(on_disk(&d), SKILL);
    run_to_end(&client, &mut notes, "@developer again", "completed").await;
    assert_eq!(last_results(&d), [format!("{FILE}:\n{SKILL}")]);

    // Accepted, it's the file; the next run reads it.
    let answered = resolve(&client, id, GrantScope::Once, None).await.unwrap();
    assert_eq!(answered.status, ApprovalStatus::Approved);
    assert_eq!(answered.run, None, "no run waits on it");
    assert_eq!(on_disk(&d), NEW);
    run_to_end(&client, &mut notes, "@developer once more", "completed").await;
    assert_eq!(last_results(&d), [format!("{FILE}:\n{NEW}")]);
    assert!(waiting(&client).await.is_empty());
    let again = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&again, code::CONFLICT, "already approved");
}

#[tokio::test(flavor = "multi_thread")]
async fn your_edit_replaces_the_text_and_rejecting_changes_nothing() {
    let (d, _dir) = daemon(vec![
        propose(NEW, "Seed first."),
        FakeTurn::text("Proposed."),
        propose(NEW, "Seed first."),
        FakeTurn::text("Proposed."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer one", "completed").await;
    let (id, _) = the_change(&client).await;
    assert_eq!(text_of(&client, id).await.unwrap().content, NEW);

    // Your text, checked as the bot's was; the file is left alone.
    let edited = edit(&client, id, MINE).await.unwrap();
    let Ask::SkillChange(shown) = &edited.ask else {
        panic!("{edited:?}");
    };
    assert_eq!(changed(shown), ["+ Reset the test database first."]);
    assert_eq!(edited.status, ApprovalStatus::Pending);
    assert_eq!(text_of(&client, id).await.unwrap().content, MINE);
    for (bad, says) in [
        ("", "the text is empty"),
        ("---\nname: other\ndescription: x\n---\n", "the SKILL.md"),
        (&format!("{MINE}token {VALUE}\n"), "secret"),
        (&MINE.replace("Reset", "Re\u{202E}set"), "U+202E"),
        (&MINE.replace("Reset", "Re\u{1b}[2Jset"), "U+001B"),
        // A line ends in `\n` or `\r\n`; a `\r` alone sends the cursor back.
        (&MINE.replace("Reset", "Re\rset"), "U+000D"),
        (&"x".repeat(65 * 1024), "larger than 64 KB"),
    ] {
        let e = edit(&client, id, bad).await.unwrap_err();
        refused(&e, code::INVALID_PARAMS, says);
        assert!(!e.message.contains(VALUE), "{}", e.message);
    }
    assert_eq!(text_of(&client, id).await.unwrap().content, MINE);
    assert_eq!(on_disk(&d), SKILL);

    // A proposal is accepted or rejected as it is: no other answer, no
    // command.
    for answer in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let e = resolve(&client, id, answer, None).await.unwrap_err();
        refused(
            &e,
            code::CONFLICT,
            "`once` (accept it) or `deny` (reject it)",
        );
    }
    let e = resolve(&client, id, GrantScope::Once, Some("rm -rf /"))
        .await
        .unwrap_err();
    refused(&e, code::INVALID_PARAMS, "proposal.edit");
    resolve(&client, id, GrantScope::Once, None).await.unwrap();
    assert_eq!(on_disk(&d), MINE, "your text is the one written");

    // Rejected: nothing changes, and it's answered for good.
    run_to_end(&client, &mut notes, "@developer two", "completed").await;
    let (id, _) = the_change(&client).await;
    let answered = resolve(&client, id, GrantScope::Deny, None).await.unwrap();
    assert_eq!(answered.status, ApprovalStatus::Rejected);
    assert_eq!(on_disk(&d), MINE);
    refused(
        &edit(&client, id, SKILL).await.unwrap_err(),
        code::CONFLICT,
        "already rejected",
    );
    refused(
        &resolve(&client, id, GrantScope::Once, None)
            .await
            .unwrap_err(),
        code::CONFLICT,
        "already rejected",
    );
    assert_eq!(on_disk(&d), MINE);
    let all = approvals(&client, true).await;
    assert_eq!(
        all.iter()
            .filter(|a| matches!(a.ask, Ask::SkillChange(_)))
            .count(),
        2
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_proposes_only_for_its_own_skills_and_only_text_it_may_share() {
    let mut turns = Vec::new();
    for (skill, content, reason) in [
        ("secret-plans", NEW, "mine now"),
        (
            "test-design",
            "---\nname: other\ndescription: x\n---\n",
            "rename",
        ),
        ("test-design", SKILL, "same"),
        ("test-design", "  \n", "empty"),
        ("test-design", &"y".repeat(65 * 1024), "big"),
        (
            "test-design",
            &NEW.replace("Seed", "S\u{200B}eed"),
            "hidden",
        ),
        (
            "test-design",
            &format!("{NEW}token {VALUE}\n"),
            "with a secret",
        ),
        ("test-design", NEW, "  "),
        ("test-design", NEW, "fine\u{202E}evil"),
        ("test-design", NEW, &format!("because {VALUE}")),
    ] {
        turns.push(FakeTurn::call(
            "",
            "propose_skill_change",
            &json!({ "skill": skill, "content": content, "reason": reason }),
        ));
    }
    turns.extend([
        propose(NEW, "Seed first."),
        propose(MINE, "Or reset."),
        FakeTurn::text("Done."),
    ]);
    let (d, _dir) = daemon(turns).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer improve", "completed").await;

    let results = last_results(&d);
    let says = [
        "`secret-plans` isn't one of your skills; you may propose changes to: test-design.",
        "Nothing was proposed: the SKILL.md",
        "Nothing was proposed: that's the skill's text as it is.",
        "Nothing was proposed: the text is empty.",
        "Nothing was proposed: the text is larger than 64 KB.",
        "Nothing was proposed: the text holds a character a diff wouldn't show (U+200B).",
        "Nothing was proposed: the text holds what looks like a secret",
        "Nothing was proposed: say why, in `reason`.",
        "Nothing was proposed: say why in plain words, on one line, with nothing hidden.",
        "Nothing was proposed: the reason holds what looks like a secret",
        "Proposed the change to `test-design`",
        "Nothing was proposed: your change to `test-design` still waits for the person",
    ];
    assert_eq!(results.len(), says.len(), "{results:?}");
    for (result, said) in results.iter().zip(says) {
        assert!(result.starts_with(said), "{said}:\n{result}");
        assert!(!result.contains(VALUE), "{result}");
    }
    let (_, only) = the_change(&client).await;
    assert_eq!(changed(&only), ["+ Seed the test database first."]);
    assert_eq!(on_disk(&d), SKILL);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_skill_changed_since_the_proposal_is_never_written_over() {
    let (d, _dir) = daemon(vec![
        propose(NEW, "Seed first."),
        FakeTurn::text("Proposed."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer one", "completed").await;
    let (id, _) = the_change(&client).await;

    // Someone changed the skill meanwhile: the change is marked stale, and
    // accepting it would undo theirs.
    let theirs = SKILL.replace("One behaviour", "Exactly one behaviour");
    std::fs::write(skill_md(&d), &theirs).unwrap();
    let (_, stale) = the_change(&client).await;
    assert!(stale.stale);
    assert!(
        changed(&stale).contains(&"- Exactly one behaviour per test.".to_string()),
        "the diff is from the file as it is: {:?}",
        changed(&stale)
    );
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&e, code::CONFLICT, "changed since the proposal was made");
    assert_eq!(on_disk(&d), theirs);
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);

    // The file is gone: nothing to change it over.
    std::fs::remove_file(skill_md(&d)).unwrap();
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&e, code::CONFLICT, "isn't there anymore");
    assert!(!skill_md(&d).exists(), "nothing written");
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);

    // The file already says what it proposes: accepting writes nothing.
    std::fs::write(skill_md(&d), NEW).unwrap();
    resolve(&client, id, GrantScope::Once, None).await.unwrap();
    assert_eq!(on_disk(&d), NEW);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_in_the_skills_place_is_never_followed() {
    let (d, _dir) = daemon(vec![
        propose(NEW, "Seed first."),
        FakeTurn::text("Proposed."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer one", "completed").await;
    let (id, _) = the_change(&client).await;
    let outside = tempfile::tempdir().unwrap();

    // SKILL.md is a link to another file in the factory, which says what
    // it said: never written through.
    let inner = d.factory_path().join("skills/test-design/kept.md");
    std::fs::write(&inner, SKILL).unwrap();
    std::fs::remove_file(skill_md(&d)).unwrap();
    std::os::unix::fs::symlink(&inner, skill_md(&d)).unwrap();
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(
        &e,
        code::CONFLICT,
        "isn't a plain file in the factory folder",
    );
    assert_eq!(std::fs::read_to_string(&inner).unwrap(), SKILL);
    assert!(skill_md(&d).is_symlink(), "left as it was");

    // SKILL.md is a link to a file outside, which says what it said.
    let target = outside.path().join("SKILL.md");
    std::fs::write(&target, SKILL).unwrap();
    std::fs::remove_file(skill_md(&d)).unwrap();
    std::os::unix::fs::symlink(&target, skill_md(&d)).unwrap();
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(
        &e,
        code::CONFLICT,
        "isn't a plain file in the factory folder",
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), SKILL);
    assert!(skill_md(&d).is_symlink(), "left as it was");

    // The skill's folder is a link to one outside.
    let folder = d.factory_path().join("skills/test-design");
    let away = outside.path().join("test-design");
    std::fs::create_dir(&away).unwrap();
    std::fs::write(away.join("SKILL.md"), SKILL).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink(&away, &folder).unwrap();
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(e.code, code::CONFLICT, "{}", e.message);
    assert_eq!(
        std::fs::read_to_string(away.join("SKILL.md")).unwrap(),
        SKILL
    );
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_from_a_tainted_run_is_marked_and_only_skill_changes_are_edited() {
    let (d, _dir) = daemon(vec![
        command("ls"),
        propose(NEW, "Seed first."),
        FakeTurn::text("Proposed."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", "@developer look").await;
    let number = posted.runs[0].number;
    let asked = next_ask(&mut notes).await;
    // The run read content from outside before it proposed.
    let store = d.store();
    store
        .write(1, move |tx| {
            tx.conn()
                .execute(
                    "UPDATE runs SET tainted = 1 WHERE number = ?1",
                    [i64::try_from(number).unwrap()],
                )
                .map_err(forge_store::StoreError::from)
        })
        .await
        .unwrap();
    resolve(&client, asked, GrantScope::Once, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    let (id, change) = the_change(&client).await;
    assert!(change.tainted);
    let stored = store
        .read(move |c| forge_store::proposals::by_approval(c, i64::try_from(id).unwrap()))
        .await
        .unwrap()
        .unwrap();
    assert!(stored.tainted);

    // A permission ask's text can't be edited, nor fetched as one.
    refused(
        &edit(&client, asked, MINE).await.unwrap_err(),
        code::CONFLICT,
        "isn't a skill change",
    );
    refused(
        &text_of(&client, asked).await.unwrap_err(),
        code::CONFLICT,
        "asks to write no text",
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_value_the_project_now_calls_a_secret_is_never_written() {
    const LATER: &str = "tok-later-77c1e0";
    let (d, dir) = daemon(vec![
        propose(&format!("{NEW}Use {LATER}.\n"), "Seed first."),
        FakeTurn::text("Proposed."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer one", "completed").await;
    let (id, _) = the_change(&client).await;
    std::fs::write(
        dir.path().join(".env"),
        format!("API_TOKEN={VALUE}\nLATER_TOKEN={LATER}\n"),
    )
    .unwrap();
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&e, code::CONFLICT, "secret");
    assert!(!e.message.contains(LATER), "{}", e.message);
    assert_eq!(on_disk(&d), SKILL);
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);
    let shown = text_of(&client, id).await.unwrap().content;
    assert!(!shown.contains(LATER), "shown without it: {shown}");
}

/// You edit a change while it's being accepted elsewhere: the file ends as
/// the text the winner saw, never your edit taken while the old text is
/// written.
#[tokio::test(flavor = "multi_thread")]
async fn editing_and_accepting_at_once_write_the_text_the_winner_saw() {
    const ROUNDS: u32 = 5;
    let proposed = |i: u32| format!("{SKILL}Step {i}.\n");
    let mine = |i: u32| format!("{SKILL}Mine {i}.\n");
    let mut turns = Vec::new();
    for i in 0..ROUNDS {
        turns.extend([
            propose(&proposed(i), "One more step."),
            FakeTurn::text("Proposed."),
        ]);
    }
    let (d, _dir) = daemon(turns).await;
    let (client, mut notes) = d.watcher().await;
    for i in 0..ROUNDS {
        run_to_end(&client, &mut notes, &format!("@developer {i}"), "completed").await;
        let (id, _) = the_change(&client).await;
        let other = d.client().await;
        let text = mine(i);
        let editing = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_micros(u64::from(i) * 400)).await;
            edit(&other, id, &text).await
        });
        let accepted = resolve(&client, id, GrantScope::Once, None).await;
        let edited = editing.await.unwrap();
        accepted.expect("the accept is taken");
        let want = match &edited {
            Ok(_) => mine(i),
            Err(e) => {
                refused(e, code::CONFLICT, "");
                proposed(i)
            }
        };
        assert_eq!(on_disk(&d), want, "round {i}: {edited:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_skill_forge_wont_read_takes_no_proposal() {
    let (d, _dir) = daemon(vec![propose(NEW, "Seed first."), FakeTurn::text("Done.")]).await;
    let kept = d.factory_path().join("skills/test-design/kept.md");
    std::fs::write(&kept, SKILL).unwrap();
    std::fs::remove_file(skill_md(&d)).unwrap();
    std::os::unix::fs::symlink(&kept, skill_md(&d)).unwrap();
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer improve", "completed").await;
    let results = last_results(&d);
    assert_eq!(results.len(), 1, "{results:?}");
    assert!(
        results[0].starts_with(
            "Nothing was proposed: skills/test-design/SKILL.md can't be read: it isn't a plain \
             file in the folder."
        ),
        "{}",
        results[0]
    );
    assert!(waiting(&client).await.is_empty());
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), SKILL);
}
