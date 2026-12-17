//! Rules proposed for the team (spec §8.4): an "always, shared with the
//! team" answer waits as a proposal. Accepting it writes the rule into the
//! bot's `bot.toml`, trusted as yours, so the next run uses it and nothing
//! asks about Forge's own write; rejecting it changes nothing. Only you
//! answer it, only once, and only while the file is the version in force.

use crate::harness::{Daemon, bot_toml, command, last_results, reload, resolve, run_answering};
use crate::secrets::set;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalStatus, Ask, GrantScope, Notification, code, method,
};
use serde_json::json;
use std::path::Path;
use tokio::sync::mpsc::UnboundedReceiver;

/// The approvals waiting on you.
async fn open(client: &Client) -> Vec<ApprovalInfo> {
    client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all: false,
                limit: 100,
            },
        )
        .await
        .expect("approval.list")
}

/// The one proposal waiting on you.
async fn proposal(client: &Client) -> u64 {
    let open = open(client).await;
    let found: Vec<u64> = open
        .iter()
        .filter(|a| matches!(a.ask, Ask::Proposal(_)))
        .map(|a| a.id)
        .collect();
    let [id] = found.as_slice() else {
        panic!("one proposal: {open:?}");
    };
    *id
}

/// The trust asks waiting on you, by path.
async fn trust_asks(client: &Client) -> Vec<(u64, String)> {
    open(client)
        .await
        .into_iter()
        .filter_map(|a| match a.ask {
            Ask::Trust(t) => Some((a.id, t.path)),
            _ => None,
        })
        .collect()
}

/// Run `@developer {line}`, answer its ask "always, shared with the team",
/// and give back the proposal it leaves.
async fn proposed(client: &Client, notes: &mut UnboundedReceiver<Notification>, line: &str) -> u64 {
    run_answering(
        client,
        notes,
        &format!("@developer {line}"),
        &[(GrantScope::Team, None)],
        "completed",
    )
    .await;
    proposal(client).await
}

fn bot_toml_of(factory: &Path, bot: &str) -> String {
    std::fs::read_to_string(factory.join(format!("bots/{bot}/bot.toml"))).expect("bot.toml")
}

async fn status(client: &Client, id: u64) -> ApprovalStatus {
    open(client)
        .await
        .iter()
        .find(|a| a.id == id)
        .map_or(ApprovalStatus::Approved, |a| a.status)
}

/// A daemon whose developer's `bot.toml` has a comment, and a linked
/// project, so a run's command has somewhere to run.
async fn daemon(turns: Vec<FakeTurn>) -> (Daemon, tempfile::TempDir) {
    let d = Daemon::start_with(turns, |f| {
        forge_testkit::write(
            f,
            "bots/developer/bot.toml",
            "# Developer: writes and fixes code.\n[bot]\nid = \"developer\"\nname = \"Developer\"\n",
        );
    })
    .await;
    let dir = tempfile::tempdir().expect("a project folder");
    d.link(dir.path()).await;
    (d, dir)
}

