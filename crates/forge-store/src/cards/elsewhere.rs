//! A card moved to another project's board (spec §10.1).
//!
//! It stays in a column that acts the same, so it starts nothing and says
//! nothing of whether it's done. One in Ready never goes: it would start in
//! a folder you didn't put it there for. What it waits for, and what waits
//! for it, is on its own board, so neither is left behind.

use super::{By, COLUMNS, Card, current, end_of, found, from_row, held, subject};
use crate::{Result, StoreError, Tx, projects};
use forge_core::Slug;
use forge_core::board::Column;
use forge_core::board::columns::ColumnId;
use rusqlite::{Connection, params};
use serde_json::json;

/// Why `card` can't leave its board now, if it can't.
pub fn stays(conn: &Connection, card: &Card) -> Result<Option<String>> {
    let number = card.number;
    if card.column == Column::Ready {
        return Ok(Some(format!(
            "card #{number} is in Ready: only the person says where a card there starts"
        )));
    }
    if let Some(other) = card.blocked_by.first() {
        return Ok(Some(format!(
            "card #{number} waits for #{other}, which is on the same board"
        )));
    }
    let mut stmt = conn.prepare(&format!("SELECT {COLUMNS} FROM cards WHERE project = ?1"))?;
    let there = stmt.query_map([&card.project], from_row)?;
    for other in there {
        let other = other?;
        if other.blocked_by.contains(&number) {
            return Ok(Some(format!(
                "card #{} on the same board waits for #{number}",
                other.number
            )));
        }
    }
    Ok(None)
}

/// Move a card to the board of `project`, to the end of what acts there as
/// its column does (`own` is that column's id, if the board names its own),
/// if it's still at `version`.
pub fn move_to_project(
    tx: &mut Tx<'_>,
    (number, version): (i64, i64),
    project: &Slug,
    own: Option<&ColumnId>,
    by: By<'_>,
) -> Result<Card> {
    let card = current(tx.conn(), number, version)?;
    if card.project == project.as_str() {
        return Ok(card);
    }
    if let Some(why) = stays(tx.conn(), &card)? {
        return Err(StoreError::Conflict(why));
    }
    projects::must_exist(tx.conn(), project.as_str())?;
    let rank = end_of(tx.conn(), project.as_str(), card.column)?;
    tx.conn().execute(
        "UPDATE cards SET project = ?2, column_id = ?3, rank = ?4, version = version + 1,
             updated_at = ?5
         WHERE number = ?1",
        params![
            number,
            project.as_str(),
            own.map(ColumnId::as_str),
            rank,
            tx.now_ms()
        ],
    )?;
    let data = json!({
        "number": number,
        "changed": ["project"],
        "from_project": card.project,
        "to_project": project,
    });
    tx.event("card.changed", &subject(number), by.event(data))?;
    held::let_go(tx, number)?;
    found(tx.conn(), number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::{bot, by_bot, make, new, store_with};
    use crate::cards::{NewCard, authors, create, get};
    use crate::testing::{insert_run, store};
    use forge_core::board::Who;

    fn pairing() -> Slug {
        Slug::new("pairing").expect("a name")
    }

    #[tokio::test]
    async fn a_card_goes_to_another_board_and_stays_as_far_as_it_was() {
        let (_dir, store) = store_with(&["pairing"]).await;
        let (cards, events) = store
            .write(1, |tx| {
                insert_run(tx, "r")?;
                let mut cards = Vec::new();
                for column in [Column::Backlog, Column::Review, Column::Done] {
                    let number = make(tx, "Scan the code", column)?;
                    let moved = |by: By<'_>| move_to_project(tx, (number, 1), &pairing(), None, by);
                    cards.push((column, by_bot("lead", moved)?));
                    let writer = authors(tx.conn(), number)?;
                    assert_eq!(writer.title, Who::You, "whose words it has stays");
                }
                Ok(cards)
            })
            .await
            .expect("moved");
        for (column, card) in cards {
            assert_eq!((card.project.as_str(), card.column), ("pairing", column));
            assert_eq!(card.version, 2);
        }
        let last = &events.last().expect("an event");
        assert_eq!(last.kind, "card.changed");
        assert_eq!(
            last.data,
            json!({ "number": 3, "changed": ["project"], "from_project": "shop",
                "to_project": "pairing", "by": "bot:lead", "run": "r" })
        );
    }

    /// It was deleted after the bot looked.
    #[tokio::test]
    async fn no_card_is_made_in_or_goes_to_a_project_thats_gone() {
        let (_dir, store) = store().await;
        let tried = store.write(1, |tx| {
            insert_run(tx, "r")?;
            let number = make(tx, "Scan the code", Column::Backlog)?;
            let there = NewCard {
                project: "pairing",
                ..new("Scan it there", Column::Backlog, None)
            };
            let moved = |by: By<'_>| move_to_project(tx, (number, 1), &pairing(), None, by);
            let moved = by_bot("lead", moved);
            Ok([moved, create(tx, &there, &Who::You)])
        });
        let (tried, _) = tried.await.expect("tried");
        for refused in tried {
            assert!(
                matches!(&refused, Err(StoreError::NotFound(why)) if why.contains("`pairing`")),
                "{refused:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_card_in_ready_or_tied_to_another_stays_on_its_board() {
        let (_dir, store) = store().await;
        let ((), _) = store
            .write(1, |tx| {
                insert_run(tx, "r")?;
                let dev = bot("developer");
                create(tx, &new("Ready", Column::Ready, Some(&dev)), &Who::You)?;
                let first = make(tx, "First", Column::Backlog)?;
                let then = NewCard {
                    blocked_by: &[first],
                    ..new("Then", Column::Backlog, None)
                };
                create(tx, &then, &Who::You).map(drop)
            })
            .await
            .expect("made");
        for (number, why) in [
            (1, "card #1 is in Ready"),
            (2, "card #3 on the same board waits for #2"),
            (3, "card #3 waits for #2"),
        ] {
            let refused = store.write(2, move |tx| {
                let moved = |by: By<'_>| move_to_project(tx, (number, 1), &pairing(), None, by);
                by_bot("lead", moved).map(drop)
            });
            let refused = refused.await.map(drop);
            assert!(
                matches!(&refused, Err(StoreError::Conflict(w)) if w.starts_with(why)),
                "{why}: {refused:?}"
            );
            let card = store.read(move |c| get(c, number)).await.expect("read");
            assert_eq!(card.expect("it").project, "shop");
        }
    }
}
