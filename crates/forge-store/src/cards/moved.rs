//! Which cards moved since a moment, on any board.

use super::{Card, get, place_in};
use crate::Result;
use forge_core::board::columns::Place;
use rusqlite::Connection;

/// A card that moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// As it is now.
    pub card: Card,
    /// Where its last move took it from; `None` if that doesn't read.
    pub from: Option<Place>,
    pub at_ms: i64,
}

/// The cards that moved after `since_ms`, each once, by its last move, the
/// one that moved last first.
pub fn moved_since(conn: &Connection, since_ms: i64) -> Result<Vec<Moved>> {
    // SQLite takes the bare columns from the row that has the maximum.
    let mut st = conn.prepare_cached(
        "SELECT ts, data, MAX(seq) AS last FROM events
         WHERE kind = 'card.moved' AND ts > ?1 GROUP BY subject ORDER BY last DESC",
    )?;
    let mut rows = st.query([since_ms])?;
    let mut moved = Vec::new();
    while let Some(row) = rows.next()? {
        let data: serde_json::Value = crate::json(row, 1)?;
        let number = data["number"].as_i64().unwrap_or_default();
        if let Some(card) = get(conn, number)? {
            moved.push(Moved {
                card,
                from: place_in(&data, "from"),
                at_ms: row.get(0)?,
            });
        }
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::{By, NewCard, create, move_to};
    use crate::testing::store;
    use forge_core::board::{Column, Priority, Who};

    #[tokio::test]
    async fn a_card_that_moved_is_told_once_by_its_last_move() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| {
                for title in ["One", "Two", "Three"] {
                    let new = NewCard {
                        project: None,
                        column: Column::Backlog,
                        column_id: None,
                        title,
                        description: "",
                        priority: Priority::Normal,
                        labels: &[],
                        assignee: None,
                        due: None,
                        blocked_by: &[],
                        run: None,
                    };
                    create(tx, &new, &Who::You)?;
                }
                Ok(())
            })
            .await
            .unwrap();
        for (at, number, version, to) in [
            (2, 3, 1, Column::Done),
            (3, 1, 1, Column::InProgress),
            (4, 2, 1, Column::InProgress),
            (5, 1, 2, Column::Review),
        ] {
            store
                .write(at, move |tx| move_to(tx, number, version, to, By::You))
                .await
                .unwrap();
        }
        let moved = store.read(|c| moved_since(c, 2)).await.unwrap();
        let told: Vec<_> = moved
            .iter()
            .map(|m| (m.card.number, m.from.clone(), m.card.column, m.at_ms))
            .collect();
        assert_eq!(
            told,
            [
                (1, Some(Column::InProgress.into()), Column::Review, 5),
                (2, Some(Column::Backlog.into()), Column::InProgress, 4),
            ],
            "not one that moved before"
        );
    }
}
