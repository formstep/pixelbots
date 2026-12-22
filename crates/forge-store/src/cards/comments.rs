//! A card's comments (spec §10.1): who wrote each, and how far it's
//! trusted.
//!
//! How far is the author's to say ([`board::comment_trust`]), never the
//! caller's. The card itself, and changing it, are the parent module's.

use super::{found, subject, who};
use crate::{Result, Tx, unknown};
use forge_core::board::{self, Who};
use forge_core::chat::Trust;
use rusqlite::{Connection, params};
use serde_json::json;

/// A comment on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub id: i64,
    pub card: i64,
    pub author: Who,
    pub body: String,
    pub trust: Trust,
    /// Written by a run that had read untrusted content (spec §16.1): a
    /// run that reads it is tainted too.
    pub tainted: bool,
    pub created_at: i64,
}

/// `author`'s comment on card `number`, trusted as its author is
/// ([`board::comment_trust`]); `run` is the run writing it, whose taint it
/// takes, `None` when you or forged write it.
pub fn comment(
    tx: &mut Tx<'_>,
    number: i64,
    author: &Who,
    body: &str,
    run: Option<&str>,
) -> Result<Comment> {
    let trust = board::comment_trust(author);
    let tainted = match run {
        Some(run) => crate::runs::tainted(tx.conn(), run)?,
        None => false,
    };
    found(tx.conn(), number)?;
    let now = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO card_comments (card, author, body, trust, tainted, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![number, author.to_text(), body, trust.as_str(), tainted, now],
    )?;
    let id = tx.conn().last_insert_rowid();
    tx.event(
        "card.commented",
        &subject(number),
        json!({ "number": number, "comment": id, "by": author.to_text() }),
    )?;
    Ok(Comment {
        id,
        card: number,
        author: author.clone(),
        body: body.to_string(),
        trust,
        tainted,
        created_at: now,
    })
}

/// A card's comments, oldest first.
pub fn comments(conn: &Connection, number: i64) -> Result<Vec<Comment>> {
    let mut stmt = conn.prepare(
        "SELECT id, card, author, body, trust, created_at, tainted FROM card_comments
         WHERE card = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([number], |r| {
        let author: String = r.get(2)?;
        let trust: String = r.get(4)?;
        Ok(Comment {
            id: r.get(0)?,
            card: r.get(1)?,
            author: who(&author)?,
            body: r.get(3)?,
            trust: Trust::parse(&trust).ok_or_else(|| unknown("trust", &trust))?,
            tainted: r.get(6)?,
            created_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StoreError;
    use crate::cards::testing::{bot, make};
    use crate::testing::store;
    use forge_core::board::Column;

    #[tokio::test]
    async fn comments_keep_who_wrote_them_and_how_far_they_are_trusted() {
        let (_dir, store) = store().await;
        let (n, _) = store
            .write(1, |tx| make(tx, "Export CSV", Column::Backlog))
            .await
            .unwrap();
        let (listed, _) = store
            .write(2, move |tx| {
                crate::testing::insert_run(tx, "r")?;
                crate::runs::taint(tx, "r", "a web page")?;
                comment(tx, n, &Who::You, "@qa test it", None)?;
                comment(tx, n, &bot("qa"), "On it.", None)?;
                comment(tx, n, &bot("qa"), "Read it.", Some("r"))?;
                comments(tx.conn(), n)
            })
            .await
            .unwrap();
        let shown: Vec<(&str, &str, Trust, bool)> = listed
            .iter()
            .map(|c| (c.author.name(), c.body.as_str(), c.trust, c.tainted))
            .collect();
        assert_eq!(
            shown,
            [
                ("you", "@qa test it", Trust::You, false),
                ("qa", "On it.", Trust::Bot, false),
                ("qa", "Read it.", Trust::Bot, true)
            ],
            "a tainted run's comment is tainted"
        );
        let missing = store
            .write(3, |tx| comment(tx, 99, &Who::You, "x", None))
            .await;
        assert!(matches!(missing, Err(StoreError::NotFound(_))));
        // A bot's comment never passes for yours: no caller says how far
        // a comment is trusted, its author does.
        let (posing, _) = store
            .write(4, move |tx| comment(tx, n, &bot("qa"), "Ship it.", None))
            .await
            .unwrap();
        assert_eq!(posing.trust, Trust::Bot);
    }
}
