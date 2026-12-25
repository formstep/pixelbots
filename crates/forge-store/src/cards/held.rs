//! The cards in Ready that would have started and couldn't, as your checkout
//! was on no branch: a card's copy begins at the one you're on (spec §7.1).
//! Each starts once there is one. Whether there is, is the daemon's to look.
//!
//! A card that moves isn't held any more: whatever moved it says what it
//! starts.

use super::subject;
use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension};
use serde_json::json;

/// Hold `card`, which is in Ready; false if it was already.
pub fn hold(tx: &mut Tx<'_>, card: i64) -> Result<bool> {
    let sql = "INSERT INTO cards_held (card) VALUES (?1) ON CONFLICT DO NOTHING";
    let new = tx.conn().execute(sql, [card])? > 0;
    if new {
        let data = json!({ "number": card, "by": "forge" });
        tx.event("card.held", &subject(card), data)?;
    }
    Ok(new)
}

/// `card` isn't held any more, if it was.
pub fn let_go(tx: &mut Tx<'_>, card: i64) -> Result<()> {
    let sql = "DELETE FROM cards_held WHERE card = ?1";
    tx.conn().execute(sql, [card])?;
    Ok(())
}

/// The cards held, in the order they were made.
pub fn held(conn: &Connection) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached("SELECT card FROM cards_held ORDER BY card")?;
    let cards = stmt.query_map([], |r| r.get(0))?;
    Ok(cards.collect::<rusqlite::Result<_>>()?)
}

pub fn is_held(conn: &Connection, card: i64) -> Result<bool> {
    let sql = "SELECT 1 FROM cards_held WHERE card = ?1";
    let found = conn.query_row(sql, [card], |_| Ok(())).optional()?;
    Ok(found.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::make;
    use crate::cards::{By, move_to};
    use crate::testing::store;
    use forge_core::board::Column;

    #[tokio::test]
    async fn a_card_is_held_until_it_moves() {
        let (_dir, store) = store().await;
        let done = store.write(1, |tx| {
            let card = make(tx, "Export", Column::Ready)?;
            assert!(hold(tx, card)?);
            assert!(!hold(tx, card)?, "it's said once");
            assert_eq!(held(tx.conn())?, [card]);
            move_to(tx, card, 1, Column::Backlog, By::You)?;
            assert!(!is_held(tx.conn(), card)?);
            Ok(())
        });
        done.await.expect("written");
    }
}
