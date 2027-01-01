//! Project pages through both result.list projections, including refusals.

use super::*;
use crate::testing::{FACTORY, card, forged_with_factory, new_run, project};
use forge_core::board::Column;
use forge_core::run::RunStatus;
use forge_proto::{ResultPage, code};
use forge_store::runs::StartedBy;
use forge_store::{Tx, cards, runs};
use serde_json::json;

fn show(tx: &mut Tx<'_>, i: usize, name: &str) -> forge_store::Result<i64> {
    let card = card(tx)?;
    tx.conn().execute(
        "UPDATE cards SET project = ?1 WHERE number = ?2",
        (name, card.number),
    )?;
    let id = format!("result-{i}");
    let run = new_run(&id, "developer", "all");
    let run = runs::insert(
        tx,
        runs::NewRun {
            started_by: StartedBy::Card {
                number: card.number,
                message: None,
                by: None,
            },
            ..run
        },
    )?;
    runs::set_status(tx, &run.id, RunStatus::Running, None, None)?;
    runs::set_status(tx, &run.id, RunStatus::Completed, None, None)?;
    results::show(
        tx,
        &results::NewResult {
            run_id: run.id,
            words: "Finished".into(),
            tried: vec![],
            before: None,
            after: None,
        },
    )?;
    cards::move_to(tx, card.number, card.version, Column::Done, cards::By::You)?;
    Ok(card.number)
}

#[tokio::test]
async fn both_clients_page_a_project_older_than_the_factory_window_with_exact_totals() {
    let (_home, daemon, host) = forged_with_factory().await;
    host.write(7, |tx| {
        project(tx, "other")?;
        for i in 0..410 {
            show(tx, i, if i < 205 { FACTORY } else { "other" })?;
        }
        Ok(())
    })
    .await
    .unwrap();
    for by in [Caller::Mac, Caller::Phone(1)] {
        let legacy = list(&daemon, json!({"factory":FACTORY,"limit":u32::MAX}), by)
            .await
            .unwrap();
        let legacy: Vec<ResultInfo> = serde_json::from_value(legacy).unwrap();
        assert_eq!(legacy.len(), 200);
        assert!(legacy.iter().all(|r| r.project == "other"));
        for limit in [1, 73, 200, u32::MAX] {
            let mut before = None;
            let mut cards = Vec::new();
            loop {
                let page = list(
                    &daemon,
                    json!({"factory":FACTORY,"project":FACTORY,"limit":limit,"before":before}),
                    by,
                )
                .await
                .unwrap();
                let page: ResultPage = serde_json::from_value(page).unwrap();
                assert_eq!(page.total, 205);
                assert!(page.results.len() <= limit.min(200) as usize);
                assert!(page.results.iter().all(|r| r.project == FACTORY));
                cards.extend(page.results.iter().map(|r| r.card));
                before = page.next;
                if before.is_none() {
                    break;
                }
                assert!(cards.len() <= 205, "cursor must advance");
            }
            assert_eq!(cards, (1..=205).rev().collect::<Vec<_>>());
        }
        let zero = list(
            &daemon,
            json!({"factory":FACTORY,"project":FACTORY,"limit":0}),
            by,
        )
        .await
        .unwrap();
        assert_eq!(zero, json!({"results":[],"total":205,"next":null}));
        let end = list(
            &daemon,
            json!({"factory":FACTORY,"project":FACTORY,"before":{"at_ms":7,"card":1}}),
            by,
        )
        .await
        .unwrap();
        assert_eq!(end, json!({"results":[],"total":205,"next":null}));
    }
}

#[tokio::test]
async fn pages_keep_the_phone_visibility_rules_in_both_results_and_totals() {
    use forge_core::approval::{AfterDone, DoneAsk};
    let (_home, daemon, host) = forged_with_factory().await;
    host.write(7, |tx| {
        for i in 0..5 {
            show(tx, i, FACTORY)?;
        }
        tx.conn()
            .execute("UPDATE runs SET status = 'running' WHERE card = 5", [])?;
        tx.conn().execute(
            "UPDATE cards SET column_key = 'in_progress' WHERE number = 4",
            [],
        )?;
        forge_store::approvals::ask_done(
            tx,
            DoneAsk {
                card: 3,
                version: 2,
                title: "Work".into(),
                workflow: None,
                said: None,
                tainted: false,
                edited: vec![],
                branch: None,
                after: AfterDone::default(),
                changed: None,
                agreed: None,
                missed: None,
            },
            None,
        )?;
        Ok(())
    })
    .await
    .unwrap();
    for (by, total, expected) in [
        (Caller::Mac, 5, vec![5, 4, 3, 2, 1]),
        (Caller::Phone(1), 2, vec![2, 1]),
    ] {
        let mut found = Vec::new();
        let mut before = None;
        loop {
            let page = list(
                &daemon,
                json!({"factory":FACTORY,"project":FACTORY,"limit":1,"before":before}),
                by,
            )
            .await
            .unwrap();
            let page: ResultPage = serde_json::from_value(page).unwrap();
            assert_eq!(page.total, total);
            found.extend(page.results.iter().map(|r| r.card));
            before = page.next;
            if before.is_none() {
                break;
            }
            assert!(found.len() <= 5);
        }
        assert_eq!(found, expected);
    }
}

