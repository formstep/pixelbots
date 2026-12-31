//! A report belongs to one uninterrupted lead identity, not merely to
//! whichever bot happens to be lead again when old prose finishes.

use super::*;
use crate::harness::reload;

#[tokio::test(flavor = "multi_thread")]
async fn changing_leads_away_and_back_permanently_revokes_held_report_prose() {
    let mut d = Daemon::reporting([], |_| {}).await;
    d.session_env
        .push(("FORGE_FAKE_HOLD".into(), "unsaved".into()));
    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    make_project(&client, "export", None).await;
    create(&client, "export", "review", None).await;
    move_to(&client, 1, "done").await;
    d.clock.sleep(Duration::from_secs(31));
    let old = queued_report(&client).await;
    held(&d, &old.id).await;
    let path = d.factory_path().join("forge.toml");
    let prior = std::fs::read_to_string(&path).unwrap();
    for text in [
        prior.replace("default_bot = \"lead\"", "default_bot = \"developer\""),
        prior,
    ] {
        std::fs::write(&path, text).unwrap();
        reload(&client).await;
        let trust = next_ask_of(&client, &mut notes, ApprovalKind::Trust).await;
        resolve(&client, trust.id, GrantScope::Once, None)
            .await
            .unwrap();
    }
    d.fake.push([FakeTurn::text("Old export complete.")]);
    std::fs::write(d.session_dir(&old.id).join("fake-claude.go"), "").unwrap();
    event(&mut notes, "run.completed", &format!("run:{}", old.number)).await;
    assert!(
        history(&client, "export")
            .await
            .iter()
            .all(|m| m.author != "lead")
    );
    // A new completion under the restored lead is eligible, not a retry.
    create(&client, "export", "review", None).await;
    move_to(&client, 2, "done").await;
    d.clock.sleep(Duration::from_secs(31));
    let next = eventually("report for distinct new work", async || {
        runs(&client)
            .await
            .into_iter()
            .find(|r| r.mode == "roll_call" && r.number > old.number)
    })
    .await;
    held(&d, &next.id).await;
    d.fake
        .push([FakeTurn::text("New export complete; checks remain.")]);
    std::fs::write(d.session_dir(&next.id).join("fake-claude.go"), "").unwrap();
    event(&mut notes, "run.completed", &format!("run:{}", next.number)).await;
    assert_eq!(
        history(&client, "export")
            .await
            .iter()
            .filter(|m| m.author == "lead")
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["New export complete; checks remain."]
    );
    assert!(
        all_approvals(&client)
            .await
            .iter()
            .all(|a| a.status != forge_proto::ApprovalStatus::Pending)
    );
}
