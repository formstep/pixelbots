//! The pull requests forged watches for routines (spec §9.1): what it saw of
//! each when it last looked at its repository, and where that look left off.
//!
//! A repository never looked at has no cursor: its first look only writes down
//! what is.

use crate::{Result, Tx, unknown};
use forge_core::github::{PullState, Reviews, Watched};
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
            "SELECT head, state, review, reviewed, updated FROM watched_pulls
             WHERE repo = ?1 AND number = ?2",
            params![repo, number],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            },
        )
        .optional()?;
    row.map(|(head, state, review, reviewed, updated)| {
        Ok(Watched {
            head,
            state: PullState::parse(&state).ok_or_else(|| unknown("pull state", &state))?,
            reviews: reviews(review, reviewed.as_deref()),
            updated,
        })
    })
    .transpose()
}

/// Its reviews, as kept: the last one's number and when it was given; `0`
/// if none was, nothing if they weren't read. One kept with no time was
/// read before the time was kept, and is as if it wasn't.
fn reviews(review: Option<i64>, reviewed: Option<&str>) -> Reviews {
    match (review, reviewed.and_then(|at| at.parse().ok())) {
        (Some(0), _) => Reviews::None,
        (Some(id), Some(at)) => match u64::try_from(id) {
            Ok(id) => Reviews::Last { id, at },
            Err(_negative) => Reviews::Unread,
        },
        _ => Reviews::Unread,
    }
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
        "INSERT INTO watched_pulls (repo, number, head, state, review, reviewed, updated)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (repo, number) DO UPDATE
         SET head = ?3, state = ?4, review = ?5, reviewed = ?6, updated = ?7",
    )?;
    for (number, pull) in pulls {
        let number =
            i64::try_from(*number).map_err(|_too_big| unknown("pull request", "a number"))?;
        let (review, reviewed) = match pull.reviews {
            Reviews::Unread => (None, None),
            Reviews::None => (Some(0), None),
            Reviews::Last { id, at } => (i64::try_from(id).ok(), Some(at.to_string())),
        };
        st.execute(params![
            repo,
            number,
            pull.head,
            pull.state.as_str(),
            review,
            reviewed,
            pull.updated
        ])?;
    }
    Ok(())
}

/// Forget `repo`'s pull requests, so the next look at them starts anew.
pub fn forget_repo(tx: &mut Tx<'_>, repo: &str) -> Result<()> {
    let conn = tx.conn();
    conn.execute("DELETE FROM watched_pulls WHERE repo = ?1", [repo])?;
    conn.execute("DELETE FROM watched_repos WHERE repo = ?1", [repo])?;
    crate::routines::count_forgotten(tx)
}

/// Forget every repository's pull requests, as part of all that was seen
/// ([`crate::routines::forget_seen`]).
pub(crate) fn forget(tx: &mut Tx<'_>) -> Result<()> {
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
            reviews: Reviews::Unread,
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
            reviews: Reviews::Last {
                id: 3,
                at: "2026-12-18T00:00:01Z".parse().expect("a time"),
            },
            ..open.clone()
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

        let seven = |c: &Connection| watched(c, "acme/shop", 7);
        let forget_other = store.write(3, |tx| forget_repo(tx, "acme/other"));
        forget_other.await.unwrap();
        assert!(store.read(seven).await.unwrap().is_some());
        let forget_shop = store.write(3, |tx| forget_repo(tx, "acme/shop"));
        forget_shop.await.unwrap();
        assert_eq!(store.read(shop).await.unwrap(), None);
        assert_eq!(store.read(seven).await.unwrap(), None);

        let again = vec![(7, open.clone())];
        let look = store.write(4, move |tx| {
            looked(tx, "acme/shop", &Cursor::default(), &again)
        });
        look.await.unwrap();
        store.write(5, forget).await.unwrap();
        assert_eq!(store.read(shop).await.unwrap(), None);
        let seven = store.read(|c| watched(c, "acme/shop", 7)).await.unwrap();
        assert_eq!(seven, None);
    }
}