#[tokio::test]
async fn invalid_pages_are_refused_and_a_phone_still_needs_an_explicit_factory() {
    let (_home, daemon, _host) = forged_with_factory().await;
    for by in [Caller::Mac, Caller::Phone(1)] {
        for bad in [
            json!({"before":{"at_ms":7,"card":1}}),
            json!({"project":FACTORY,"before":{"at_ms":7,"card":0}}),
            json!({"project":FACTORY,"before":{"at_ms":7,"card":u64::MAX}}),
            json!({"project":"../secret"}),
            json!({"project":FACTORY,"offset":200}),
            json!({"project":FACTORY,"done_at_ms":11}),
            json!({"project":FACTORY,"path":".env"}),
            json!({"project":FACTORY,"before":{"at_ms":7}}),
            json!({"project":FACTORY,"limit":-1}),
        ] {
            let mut bad = bad;
            bad["factory"] = json!(FACTORY);
            let no = list(&daemon, bad.clone(), by).await.unwrap_err();
            assert_eq!(no.into_rpc().code, code::INVALID_PARAMS, "{bad}");
        }
        for missing in [
            json!({"factory":FACTORY,"project":"missing"}),
            json!({"factory":"missing","project":FACTORY}),
        ] {
            assert_eq!(
                list(&daemon, missing, by)
                    .await
                    .unwrap_err()
                    .into_rpc()
                    .code,
                code::NOT_FOUND
            );
        }
        let empty = list(&daemon, json!({"factory":FACTORY,"project":FACTORY}), by)
            .await
            .unwrap();
        assert_eq!(empty, json!({"results":[],"total":0,"next":null}));
    }
    for factory in [None, Some(Value::Null)] {
        let mut bad = json!({"project":FACTORY,"before":{"at_ms":7,"card":1}});
        if let Some(factory) = factory {
            bad["factory"] = factory;
        }
        assert_eq!(
            list(&daemon, bad, Caller::Phone(1))
                .await
                .unwrap_err()
                .into_rpc()
                .code,
            code::INVALID_PARAMS
        );
    }
}

#[tokio::test]
async fn acceptance_reaches_both_existing_lists_but_previews_stay_local() {
    let (_home, daemon, host) = forged_with_factory().await;
    host.write(7, |tx| {
        show(tx, 0, FACTORY)?;
        show(tx, 1, FACTORY)?;
        let card = cards::get(tx.conn(), 2)?.unwrap();
        cards::move_to(tx, 2, card.version, Column::InProgress, cards::By::You)?;
        Ok(())
    })
    .await
    .unwrap();
    host.write(11, |tx| {
        let card = cards::get(tx.conn(), 1)?.unwrap();
        let card = cards::move_to(tx, 1, card.version, Column::InProgress, cards::By::You)?;
        cards::move_to(tx, 1, card.version, Column::Done, cards::By::You)?;
        Ok(())
    })
    .await
    .unwrap();
    for by in [Caller::Mac, Caller::Phone(1)] {
        for project in [None, Some(FACTORY)] {
            let mut p = json!({"factory":FACTORY});
            if let Some(project) = project {
                p["project"] = json!(project);
            }
            let reply = list(&daemon, p, by).await.unwrap();
            let rows = if project.is_some() {
                &reply["results"]
            } else {
                &reply
            };
            let finished = rows
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["card"] == 1)
                .unwrap();
            assert_eq!(finished["at_ms"], 7);
            assert_eq!(finished["done_at_ms"], 11);
            let preview = rows.as_array().unwrap().iter().find(|r| r["card"] == 2);
            match by {
                Caller::Mac => assert!(preview.unwrap().get("done_at_ms").is_none()),
                Caller::Phone(_) => assert!(preview.is_none()),
            }
        }
    }
}

#[tokio::test]
async fn replacing_or_removing_a_cursor_result_does_not_shift_the_next_page() {
    let (_home, daemon, host) = forged_with_factory().await;
    host.write(7, |tx| {
        for i in 0..3 {
            show(tx, i, FACTORY)?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let p = json!({"factory":FACTORY,"project":FACTORY,"limit":1});
    let first: ResultPage =
        serde_json::from_value(list(&daemon, p, Caller::Mac).await.unwrap()).unwrap();
    assert_eq!(first.results[0].card, 3);
    host.write(8, |tx| {
        results::show(
            tx,
            &results::NewResult {
                run_id: "result-2".into(),
                words: "Replaced".into(),
                tried: vec![],
                before: None,
                after: None,
            },
        )?;
        show(tx, 3, FACTORY)?;
        Ok(())
    })
    .await
    .unwrap();
    let p = json!({"factory":FACTORY,"project":FACTORY,"before":first.next});
    let next: ResultPage =
        serde_json::from_value(list(&daemon, p.clone(), Caller::Mac).await.unwrap()).unwrap();
    assert_eq!(next.total, 4);
    assert_eq!(
        next.results.iter().map(|r| r.card).collect::<Vec<_>>(),
        [2, 1]
    );
    host.write(9, |tx| {
        tx.conn()
            .execute("DELETE FROM results WHERE card = 3", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let next: ResultPage =
        serde_json::from_value(list(&daemon, p, Caller::Mac).await.unwrap()).unwrap();
    assert_eq!(next.total, 3);
    assert_eq!(
        next.results.iter().map(|r| r.card).collect::<Vec<_>>(),
        [2, 1]
    );
}