#[tokio::test(flavor = "multi_thread")]
async fn accepting_writes_the_rule_into_bot_toml_as_yours_and_the_next_run_uses_it() {
    let (d, _dir) = daemon(vec![
        command("ls"),
        FakeTurn::text("Done."),
        command("ls"),
        FakeTurn::text("Done."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    let id = proposed(&client, &mut notes, "ls").await;
    let before = bot_toml_of(d.factory_path(), "developer");
    assert!(!before.contains("permissions"), "{before}");

    let answered = resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("accepted");
    assert_eq!(answered.status, ApprovalStatus::Approved);
    let after = bot_toml_of(d.factory_path(), "developer");
    assert!(after.starts_with(&before), "kept as it was: {after}");
    assert!(
        after.contains("rule = \"ls\"") && after.contains("mode = \"always\""),
        "{after}"
    );
    assert!(
        trust_asks(&client).await.is_empty(),
        "Forge's write asks nothing"
    );
    reload(&client).await;
    assert!(trust_asks(&client).await.is_empty());

    // The rule is the team's now: the next `ls` asks nothing.
    run_answering(&client, &mut notes, "@developer ls", &[], "completed").await;
    assert!(
        last_results(&d)[0].starts_with("$ ls\n"),
        "{:?}",
        last_results(&d)
    );
    assert!(open(&client).await.is_empty(), "{:?}", open(&client).await);

    let again = resolve(&client, id, GrantScope::Once, None)
        .await
        .expect_err("answered once");
    assert_eq!(again.code, code::CONFLICT);
    assert_eq!(bot_toml_of(d.factory_path(), "developer"), after);
}

#[tokio::test(flavor = "multi_thread")]
async fn rejecting_changes_nothing_and_only_accept_or_reject_answer_it() {
    let (d, _dir) = daemon(vec![command("ls"), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    let id = proposed(&client, &mut notes, "ls").await;
    let before = bot_toml_of(d.factory_path(), "developer");

    // A proposal isn't a permission ask: it grants nothing for a run or a
    // Mac, and keeps nothing for the team but itself.
    for keep in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, id, keep, None).await.unwrap_err();
        assert_eq!(refused.code, code::CONFLICT, "{keep:?}");
    }
    let refused = resolve(&client, id, GrantScope::Deny, Some("ls …"))
        .await
        .unwrap_err();
    assert_eq!(refused.code, code::INVALID_PARAMS);
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);

    let answered = resolve(&client, id, GrantScope::Deny, None)
        .await
        .expect("rejected");
    assert_eq!(answered.status, ApprovalStatus::Rejected);
    assert_eq!(bot_toml_of(d.factory_path(), "developer"), before);
    let late = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(late.code, code::CONFLICT);
    assert_eq!(bot_toml_of(d.factory_path(), "developer"), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_is_taken_as_it_is_and_a_files_rule_too() {
    let (d, _dir) = daemon(vec![
        command("ls"),
        FakeTurn::text("Done."),
        FakeTurn::call(
            "",
            "write_file",
            &json!({ "path": "a.txt", "content": "x" }),
        ),
        FakeTurn::text("Done."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    let id = proposed(&client, &mut notes, "ls").await;
    let before = bot_toml_of(d.factory_path(), "developer");

    // A rule you keep is one its card showed: an edit is refused, the
    // narrower one too (edit the command when you answer the ask).
    for edit in ["ls …", "rm -rf / …", "ls; rm -rf /", "ls -la"] {
        for answer in [GrantScope::Once, GrantScope::Deny] {
            let refused = resolve(&client, id, answer, Some(edit)).await.unwrap_err();
            assert_eq!(refused.code, code::INVALID_PARAMS, "{edit}: {refused:?}");
        }
        assert_eq!(bot_toml_of(d.factory_path(), "developer"), before, "{edit}");
    }
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);

    // A file action's proposal keeps its mode.
    resolve(&client, id, GrantScope::Deny, None).await.unwrap();
    let id = proposed(&client, &mut notes, "write a.txt").await;
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("accepted");
    let after = bot_toml_of(d.factory_path(), "developer");
    assert!(after.contains("write = \"always\""), "{after}");
    assert!(after.starts_with(&before), "{after}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_that_asks_each_time_or_a_secret_now_in_it_refuses_the_proposal() {
    const VALUE: &str = "plain-value-4815162342";
    let (d, dir) = daemon(vec![
        command("ls"),
        FakeTurn::text("Done."),
        command(&format!("echo {VALUE}")),
        FakeTurn::text("Done."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    let id = proposed(&client, &mut notes, "ls").await;
    let before = bot_toml_of(d.factory_path(), "developer");

    // A policy made since asks each time for it: no rule can let it
    // through, so none is written.
    forge_testkit::write(
        d.factory_path(),
        "policies/caps.toml",
        "commands = [{ rule = \"ls\", mode = \"ask\" }]\n",
    );
    reload(&client).await;
    for (trust, _) in trust_asks(&client).await {
        resolve(&client, trust, GrantScope::Once, None)
            .await
            .unwrap();
    }
    let refused = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(refused.code, code::CONFLICT);
    assert!(
        refused
            .message
            .contains("a factory policy asks each time for `ls`"),
        "{}",
        refused.message
    );
    assert_eq!(bot_toml_of(d.factory_path(), "developer"), before);
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);
    resolve(&client, id, GrantScope::Deny, None).await.unwrap();

    // A value the project's `.env` now says is a secret is never written
    // into a file shared through Git.
    let id = proposed(&client, &mut notes, &format!("echo {VALUE}")).await;
    std::fs::write(dir.path().join(".env"), format!("API_TOKEN={VALUE}\n")).unwrap();
    let refused = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(refused.code, code::CONFLICT);
    assert!(refused.message.contains("secret"), "{}", refused.message);
    assert!(!refused.message.contains(VALUE), "{}", refused.message);
    assert_eq!(bot_toml_of(d.factory_path(), "developer"), before);
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);
}

/// Nobody told you of a secret when you allowed `env`, so a rule that would
/// now give it one isn't written, though the grant is one you trust.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_granted_since_refuses_the_proposal() {
    let (d, _dir) = daemon(vec![command("env"), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    let id = proposed(&client, &mut notes, "env").await;
    let path = d.factory_path().join("bots/developer/bot.toml");
    let granted = format!(
        "{}[permissions]\nsecrets = [{{ name = \"STRIPE_TEST_KEY\", commands = [\"env\"] }}]\n",
        bot_toml_of(d.factory_path(), "developer")
    );
    std::fs::write(&path, &granted).unwrap();
    reload(&client).await;
    for (trust, _) in trust_asks(&client).await {
        resolve(&client, trust, GrantScope::Once, None)
            .await
            .expect("trusted");
    }
    let refused = resolve(&client, id, GrantScope::Once, None)
        .await
        .expect_err("its card named no secret");
    assert_eq!(refused.code, code::CONFLICT);
    assert_eq!(
        refused.message,
        format!(
            "`env` would now let commands run with the secret `STRIPE_TEST_KEY`, which you \
             weren't told when you allowed it; reject approval {id}"
        )
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        granted,
        "unchanged"
    );
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);
    resolve(&client, id, GrantScope::Deny, None)
        .await
        .expect("rejected");
}

/// You were told of the key when you allowed the command, so the rule that
/// gives it without asking is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_the_ask_named_is_no_reason_to_refuse_its_proposal() {
    let d = Daemon::start_with([command("env"), FakeTurn::text("Done.")], |f| {
        bot_toml(
            f,
            "developer",
            "[permissions]\nsecrets = [{ name = \"STRIPE_TEST_KEY\", commands = [\"env\"] }]",
        );
    })
    .await;
    let dir = tempfile::tempdir().expect("a project folder");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    set(&client, "STRIPE_TEST_KEY", "a_key_for_a_test")
        .await
        .expect("set");
    let id = proposed(&client, &mut notes, "env").await;
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("its ask named the key");
    assert_eq!(status(&client, id).await, ApprovalStatus::Approved);
    let written = bot_toml_of(d.factory_path(), "developer");
    assert!(written.contains("rule = \"env\""), "{written}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_made_outside_forge_holds_the_proposal_until_you_trust_it() {
    let (d, _dir) = daemon(vec![command("ls"), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    let id = proposed(&client, &mut notes, "ls").await;
    let path = d.factory_path().join("bots/developer/bot.toml");
    let edited = format!(
        "{}# Edited by hand.\n",
        bot_toml_of(d.factory_path(), "developer")
    );
    std::fs::write(&path, &edited).unwrap();

    let refused = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    assert!(
        refused.message.contains("waits for your answer"),
        "{}",
        refused.message
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), edited, "unchanged");
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);

    let asks = trust_asks(&client).await;
    let [(trust, file)] = asks.as_slice() else {
        panic!("one trust ask: {asks:?}");
    };
    assert_eq!(file, "bots/developer/bot.toml");
    resolve(&client, *trust, GrantScope::Once, None)
        .await
        .expect("trusted");
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("accepted once the change is trusted");
    let after = std::fs::read_to_string(&path).unwrap();
    assert!(
        after.contains("# Edited by hand.") && after.contains("rule = \"ls\""),
        "{after}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn never_in_bot_toml_wins_over_a_proposal() {
    let (d, _dir) = daemon(vec![command("ls"), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    let id = proposed(&client, &mut notes, "ls").await;
    let path = d.factory_path().join("bots/developer/bot.toml");
    let never = format!(
        "{}\n[permissions]\ncommands = [{{ rule = \"ls\", mode = \"never\" }}]\n",
        bot_toml_of(d.factory_path(), "developer")
    );
    std::fs::write(&path, &never).unwrap();
    reload(&client).await;
    let (trust, _) = trust_asks(&client).await[0].clone();
    resolve(&client, trust, GrantScope::Once, None)
        .await
        .expect("trusted");

    let refused = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(refused.code, code::CONFLICT);
    assert!(refused.message.contains("never"), "{}", refused.message);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), never);
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_in_bot_tomls_place_or_on_its_way_is_never_followed() {
    const NOT_PLAIN: &str = "isn't a plain file in the factory folder";
    let (d, _dir) = daemon(vec![command("ls"), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    let id = proposed(&client, &mut notes, "ls").await;
    let factory = d.factory_path().to_path_buf();
    let text = bot_toml_of(&factory, "developer");
    let path = factory.join("bots/developer/bot.toml");
    let outside = tempfile::tempdir().unwrap();
    let refused_as_not_plain = |refused: forge_proto::RpcError| {
        assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
        assert!(refused.message.contains(NOT_PLAIN), "{}", refused.message);
    };

    // The file is a link to one inside the factory, with the same text:
    // a link is never read or replaced, wherever it leads.
    let inside = factory.join("bots/developer/kept.toml");
    std::fs::write(&inside, &text).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&inside, &path).unwrap();
    refused_as_not_plain(
        resolve(&client, id, GrantScope::Once, None)
            .await
            .unwrap_err(),
    );
    assert!(path.is_symlink(), "left as it was");
    assert_eq!(std::fs::read_to_string(&inside).unwrap(), text);

    // The file is a link to one outside the factory.
    let target = outside.path().join("bot.toml");
    std::fs::write(&target, &text).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    refused_as_not_plain(
        resolve(&client, id, GrantScope::Once, None)
            .await
            .unwrap_err(),
    );
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        text,
        "never written"
    );
    assert!(path.is_symlink());

    // The bot's folder is a link to one outside the factory.
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_file(&inside).unwrap();
    let folder = factory.join("bots/developer");
    let moved = outside.path().join("developer");
    std::fs::rename(&folder, &moved).unwrap();
    std::fs::write(moved.join("bot.toml"), &text).unwrap();
    std::os::unix::fs::symlink(&moved, &folder).unwrap();
    refused_as_not_plain(
        resolve(&client, id, GrantScope::Once, None)
            .await
            .unwrap_err(),
    );
    assert_eq!(
        std::fs::read_to_string(moved.join("bot.toml")).unwrap(),
        text,
        "never written"
    );
    assert!(!moved.join(".bot.toml.forge-new").exists());
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);
}

#[tokio::test(flavor = "multi_thread")]
async fn accepting_and_rejecting_at_once_leave_the_file_as_the_winner_says() {
    const PROGRAMS: [&str; 5] = ["ls", "pwd", "date", "whoami", "hostname"];
    let turns: Vec<FakeTurn> = PROGRAMS
        .iter()
        .flat_map(|p| [command(p), FakeTurn::text("Done.")])
        .collect();
    let (d, _dir) = daemon(turns).await;
    let (client, mut notes) = d.watcher().await;
    let other = d.client().await;
    // The rejection comes a little later each time, so one lands while
    // the acceptance is writing.
    for (later, program) in (0u64..).zip(PROGRAMS) {
        let id = proposed(&client, &mut notes, program).await;
        let before = bot_toml_of(d.factory_path(), "developer");
        let (accepted, rejected) =
            tokio::join!(resolve(&client, id, GrantScope::Once, None), async {
                tokio::time::sleep(std::time::Duration::from_micros(later * 700)).await;
                resolve(&other, id, GrantScope::Deny, None).await
            },);
        assert_ne!(
            accepted.is_ok(),
            rejected.is_ok(),
            "{accepted:?} {rejected:?}"
        );
        let refused = accepted.as_ref().err().or(rejected.as_ref().err()).unwrap();
        assert_eq!(refused.code, code::CONFLICT, "{program}");
        let after = bot_toml_of(d.factory_path(), "developer");
        if accepted.is_ok() {
            assert!(after.contains(&format!("rule = \"{program}\"")), "{after}");
        } else {
            assert_eq!(after, before, "{program}: rejected, so unchanged");
        }
        reload(&client).await;
        assert!(
            trust_asks(&client).await.is_empty(),
            "{program}: Forge's own write never waits for your trust"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_accepts_at_once_write_the_rule_once() {
    let (d, _dir) = daemon(vec![command("ls"), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    let id = proposed(&client, &mut notes, "ls").await;
    let other = d.client().await;
    let (a, b) = tokio::join!(
        resolve(&client, id, GrantScope::Once, None),
        resolve(&other, id, GrantScope::Once, None),
    );
    assert_eq!(
        [a.is_ok(), b.is_ok()].iter().filter(|ok| **ok).count(),
        1,
        "{a:?} {b:?}"
    );
    let refused = a.err().or(b.err()).unwrap();
    assert_eq!(refused.code, code::CONFLICT);
    let after = bot_toml_of(d.factory_path(), "developer");
    assert_eq!(after.matches("rule = ").count(), 1, "{after}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_for_a_bot_that_left_is_refused() {
    let d = Daemon::start_with(vec![command("ls"), FakeTurn::text("Done.")], |f| {
        forge_testkit::write(f, "bots/qa/bot.toml", "[bot]\nid = \"qa\"\nname = \"QA\"\n");
        forge_testkit::write(f, "bots/qa/system.md", "Test it.");
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_answering(
        &client,
        &mut notes,
        "@qa ls",
        &[(GrantScope::Team, None)],
        "completed",
    )
    .await;
    let id = proposal(&client).await;
    let path = d.factory_path().join("bots/qa/bot.toml");
    std::fs::remove_dir_all(d.factory_path().join("bots/qa")).unwrap();
    reload(&client).await;
    for (trust, _) in trust_asks(&client).await {
        resolve(&client, trust, GrantScope::Once, None)
            .await
            .expect("trusted");
    }
    reload(&client).await;

    let refused = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    assert!(
        refused.message.contains("isn't one of the factory's bots"),
        "{}",
        refused.message
    );
    assert!(!path.exists(), "nothing written for a bot that left");
    assert_eq!(status(&client, id).await, ApprovalStatus::Pending);
    let rejected = resolve(&client, id, GrantScope::Deny, None)
        .await
        .expect("rejected");
    assert_eq!(rejected.status, ApprovalStatus::Rejected);
}
