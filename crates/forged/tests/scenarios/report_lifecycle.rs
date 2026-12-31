//! Freshness and silent exhaustion at report-run boundaries. Optional prose
//! never outlives the ask or project fact it explains, and never asks anew.

use crate::harness::{
    Daemon, MAIN, all_approvals, asked, bot_toml, call, event, eventually, held, history,
    make_project, next_ask_of, post, resolve, runs,
};
use forge::Client;
use forge_core::Clock;
use forge_core::approval::{Ask, Closed, QuestionAsk, Resolution, Said};
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{ApprovalKind, CardInfo, GrantScope, RunStatus, RunSummary, method};
use forge_store::{approvals, reports};
use serde_json::json;
use std::time::Duration;

async fn complete_project(client: &Client, project: &str) {
    make_project(client, project, None).await;
    let c: CardInfo = call(
        client,
        method::CARD_CREATE,
        json!({ "project": project, "title": "Export", "column": "review" }),
    )
    .await;
    let _: CardInfo = call(
        client,
        method::CARD_MOVE,
        json!({ "number": c.number, "version": c.version, "column": "done" }),
    )
    .await;
}

async fn report(d: &Daemon, client: &Client) -> RunSummary {
    let r = eventually("the optional report", async || {
        runs(client)
            .await
            .into_iter()
            .find(|r| r.mode == "roll_call")
    })
    .await;
    held(d, &r.id).await;
    r
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_run_without_a_card_can_produce_one_factory_report_and_never_a_loop() {
    let d = Daemon::reporting(
        [
            FakeTurn::Fail(LlmError::Provider("sign in before trying again".into())),
            FakeTurn::text("The work did not finish. Sign in before trying it again."),
        ],
        |_| {},
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    let source = post(&client, "all", "@developer inspect the work")
        .await
        .runs
        .remove(0);
    event(&mut notes, "run.failed", &format!("run:{}", source.number)).await;
    d.clock.sleep(Duration::from_secs(31));
    event(&mut notes, "run.completed", "run:2").await;
    let said = history(&client, "all").await;
    assert_eq!(
        said.iter()
            .filter(|m| m.author == "lead")
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["The work did not finish. Sign in before trying it again."]
    );
    assert_eq!(d.fake.requests().len(), 2);
    assert!(all_approvals(&client).await.is_empty());
    assert!(
        d.store()
            .read(|c| reports::ready(c, i64::MAX))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn two_close_finished_cards_get_one_factory_report_and_no_main_project_wrap_up() {
    let d = Daemon::reporting(
        [
            FakeTurn::text("First distinct source."),
            FakeTurn::text("Second distinct source."),
            FakeTurn::text("Both small fixes are ready. Checks remain."),
        ],
        |_| {},
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    for title in ["First", "Second"] {
        let _: CardInfo = call(&client, method::CARD_CREATE,
            json!({ "project": MAIN, "title": title, "column": "ready", "assignee": { "bot": "developer" } })).await;
        next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    }
    d.clock.sleep(Duration::from_secs(31));
    event(&mut notes, "run.completed", "run:3").await;
    let factory = history(&client, "all").await;
    assert_eq!(
        factory.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(),
        ["Both small fixes are ready. Checks remain."]
    );
    assert!(
        history(&client, MAIN)
            .await
            .iter()
            .all(|m| m.author != "lead")
    );
    let prompt = asked(&d, 2);
    assert!(
        prompt.contains("First distinct source.") && prompt.contains("Second distinct source."),
        "{prompt}"
    );
    assert_eq!(runs(&client).await.len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_later_project_completion_cannot_repeat_an_already_claimed_card_update() {
    let d = Daemon::reporting(
        [
            FakeTurn::text("Unique individual outcome not to repeat."),
            FakeTurn::text("The export work is ready; checks remain."),
            FakeTurn::text("The export project is complete; backlog ideas remain."),
        ],
        |_| {},
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    make_project(&client, "export", None).await;
    let _: CardInfo = call(
        &client,
        method::CARD_CREATE,
        json!({ "project": "export", "title": "Later idea", "column": "backlog" }),
    )
    .await;
    let _: CardInfo = call(&client, method::CARD_CREATE,
        json!({ "project": "export", "title": "Export", "column": "ready", "assignee": { "bot": "developer" } })).await;
    let done = next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    d.clock.sleep(Duration::from_secs(31));
    event(&mut notes, "run.completed", "run:2").await;
    resolve(&client, done.id, GrantScope::Once, None)
        .await
        .unwrap();
    d.clock.sleep(Duration::from_secs(31));
    event(&mut notes, "run.completed", "run:3").await;
    let earlier = asked(&d, 1);
    assert!(earlier.contains("Unique individual outcome not to repeat."));
    let later = asked(&d, 2);
    assert!(
        later.contains("The individual card update was already consumed."),
        "{later}"
    );
    assert!(
        !later.contains("Unique individual outcome not to repeat."),
        "{later}"
    );
    assert_eq!(
        history(&client, "all")
            .await
            .iter()
            .filter(|m| m.author == "lead")
            .count(),
        1
    );
    assert_eq!(
        history(&client, "export")
            .await
            .iter()
            .filter(|m| m.author == "lead")
            .count(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_changed_and_backlog_only_projects_cannot_invent_a_report() {
    let d = Daemon::reporting([FakeTurn::text("The actual change is complete.")], |_| {}).await;
    let client = d.client().await;
    make_project(&client, "ideas", None).await;
    let _: CardInfo = call(
        &client,
        method::CARD_CREATE,
        json!({ "project": "ideas", "title": "Maybe later", "column": "backlog" }),
    )
    .await;
    d.clock.sleep(Duration::from_secs(31));
    assert!(
        d.store()
            .read(|c| reports::ready(c, i64::MAX))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(runs(&client).await.is_empty());
    // The positive control forces the scheduler to consider the same
    // factory after the quiet period, without any timer-based assertions.
    complete_project(&client, "actual").await;
    d.clock.sleep(Duration::from_secs(31));
    eventually("the actual report", async || {
        history(&client, "actual")
            .await
            .iter()
            .any(|m| m.author == "lead")
            .then_some(())
    })
    .await;
    assert_eq!(runs(&client).await.len(), 1);
    assert_eq!(d.fake.requests().len(), 1);
    assert!(history(&client, "ideas").await.is_empty());
    assert!(history(&client, "all").await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answered_or_expired_ask_cannot_be_announced_by_a_report_already_running() {
    for expired in [false, true] {
        let mut d = Daemon::reporting([], |_| {}).await;
        d.session_env
            .push(("FORGE_FAKE_HOLD".into(), "unsaved".into()));
        d.restart().await;
        let (client, mut notes) = d.watcher().await;
        let now = d.clock.now_ms();
        let (ask, _) = d
            .store()
            .write(now, |tx| {
                approvals::ask(
                    tx,
                    approvals::NewApproval {
                        ask: &Ask::Question(QuestionAsk {
                            about: "format".into(),
                            question: "CSV or JSON?".into(),
                            choices: Vec::new(),
                            tainted: false,
                        }),
                        run_id: None,
                        call_key: None,
                        requested_by: "developer",
                        channel: Some("all"),
                    },
                )
            })
            .await
            .unwrap();
        d.clock.sleep(Duration::from_secs(31));
        let r = report(&d, &client).await;
        let now = d.clock.now_ms();
        d.store()
            .write(now, move |tx| {
                if expired {
                    approvals::close(tx, ask.id, Closed::Expired, "forge")
                } else {
                    approvals::answer(
                        tx,
                        ask.id,
                        &Resolution::said(Said::Text("CSV".into())),
                        "you",
                    )
                }
            })
            .await
            .unwrap();
        d.fake
            .push([FakeTurn::text("An answer still waits for the export.")]);
        std::fs::write(d.session_dir(&r.id).join("fake-claude.go"), "").unwrap();
        event(&mut notes, "run.completed", &format!("run:{}", r.number)).await;
        assert!(
            history(&client, "all").await.is_empty(),
            "no stale asking message"
        );
        assert_eq!(runs(&client).await.len(), 1);
        assert_eq!(
            all_approvals(&client).await.len(),
            1,
            "the report asks nothing new"
        );
        let prompt = asked(&d, 0);
        assert!(prompt.contains("An answer is still pending."));
        assert!(
            !prompt.contains("CSV or JSON?"),
            "don't repeat an ask shown beside the report"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_already_running_stays_silent_after_opt_out_or_loss_of_its_lead() {
    for reenable in [false, true] {
        for change in [
            forge_testkit::FORGE_TOML.replace("[chat]", "[chat]\nreports = false"),
            forge_testkit::FORGE_TOML
                .replace("default_bot = \"lead\"", "default_bot = \"missing\""),
        ] {
            let mut d = Daemon::reporting([], |_| {}).await;
            d.session_env
                .push(("FORGE_FAKE_HOLD".into(), "unsaved".into()));
            d.restart().await;
            let (client, mut notes) = d.watcher().await;
            complete_project(&client, "export").await;
            d.clock.sleep(Duration::from_secs(31));
            let r = report(&d, &client).await;
            forge_testkit::write(d.factory_path(), "forge.toml", &change);
            crate::harness::reload(&client).await;
            let trust =
                crate::harness::next_ask_of(&client, &mut notes, forge_proto::ApprovalKind::Trust)
                    .await;
            crate::harness::resolve(&client, trust.id, forge_proto::GrantScope::Once, None)
                .await
                .unwrap();
            if reenable {
                forge_testkit::write(d.factory_path(), "forge.toml", forge_testkit::FORGE_TOML);
                if change.contains("default_bot = \"missing\"") {
                    let why = crate::harness::load_refused(&client).await;
                    assert!(
                        why.contains("chat.default_bot `missing` isn't a bot"),
                        "{why}"
                    );
                } else {
                    crate::harness::reload(&client).await;
                }
                let trust = crate::harness::next_ask_of(
                    &client,
                    &mut notes,
                    forge_proto::ApprovalKind::Trust,
                )
                .await;
                crate::harness::resolve(&client, trust.id, forge_proto::GrantScope::Once, None)
                    .await
                    .unwrap();
            }
            d.fake.push([FakeTurn::text("The old export is complete.")]);
            std::fs::write(d.session_dir(&r.id).join("fake-claude.go"), "").unwrap();
            event(&mut notes, "run.completed", &format!("run:{}", r.number)).await;
            assert!(
                history(&client, "export")
                    .await
                    .iter()
                    .all(|m| m.author != "lead")
            );
            assert_eq!(runs(&client).await.len(), 1);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_at_its_token_budget_fails_without_an_ask_notice_or_notification() {
    let mut d = Daemon::reporting(
        [
            FakeTurn::call(
                "Never publish this intermediate reply.",
                "list_kept_files",
                &json!({}),
            ),
            FakeTurn::text("This cannot be reached."),
        ],
        |f| bot_toml(f, "lead", "[budgets]\ntokens = 10"),
    )
    .await;
    let client = d.client().await;
    complete_project(&client, "export").await;
    d.clock.sleep(Duration::from_secs(31));
    let r = eventually("the budget ends the report", async || {
        runs(&client)
            .await
            .into_iter()
            .find(|r| r.mode == "roll_call" && r.status == RunStatus::Failed)
    })
    .await;
    assert!(r.error.as_deref().unwrap().contains("token budget"));
    assert!(all_approvals(&client).await.is_empty());
    assert!(
        history(&client, "export")
            .await
            .iter()
            .all(|m| m.author != "lead"
                && !m.text.contains("budget")
                && !m.text.contains("failed"))
    );
    assert!(d.noticed.try_recv().is_err(), "no macOS notification");
    assert_eq!(d.fake.requests().len(), 1);
    assert!(
        d.store()
            .read(|c| reports::ready(c, i64::MAX))
            .await
            .unwrap()
            .is_empty(),
        "no retry or report loop"
    );
}
