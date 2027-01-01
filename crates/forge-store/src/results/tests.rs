use super::*;
use crate::cards::testing::make;
use crate::testing::{insert_run, store};
use forge_core::board::Column;

fn picture_of(bytes: usize) -> Picture {
    Picture {
        mime_type: "image/png".into(),
        bytes: vec![7; bytes],
    }
}

fn result(run: &str, words: &str) -> NewResult {
    NewResult {
        run_id: run.into(),
        words: words.into(),
        tried: vec![Tried {
            words: "Opens in Excel".into(),
            worked: false,
        }],
        before: None,
        after: Some(picture_of(3)),
    }
}

/// A run `id` that works on a new card; the card's number.
fn on_a_card(tx: &mut Tx<'_>, id: &str) -> Result<i64> {
    let card = make(tx, "Export CSV", Column::InProgress)?;
    insert_run(tx, id)?;
    let works = "UPDATE runs SET card = ?1 WHERE id = ?2";
    tx.conn().execute(works, params![card, id])?;
    Ok(card)
}

/// Acceptance belongs to this result, not an older one or a later card edit.
#[tokio::test]
async fn acceptance_is_the_last_move_to_done_after_this_result() {
    use crate::cards::{self, By};

    let (_dir, store) = store().await;
    let (card, _) = store
        .write(5, |tx| {
            let card = on_a_card(tx, "r")?;
            show(tx, &result("r", "It opens"))?;
            assert_eq!(list(tx.conn(), 1)?[0].done_at_ms, None, "a preview");
            Ok(card)
        })
        .await
        .unwrap();
    for (at, column, accepted) in [
        (10, Column::Done, Some(10)),
        (20, Column::InProgress, None),
        (30, Column::Done, Some(30)),
    ] {
        store
            .write(at, move |tx| {
                let version = cards::get(tx.conn(), card)?.unwrap().version;
                cards::move_to(tx, card, version, column, By::You)?;
                let shown = &list(tx.conn(), 1)?[0];
                assert_eq!(shown.done_at_ms, accepted);
                assert_eq!(shown.at_ms, 5, "paging still uses when the bot showed it");
                Ok(())
            })
            .await
            .unwrap();
    }
    store
        .write(35, move |tx| {
            use forge_core::board::columns::{ColumnId, Spot};

            let current = cards::get(tx.conn(), card)?.unwrap();
            let archived = Spot::new(Column::Done, Some(ColumnId::new("archived").unwrap()));
            cards::move_to(tx, card, current.version, archived, By::You)?;
            assert_eq!(list(tx.conn(), 1)?[0].done_at_ms, Some(30));
            Ok(())
        })
        .await
        .unwrap();
    store
        .write(40, move |tx| {
            let card = cards::get(tx.conn(), card)?.unwrap();
            cards::edit(
                tx,
                card.number,
                card.version,
                &cards::Edit {
                    title: Some("A new title".into()),
                    ..cards::Edit::default()
                },
                By::You,
            )?;
            assert_eq!(list(tx.conn(), 1)?[0].done_at_ms, Some(30));
            // Replace it in Done, then accept again in the very same millisecond:
            // event order, not timestamp equality, decides what came after what.
            show(tx, &result("r", "It also opens in Numbers"))?;
            assert_eq!(list(tx.conn(), 1)?[0].done_at_ms, None);
            let version = cards::get(tx.conn(), card.number)?.unwrap().version;
            let reopened = cards::move_to(tx, card.number, version, Column::InProgress, By::You)?;
            cards::move_to(tx, card.number, reopened.version, Column::Done, By::You)?;
            assert_eq!(list(tx.conn(), 1)?[0].done_at_ms, Some(40));
            show(tx, &result("r", "A replacement after acceptance"))?;
            assert_eq!(list(tx.conn(), 1)?[0].done_at_ms, None);
            Ok(())
        })
        .await
        .unwrap();
}

