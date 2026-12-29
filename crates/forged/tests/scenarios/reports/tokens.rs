//! Optional reports share the factory's daily token gate at scheduling
//! and again after ordinary-slot contention. Ineligible work stays silent.

use super::*;
use crate::harness::run_to_end;

fn limited(f: &std::path::Path) {
    forge_testkit::write(
        f,
        "forge.toml",
        &format!(
            "{}\n[budgets]\ndaily_tokens = 1000\nmax_concurrent_runs = 1\n",
            forge_testkit::FORGE_TOML
        ),
    );
}

async fn used(d: &Daemon, number: u64, tokens: u64) {
    d.store()
        .write(d.clock.now_ms(), move |tx| {
            tx.conn().execute(
                "UPDATE runs SET tokens_in = ?1, tokens_out = 0 WHERE number = ?2",
                [
                    i64::try_from(tokens).expect("fixture tokens fit"),
                    i64::try_from(number).expect("fixture number fits"),
                ],
            )?;
            Ok(())
        })
        .await
        .expect("record the fixture's token usage");
}

async fn consumed(d: &Daemon) {
    eventually("ineligible report consumed", async || {
        d.store()
            .read(|c| reports::ready(c, i64::MAX))
            .await
            .expect("read pending reports")
            .is_empty()
            .then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn factory_daily_tokens_gate_reports_before_scheduling_with_a_below_limit_control() {
    for tokens in [1000, 1001, 999] {
        let d = Daemon::start_with([FakeTurn::text("Read the work.")], limited).await;
        let (client, mut notes) = d.watcher().await;
        let prior = run_to_end(&client, &mut notes, "@developer read", "completed").await;
        used(&d, prior.run.number, tokens).await;
        make_project(&client, "export", None).await;
        create(&client, "export", "review", None).await;
        move_to(&client, 1, "done").await;
        if tokens < 1000 {
            d.fake.push([FakeTurn::text("The export is complete.")]);
        }
        d.clock.sleep(Duration::from_secs(31));
        if tokens < 1000 {
            assert_eq!(report_ended(&client).await.status, RunStatus::Completed);
            assert!(
                history(&client, "export")
                    .await
                    .iter()
                    .any(|m| m.author == "lead")
            );
        }
        consumed(&d).await;
        assert_eq!(runs(&client).await.len(), if tokens < 1000 { 2 } else { 1 });
        assert!(all_approvals(&client).await.is_empty());
        let now = d.clock.now_ms();
        assert_eq!(
            d.store()
                .read(move |c| reports::started_today(c, now))
                .await
                .unwrap(),
            u32::from(tokens < 1000)
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn factory_daily_tokens_are_rechecked_after_waiting_for_an_ordinary_slot() {
    for tokens in [1000, 999] {
        let mut d = Daemon::start_with([], limited).await;
        d.session_env
            .push(("FORGE_FAKE_HOLD".into(), "unsaved".into()));
        d.restart().await;
        let (client, mut notes) = d.watcher().await;
        let busy = post(&client, "all", "@developer read").await.runs.remove(0);
        held(&d, &busy.id).await;
        make_project(&client, "export", None).await;
        create(&client, "export", "review", None).await;
        move_to(&client, 1, "done").await;
        d.clock.sleep(Duration::from_secs(31));
        let report = queued_report(&client).await;
        assert_eq!(report.status, RunStatus::Queued);
        // A different run consumes the tokens while the report queues.
        // Its persisted accounting is updated before the slot is released.
        used(&d, busy.number, tokens).await;
        let _: serde_json::Value =
            call(&client, method::RUN_CANCEL, json!({"run": busy.number})).await;
        event(&mut notes, "run.cancelled", &format!("run:{}", busy.number)).await;
        if tokens >= 1000 {
            let claimed = eventually("report considered after the slot frees", async || {
                let detail = crate::harness::run_detail(&client, report.number).await;
                (detail.run.status != RunStatus::Queued).then_some(detail.run)
            })
            .await;
            assert_eq!(claimed.status, RunStatus::Cancelled);
        } else {
            held(&d, &report.id).await;
            d.fake.push([FakeTurn::text("The export is complete.")]);
            std::fs::write(d.session_dir(&report.id).join("fake-claude.go"), "").unwrap();
        }
        let ended = report_ended(&client).await;
        assert_eq!(
            ended.status,
            if tokens < 1000 {
                RunStatus::Completed
            } else {
                RunStatus::Cancelled
            }
        );
        assert!(all_approvals(&client).await.is_empty());
        assert_eq!(d.fake.requests().len(), usize::from(tokens < 1000));
        let said = history(&client, "export").await;
        assert_eq!(
            said.iter().filter(|m| m.author == "lead").count(),
            usize::from(tokens < 1000)
        );
        let now = d.clock.now_ms();
        assert_eq!(
            d.store()
                .read(move |c| reports::started_today(c, now))
                .await
                .unwrap(),
            u32::from(tokens < 1000)
        );
        consumed(&d).await;
    }
}
