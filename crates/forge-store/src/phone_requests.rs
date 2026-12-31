//! What paired phones wrote (docs/spec-relay.md §5.5; `phone_requests`):
//! each request once, by the id its phone gave it, so that one sent again
//! after a lost connection does nothing twice.
//!
//! A row is there before the write is done and gets its result after. One
//! without a result is being done, or was when forged stopped or failed at
//! it: which of them is for whoever keeps the writes apart to know.

use crate::{Result, Tx};
use rusqlite::{OptionalExtension, params};

/// How long a request is known: longer than a phone tries one again.
const KEPT_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// A phone's request, by the id the phone gave it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RequestKey {
    pub phone: u32,
    pub request_id: String,
}

/// What's known of a request that comes in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    /// Nothing until now: it's kept as begun, to be done.
    New,
    /// It was done, with this result, as JSON.
    Done(String),
    /// It was begun and has no result.
    Unfinished,
    /// Its id is another request's.
    Another,
}

/// Begin the request `key` that asks for what `digest` is of, unless it's
/// known already.
pub fn begin(tx: &mut Tx<'_>, key: &RequestKey, digest: &str) -> Result<Known> {
    let known: Option<(String, Option<String>)> = tx
        .conn()
        .query_row(
            "SELECT digest, result_json FROM phone_requests WHERE phone = ?1 AND request_id = ?2",
            params![key.phone, key.request_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((asked, result)) = known {
        return Ok(match result {
            _ if asked != digest => Known::Another,
            Some(result) => Known::Done(result),
            None => Known::Unfinished,
        });
    }
    tx.conn().execute(
        "INSERT INTO phone_requests (phone, request_id, digest, created_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![key.phone, key.request_id, digest, tx.now_ms()],
    )?;
    Ok(Known::New)
}

/// Keep the `result` of a request that was done, as JSON.
pub fn done(tx: &mut Tx<'_>, key: &RequestKey, result: &str) -> Result<()> {
    tx.conn().execute(
        "UPDATE phone_requests SET result_json = ?3 WHERE phone = ?1 AND request_id = ?2",
        params![key.phone, key.request_id, result],
    )?;
    Ok(())
}

/// Forget a request that was refused: sent again, it's looked at anew.
pub fn refused(tx: &mut Tx<'_>, key: &RequestKey) -> Result<()> {
    tx.conn().execute(
        "DELETE FROM phone_requests WHERE phone = ?1 AND request_id = ?2",
        params![key.phone, key.request_id],
    )?;
    Ok(())
}

/// Let the requests go that came [`KEPT_MS`] ago or longer. How many went.
pub fn purge(tx: &mut Tx<'_>) -> Result<usize> {
    Ok(tx.conn().execute(
        "DELETE FROM phone_requests WHERE created_at <= ?1",
        [tx.now_ms() - KEPT_MS],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    fn key(phone: u32, request_id: &str) -> RequestKey {
        RequestKey {
            phone,
            request_id: request_id.into(),
        }
    }

    #[tokio::test]
    async fn a_request_is_begun_once_and_keeps_its_result() {
        let (_dir, store) = store().await;
        let (seen, _) = store
            .write(1, |tx| {
                let a = key(1, "a");
                let mut seen = vec![begin(tx, &a, "x")?, begin(tx, &a, "x")?];
                done(tx, &a, "{}")?;
                seen.extend([begin(tx, &a, "x")?, begin(tx, &a, "y")?]);
                // Another phone's id is its own.
                seen.push(begin(tx, &key(2, "a"), "y")?);
                Ok(seen)
            })
            .await
            .unwrap();
        assert_eq!(
            seen,
            [
                Known::New,
                Known::Unfinished,
                Known::Done("{}".into()),
                Known::Another,
                Known::New,
            ]
        );
    }

    #[tokio::test]
    async fn a_refused_request_is_looked_at_anew() {
        let (_dir, store) = store().await;
        let (again, _) = store
            .write(1, |tx| {
                let a = key(1, "a");
                begin(tx, &a, "x")?;
                refused(tx, &a)?;
                begin(tx, &a, "y")
            })
            .await
            .unwrap();
        assert_eq!(again, Known::New);
    }

    #[tokio::test]
    async fn requests_are_known_for_seven_days() {
        let (_dir, store) = store().await;
        let began = store.write(10, |tx| begin(tx, &key(1, "a"), "x"));
        began.await.unwrap();
        for (now, went) in [(9 + KEPT_MS, 0), (10 + KEPT_MS, 1)] {
            assert_eq!(store.write(now, purge).await.unwrap().0, went, "at {now}");
        }
    }
}