/// A phone's Results excludes work still waiting for yes; only its current
/// Done ask may preview a result before that yes. Neither surface reads files.
#[tokio::test]
async fn a_phone_reads_only_finished_results_or_a_pending_done_preview() {
    use crate::approvals;
    use forge_core::approval::{AfterDone, DoneAsk};

    let (_dir, store) = store().await;
    store
        .write(5, |tx| {
            let card = on_a_card(tx, "r")?;
            show(tx, &result("r", "It opens"))?;
            assert!(finished_list(tx.conn(), 10)?.is_empty());
            assert_eq!(finished_picture(tx.conn(), card, Side::After)?, None);
            tx.conn()
                .execute("UPDATE runs SET status = 'completed' WHERE id = 'r'", [])?;
            assert!(
                finished_list(tx.conn(), 10)?.is_empty(),
                "it still needs your yes"
            );
            assert_eq!(finished_picture(tx.conn(), card, Side::After)?, None);
            let ask = DoneAsk {
                card,
                version: 1,
                title: "Export CSV".into(),
                workflow: None,
                said: None,
                tainted: false,
                edited: Vec::new(),
                branch: None,
                after: AfterDone::default(),
                changed: None,
                agreed: None,
                missed: None,
            };
            approvals::ask_done(tx, ask.clone(), None)?;
            assert!(finished_list(tx.conn(), 10)?.is_empty());
            assert_eq!(
                finished_picture(tx.conn(), card, Side::After)?,
                Some(picture_of(3))
            );
            assert_eq!(finished_picture(tx.conn(), card, Side::Before)?, None);
            assert_eq!(finished_picture(tx.conn(), card + 1, Side::After)?, None);
            approvals::close_done(tx, card)?;
            assert_eq!(finished_picture(tx.conn(), card, Side::After)?, None);
            tx.conn().execute(
                "UPDATE cards SET column_key = 'done' WHERE number = ?1",
                [card],
            )?;
            assert_eq!(finished_list(tx.conn(), 1)?[0].card, card);
            assert_eq!(
                finished_picture(tx.conn(), card, Side::After)?,
                Some(picture_of(3))
            );
            approvals::ask_done(tx, ask, None)?;
            assert!(
                finished_list(tx.conn(), 1)?.is_empty(),
                "a new yes is still needed"
            );
            assert_eq!(
                finished_picture(tx.conn(), card, Side::After)?,
                Some(picture_of(3))
            );
            // A result just replaced by a still-running run is not finished.
            tx.conn()
                .execute("UPDATE runs SET status = 'running' WHERE id = 'r'", [])?;
            assert!(finished_list(tx.conn(), 10)?.is_empty());
            assert_eq!(finished_picture(tx.conn(), card, Side::After)?, None);
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn newer_unfinished_results_do_not_hide_finished_ones_at_the_limit() {
    let (_dir, store) = store().await;
    store
        .write(5, |tx| {
            let card = on_a_card(tx, "finished")?;
            show(tx, &result("finished", "It opens"))?;
            tx.conn().execute(
                "UPDATE runs SET status = 'completed' WHERE id = 'finished'",
                [],
            )?;
            tx.conn().execute(
                "UPDATE cards SET column_key = 'done' WHERE number = ?1",
                [card],
            )?;
            on_a_card(tx, "newer")?;
            show(tx, &result("newer", "Still being tried"))?;
            assert_eq!(
                finished_list(tx.conn(), 1)?
                    .iter()
                    .map(|r| r.card)
                    .collect::<Vec<_>>(),
                [card]
            );
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_cards_newest_result_takes_the_earlier_ones_place() {
    let (_dir, store) = store().await;
    let (card, events) = store
        .write(5, |tx| {
            let card = on_a_card(tx, "r")?;
            let first = NewResult {
                before: Some(picture_of(2)),
                ..result("r", "It opens")
            };
            assert_eq!(show(tx, &first)?, Some(card));
            assert_eq!(show(tx, &result("r", "It opens in Excel"))?, Some(card));
            Ok(card)
        })
        .await
        .unwrap();
    assert_eq!(events.last().unwrap().kind, "result.shown");
    let (listed, before, after) = store
        .read(move |c| {
            let before = picture(c, card, Side::Before)?;
            Ok((list(c, 10)?, before, picture(c, card, Side::After)?))
        })
        .await
        .unwrap();
    let [shown] = listed.as_slice() else {
        panic!("{listed:?}");
    };
    assert_eq!(shown.words, "It opens in Excel");
    assert_eq!(
        (shown.title.as_str(), shown.bot.as_str()),
        ("Export CSV", "developer")
    );
    assert!(!shown.tried[0].worked);
    assert_eq!((shown.has_before, shown.has_after), (false, true));
    assert_eq!(before, None, "the earlier one's went with it");
    assert_eq!(after, Some(picture_of(3)));
}

#[tokio::test]
async fn a_run_without_a_card_shows_nothing() {
    let (_dir, store) = store().await;
    let (shown, events) = store
        .write(5, |tx| {
            insert_run(tx, "r")?;
            show(tx, &result("r", "It opens"))
        })
        .await
        .unwrap();
    assert_eq!(shown, None);
    assert!(events.iter().all(|e| e.kind != "result.shown"));
    assert_eq!(store.read(|c| list(c, 10)).await.unwrap(), []);
}

#[tokio::test]
async fn a_result_of_a_run_that_read_untrusted_content_is_marked() {
    let (_dir, store) = store().await;
    store
        .write(5, |tx| {
            on_a_card(tx, "r")?;
            runs::taint(tx, "r", "a web page")?;
            show(tx, &result("r", "It opens"))
        })
        .await
        .unwrap();
    assert!(store.read(|c| list(c, 10)).await.unwrap()[0].tainted);
}

/// The oldest go first, and the one just shown stays whatever it takes.
#[tokio::test]
async fn the_oldest_results_go_once_the_pictures_take_too_much() {
    let (_dir, store) = store().await;
    for (at, run) in [(1, "a"), (2, "b"), (3, "c")] {
        store
            .write(at, move |tx| {
                on_a_card(tx, run)?;
                show(tx, &result(run, run))
            })
            .await
            .unwrap();
    }
    let left = async |most: i64| {
        let newest = store
            .write(4, move |tx| {
                let newest = list(tx.conn(), 1)?[0].card;
                make_room(tx.conn(), newest, most)?;
                list(tx.conn(), 10)
            })
            .await
            .unwrap();
        newest.0.into_iter().map(|r| r.words).collect::<Vec<_>>()
    };
    assert_eq!(left(9).await, ["c", "b", "a"], "just enough");
    assert_eq!(left(8).await, ["c", "b"]);
    assert_eq!(left(1).await, ["c"]);
}
