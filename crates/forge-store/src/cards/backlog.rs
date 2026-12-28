//! The board as the backlog picker sees it, in the transaction that claims work.

use super::{COLUMNS, Card, from_row, subject};
use crate::Result;
use forge_core::board::Column;
use rusqlite::{Connection, params};

/// Open cards in board order. A stable priority sort leaves ties in this order.
pub fn for_scheduling(conn: &Connection) -> Result<Vec<Card>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM cards WHERE column_key <> ?1 ORDER BY rank, number"
    ))?;
    let rows = stmt.query_map([Column::Done.as_str()], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A failed, stopped or returned card needs someone's judgment. A bot
/// changing a label, owner, dependency or text must never volunteer a card.
pub fn untouched(conn: &Connection, number: i64) -> Result<bool> {
    let mut stmt = conn.prepare_cached(
        "SELECT NOT EXISTS (SELECT 1 FROM runs WHERE card = ?1)
            AND NOT EXISTS (SELECT 1 FROM workflow_runs WHERE card = ?1)
            AND NOT EXISTS (SELECT 1 FROM events WHERE subject = ?2
                AND +kind IN ('card.changed', 'card.moved')
                AND json_extract(data, '$.by') LIKE 'bot:%')",
    )?;
    Ok(stmt.query_row(params![number, subject(number)], |row| row.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::{
        self, Edit,
        testing::{by_bot, make},
    };
    use crate::testing::store;

    #[tokio::test]
    async fn a_bot_cannot_offer_a_card_by_editing_it_or_returning_it() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| {
                let edited = make(tx, "Edited", Column::Backlog)?;
                let moved = make(tx, "Moved", Column::Review)?;
                let edit = Edit {
                    labels: Some(vec!["develop".into()]),
                    ..Default::default()
                };
                assert!(untouched(tx.conn(), edited)?);
                by_bot("developer", |by| cards::edit(tx, edited, 1, &edit, by))?;
                by_bot("developer", |by| {
                    cards::move_to(tx, moved, 1, Column::Backlog, by)
                })?;
                assert!(!untouched(tx.conn(), edited)?);
                assert!(!untouched(tx.conn(), moved)?);
                Ok(())
            })
            .await
            .unwrap();
    }
}
