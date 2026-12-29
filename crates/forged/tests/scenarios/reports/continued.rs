//! Ended asks are not consumed card outcomes, and more work makes earlier
//! prose stale even if the card never left its open board column.

use super::*;
use crate::harness::{not_done, run_detail};

#[tokio::test(flavor = "multi_thread")]
async fn not_yet_invalidates_queued_and_running_reports_and_new_completion_can_report() {
    for during in [true, false] {
        let mut d = Daemon::start([]).await;
        d.session_env
            .push(("FORGE_FAKE_HOLD".into(), "unsaved".into()));
        d.restart().await;
        let (client, mut notes) = d.watcher().await;
        create(&client, MAIN, "ready", Some("developer")).await;
        let first = runs(&client).await.remove(0);
        held(&d, &first.id).await;
        d.fake
            .push_for("Developer", [FakeTurn::text("Old work built.")]);
        std::fs::write(d.session_dir(&first.id).join("fake-claude.go"), "").unwrap();
        let done = next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
        let old = if during {
            d.clock.sleep(Duration::from_secs(31));
            let old = queued_report(&client).await;
            held(&d, &old.id).await;
            Some(old)
        } else {
            None
        };
        not_done(&client, done.id, "A header is still missing")
            .await
            .unwrap();
        let successor = runs(&client)
            .await
            .into_iter()
            .find(|r| r.card == Some(1) && r.number != first.number)
            .unwrap();
        held(&d, &successor.id).await;
        let old = if let Some(old) = old {
            d.fake
                .push_for("Lead", [FakeTurn::text("Old work is complete.")]);
            std::fs::write(d.session_dir(&old.id).join("fake-claude.go"), "").unwrap();
            event(&mut notes, "run.completed", &format!("run:{}", old.number)).await;
            old
        } else {
            d.clock.sleep(Duration::from_secs(31));
            let old = report_ended(&client).await;
            assert_eq!(old.status, RunStatus::Cancelled);
            old
        };
        assert!(
            history(&client, "all")
                .await
                .iter()
                .all(|m| m.text != "Old work is complete.")
        );
        d.fake
            .push_for("Developer", [FakeTurn::text("New work built.")]);
        std::fs::write(d.session_dir(&successor.id).join("fake-claude.go"), "").unwrap();
        next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
        d.clock.sleep(Duration::from_secs(31));
        let next = eventually("new-generation report", async || {
            runs(&client)
                .await
                .into_iter()
                .find(|r| r.mode == "roll_call" && r.number > old.number)
        })
        .await;
        held(&d, &next.id).await;
        d.fake.push_for(
            "Lead",
            [FakeTurn::text("The header is built; review remains.")],
        );
        std::fs::write(d.session_dir(&next.id).join("fake-claude.go"), "").unwrap();
        event(&mut notes, "run.completed", &format!("run:{}", next.number)).await;
        let said = history(&client, "all").await;
        assert_eq!(
            said.iter()
                .filter(|m| m.text == "The header is built; review remains.")
                .count(),
            1
        );
        assert!(asked(&d, d.fake.requests().len() - 1).contains("New work built."));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn automatic_follow_up_invalidates_an_earlier_outcome_before_and_during_reporting() {
    for during in [true, false] {
        let mut d = Daemon::start([]).await;
        d.session_env
            .push(("FORGE_FAKE_HOLD".into(), "unsaved".into()));
        d.restart().await;
        let (client, mut notes) = d.watcher().await;
        create(&client, MAIN, "ready", Some("developer")).await;
        let first = runs(&client).await.remove(0);
        held(&d, &first.id).await;
        let old = if during {
            d.fake
                .push_for("Developer", [FakeTurn::text("Old work built.")]);
            std::fs::write(d.session_dir(&first.id).join("fake-claude.go"), "").unwrap();
            next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
            d.clock.sleep(Duration::from_secs(31));
            let old = queued_report(&client).await;
            held(&d, &old.id).await;
            Some(old)
        } else {
            None
        };
        let busy = if during {
            let posted = post(&client, "#1", "Add a header").await;
            let busy = posted.runs[0].clone();
            held(&d, &busy.id).await;
            busy
        } else {
            first
        };
        let posted = post(&client, "#1", "Also sort by date").await;
        assert!(
            posted.runs.is_empty(),
            "one automatic successor, not concurrent card work"
        );
        d.fake
            .push_for("Developer", [FakeTurn::text("Intermediate work built.")]);
        std::fs::write(d.session_dir(&busy.id).join("fake-claude.go"), "").unwrap();
        event(&mut notes, "run.completed", &format!("run:{}", busy.number)).await;
        let successor = eventually("automatic successor", async || {
            runs(&client)
                .await
                .into_iter()
                .find(|r| r.card == Some(1) && r.number > busy.number)
        })
        .await;
        held(&d, &successor.id).await;
        if let Some(old) = old {
            d.fake
                .push_for("Lead", [FakeTurn::text("Old work is complete.")]);
            std::fs::write(d.session_dir(&old.id).join("fake-claude.go"), "").unwrap();
            event(&mut notes, "run.completed", &format!("run:{}", old.number)).await;
            assert_eq!(
                run_detail(&client, old.number).await.run.status,
                RunStatus::Completed
            );
        } else {
            d.clock.sleep(Duration::from_secs(31));
            assert_eq!(report_ended(&client).await.status, RunStatus::Cancelled);
        }
        assert!(
            history(&client, "all")
                .await
                .iter()
                .all(|m| m.text != "Old work is complete.")
        );
        assert!(
            all_approvals(&client)
                .await
                .iter()
                .all(|a| a.ask.kind() != ApprovalKind::Mention)
        );
    }
}
