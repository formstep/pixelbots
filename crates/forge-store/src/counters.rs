//! Human-readable numbers: run #152, card #61, INC-7 (spec §15.1).

use crate::{Result, Tx};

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
    }
}
