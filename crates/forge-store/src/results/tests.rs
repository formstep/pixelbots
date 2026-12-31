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
