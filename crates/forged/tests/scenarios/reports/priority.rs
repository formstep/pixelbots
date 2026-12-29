//! Wrap-up priority is decided when the ordinary slot is claimed, not
//! frozen when an earlier factory batch entered the line.

use super::*;

async fn prepared(allowance: u32) -> (Daemon, u64) {
    let mut d = Daemon::start_with(
        [
            FakeTurn::text("Export built."),
            FakeTurn::text("Small fix built."),
        ],
        |f| {
            let text = forge_testkit::FORGE_TOML
                .replace("[chat]", &format!("[chat]\nreports_per_day = {allowance}"));
            forge_testkit::write(
                f,
                "forge.toml",
                &format!("{text}\n[budgets]\nmax_concurrent_runs = 1\n"),
            );
        },
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    make_project(&client, "export", None).await;
    create(&client, "export", "ready", Some("developer")).await;
    let last = next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    create(&client, MAIN, "ready", Some("developer")).await;
    next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    d.session_env
        .push(("FORGE_FAKE_HOLD".into(), "unsaved".into()));
    d.restart().await;
    (d, last.id)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_due_wrap_up_overtakes_a_queued_factory_report_even_with_one_start_left() {
    for allowance in [1, 2] {
        let (d, last) = prepared(allowance).await;
        let (client, mut notes) = d.watcher().await;
        let busy = post(&client, "all", "@developer read").await.runs.remove(0);
        held(&d, &busy.id).await;
        d.clock.sleep(Duration::from_secs(31));
        let queued = queued_report(&client).await;
        assert_eq!(
            (queued.channel.as_str(), queued.status),
            ("all", RunStatus::Queued)
        );
        resolve(&client, last, GrantScope::Once, None)
            .await
            .unwrap();
        d.clock.sleep(Duration::from_secs(31));
        let _: serde_json::Value =
            call(&client, method::RUN_CANCEL, json!({"run": busy.number})).await;
        let next = eventually("the wrap-up takes the next ordinary start", async || {
            runs(&client)
                .await
                .into_iter()
                .find(|r| r.mode == "roll_call" && r.number > queued.number)
        })
        .await;
        assert_eq!(next.channel, "export");
        held(&d, &next.id).await;
        assert_eq!(
            crate::harness::run_detail(&client, queued.number)
                .await
                .run
                .status,
            RunStatus::Cancelled
        );
        let now = d.clock.now_ms();
        assert_eq!(
            d.store()
                .read(move |c| reports::started_today(c, now))
                .await
                .unwrap(),
            1
        );
        d.fake.push([FakeTurn::text("The export is complete.")]);
        std::fs::write(d.session_dir(&next.id).join("fake-claude.go"), "").unwrap();
        event(&mut notes, "run.completed", &format!("run:{}", next.number)).await;
        if allowance == 2 {
            let factory = eventually("the unrelated card still reports", async || {
                runs(&client)
                    .await
                    .into_iter()
                    .find(|r| r.mode == "roll_call" && r.number > next.number)
            })
            .await;
            assert_eq!(factory.channel, "all");
            held(&d, &factory.id).await;
            d.fake.push([FakeTurn::text("The small fix is ready.")]);
            std::fs::write(d.session_dir(&factory.id).join("fake-claude.go"), "").unwrap();
            event(
                &mut notes,
                "run.completed",
                &format!("run:{}", factory.number),
            )
            .await;
            let prompt = asked(&d, d.fake.requests().len() - 1);
            assert!(prompt.contains("Small fix built."));
            assert!(!prompt.contains("Export built."));
        } else {
            eventually("the daily bound consumes the unrelated batch", async || {
                d.store()
                    .read(|c| reports::ready(c, i64::MAX))
                    .await
                    .unwrap()
                    .is_empty()
                    .then_some(())
            })
            .await;
        }
        assert_eq!(
            history(&client, "export")
                .await
                .iter()
                .filter(|m| m.author == "lead")
                .map(|m| m.text.as_str())
                .collect::<Vec<_>>(),
            ["The export is complete."]
        );
        assert_eq!(
            history(&client, "all")
                .await
                .iter()
                .filter(|m| m.author == "lead")
                .count(),
            usize::from(allowance == 2)
        );
    }
}
