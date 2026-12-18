//! The pull requests forged watches for automations (spec §9.1): what it saw of
//! each when it last looked at its repository, and where that look left off.
//!
//! A repository never looked at has no cursor: its first look only writes down
//! what is.

use crate::{Result, Tx, unknown};
use forge_core::github::{PullState, Watched};
use rusqlite::{Connection, OptionalExtension, params};

/// Where a repository's last look left off: GitHub's tag for its first
/// page, and the newest change it saw, as GitHub writes the time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cursor {
    pub etag: Option<String>,
    pub newest: Option<String>,
    /// The newest change the first look saw: a pull request opened before
    /// it was there before Forge watched, whether that look read it or not.
    pub since: Option<String>,
}

/// Where `repo`'s last look left off; `None` if it never was looked at.
pub fn cursor(conn: &Connection, repo: &str) -> Result<Option<Cursor>> {
    Ok(conn
        .query_row(
            "SELECT etag, newest, since FROM watched_repos WHERE repo = ?1",
            [repo],
            |r| {
                Ok(Cursor {
                    etag: r.get(0)?,
                    newest: r.get(1)?,
                    since: r.get(2)?,
                })
            },
        )
        .optional()?)
}

/// What was seen of pull request `number` of `repo`.
pub fn watched(conn: &Connection, repo: &str, number: u64) -> Result<Option<Watched>> {
    let number = i64::try_from(number).map_err(|_too_big| unknown("pull request", "a number"))?;
    let row = conn
        .query_row(
            "SELECT head, state, review, updated FROM watched_pulls
             WHERE repo = ?1 AND number = ?2",
            params![repo, number],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()?;
    row.map(|(head, state, review, updated)| {
        Ok(Watched {
            head,
            state: PullState::parse(&state).ok_or_else(|| unknown("pull state", &state))?,
            review: review.and_then(|r| u64::try_from(r).ok()),
            updated,
        })
    })
    .transpose()
}

/// `repo` was looked at up to `cursor`, and these pull requests are as
/// `pulls` says.
pub fn looked(
    tx: &mut Tx<'_>,
    repo: &str,
    cursor: &Cursor,
    pulls: &[(u64, Watched)],
) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO watched_repos (repo, etag, newest, since) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (repo) DO UPDATE SET etag = ?2, newest = ?3",
        params![repo, cursor.etag, cursor.newest, cursor.since],
    )?;
    let mut st = tx.conn().prepare_cached(
        "INSERT INTO watched_pulls (repo, number, head, state, review, updated)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (repo, number) DO UPDATE SET head = ?3, state = ?4, review = ?5, updated = ?6",
    )?;
    for (number, pull) in pulls {
        let number =
            i64::try_from(*number).map_err(|_too_big| unknown("pull request", "a number"))?;
        let review = pull.review.and_then(|r| i64::try_from(r).ok());
        st.execute(params![
            repo,
            number,
            pull.head,
            pull.state.as_str(),
            review,
            pull.updated
        ])?;
    }
    Ok(())
}

/// Forget every repository's pull requests, so the next look starts anew.
pub fn forget(tx: &mut Tx<'_>) -> Result<()> {
    tx.conn().execute("DELETE FROM watched_pulls", [])?;
    tx.conn().execute("DELETE FROM watched_repos", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    #[tokio::test]
    async fn a_look_is_kept_until_the_next() {
        let (_dir, store) = store().await;
        let shop = |c: &Connection| cursor(c, "acme/shop");
        assert_eq!(store.read(shop).await.unwrap(), None);
        let open = Watched {
            head: "a".repeat(40),
            state: PullState::Open,
            review: None,
            updated: Some("2026-12-18T00:00:00Z".into()),
        };
        let at = Cursor {
            etag: Some("\"v1\"".into()),
            newest: Some("2026-12-18T00:00:00Z".into()),
            since: Some("2026-12-18T00:00:00Z".into()),
        };
        let (pulls, first) = (vec![(7, open.clone())], at.clone());
        store
            .write(1, move |tx| looked(tx, "acme/shop", &first, &pulls))
            .await
            .unwrap();
        assert_eq!(store.read(shop).await.unwrap(), Some(at));
        let seven = store.read(|c| watched(c, "acme/shop", 7)).await.unwrap();
        assert_eq!(seven, Some(open.clone()));

        let merged = Watched {
            state: PullState::Merged,
            review: Some(3),
            ..open
        };
        let pulls = vec![(7, merged.clone())];
        store
            .write(2, move |tx| {
                looked(tx, "acme/shop", &Cursor::default(), &pulls)
            })
            .await
            .unwrap();
        let since = store.read(shop).await.unwrap().and_then(|c| c.since);
        assert_eq!(
            since.as_deref(),
            Some("2026-12-18T00:00:00Z"),
            "the first look's"
        );
        let seven = store.read(|c| watched(c, "acme/shop", 7)).await.unwrap();
        assert_eq!(seven, Some(merged));
        let other = store.read(|c| watched(c, "acme/other", 7)).await.unwrap();
        assert_eq!(other, None);

        store.write(3, forget).await.unwrap();
        assert_eq!(store.read(shop).await.unwrap(), None);
        let seven = store.read(|c| watched(c, "acme/shop", 7)).await.unwrap();
        assert_eq!(seven, None);
    }
}
