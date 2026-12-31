//! Cards that waited for one that's deleted with its project (ADR 71).
//!
//! A card waits for those of its own board alone, but one from before that
//! was so may wait for another's. It would wait for good. Nor does it start
//! for want of what it waited for: one in Ready goes back to Backlog, and
//! you say again when it starts.

use super::{By, COLUMNS, Card, from_row, moved, subject};
use crate::{Result, Tx, projects};
use forge_core::board::columns::Spot;
use forge_core::board::{Column, Who};
use rusqlite::params;
use serde_json::json;

/// The cards `gone` are about to go: none that stays waits for one of them.
pub(crate) fn wait_no_more(tx: &mut Tx<'_>, gone: &[i64]) -> Result<()> {
    for card in waiting_elsewhere(tx, gone)? {
        let card = if card.column == Column::Ready {
            let all = projects::all(tx.conn())?;
            let backlog = all.columns(&card.project).first(Column::Backlog);
            let to = backlog.map_or(Column::Backlog.into(), Spot::from);
            moved(tx, card, &to, By::Forge)?
        } else {
            card
        };
        let mut left = card.blocked_by.clone();
        left.retain(|other| !gone.contains(other));
        tx.conn().execute(
            "UPDATE cards SET blocked_by = ?2, version = version + 1, updated_at = ?3
             WHERE number = ?1",
            params![card.number, json!(left).to_string(), tx.now_ms()],
        )?;
        let data = json!({
            "number": card.number,
            "changed": ["blocked_by"],
            "assignee": card.assignee.as_ref().map(Who::to_text),
        });
        tx.event("card.changed", &subject(card.number), By::Forge.event(data))?;
    }
    Ok(())
}

/// The cards that wait for one of `gone` and aren't among them.
fn waiting_elsewhere(tx: &Tx<'_>, gone: &[i64]) -> Result<Vec<Card>> {
    let mut stmt = tx.conn().prepare(&format!(
        "SELECT {COLUMNS} FROM cards
         WHERE number NOT IN (SELECT value FROM json_each(?1))
             AND EXISTS (SELECT 1 FROM json_each(cards.blocked_by)
                 WHERE value IN (SELECT value FROM json_each(?1)))
         ORDER BY number"
    ))?;
    let cards = stmt.query_map([json!(gone).to_string()], from_row)?;
    Ok(cards.collect::<rusqlite::Result<_>>()?)
}
