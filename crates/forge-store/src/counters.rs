//! Human-readable numbers: run #152, card #61, INC-7 (spec §15.1).

use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension};

/// The next number of the counter `name`, starting at 1.
pub fn next(tx: &mut Tx<'_>, name: &str) -> Result<i64> {
    Ok(tx.conn().query_row(
        "INSERT INTO counters (name, value) VALUES (?1, 1)
         ON CONFLICT(name) DO UPDATE SET value = value + 1
         RETURNING value",
        [name],
        |r| r.get(0),
    )?)
}

/// The last number the counter `name` gave; 0 if it gave none.
pub fn last(conn: &Connection, name: &str) -> Result<i64> {
    let value = conn
        .query_row("SELECT value FROM counters WHERE name = ?1", [name], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(value.unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    #[tokio::test]
    async fn counters_are_independent() {
        let (_dir, store) = store().await;
        let (numbers, _) = store
            .write(1, |tx| {
                Ok([next(tx, "card")?, next(tx, "card")?, next(tx, "incident")?])
            })
            .await
            .unwrap();
        assert_eq!(numbers, [1, 2, 1]);
        for (name, given) in [("card", 2), ("incident", 1), ("run", 0)] {
            let last = store.read(move |c| last(c, name)).await.unwrap();
            assert_eq!(last, given, "{name}");
        }
    }
}
