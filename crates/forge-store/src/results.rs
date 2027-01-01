//! What a card's work came to, as its bot shows it to you (spec §10.5,
//! ADR 70; `results` and `result_pictures`): a sentence, what was tried, and
//! a picture before and after.
//!
//! A card has one: shown again, the new one takes its place. Pictures are
//! big, so the oldest results go once all of them pass [`MAX_ALL_BYTES`].
//! Its words and pictures are checked before they come here.

use crate::{Result, Tx, json as list_of, runs};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

pub mod pages;

/// What the pictures of all a factory's results may take: about a hundred
/// of them. Each daily copy of the database has them too.
const MAX_ALL_BYTES: i64 = 40 * 1024 * 1024;

/// A picture as it was when the bot showed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// `image/png` or `image/jpeg`.
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

/// Which of a result's two pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

impl Side {
    fn as_str(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

/// Something that was tried, and whether it worked.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tried {
    pub words: String,
    pub worked: bool,
}

/// A result to keep, of the card its run works on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewResult {
    pub run_id: String,
    pub words: String,
    pub tried: Vec<Tried>,
    pub before: Option<Picture>,
    pub after: Option<Picture>,
}

/// A card's result, without its pictures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub card: i64,
    pub title: String,
    pub project: String,
    pub bot: String,
    pub run: i64,
    pub words: String,
    pub tried: Vec<Tried>,
    /// Shown by a run that had read untrusted content.
    pub tainted: bool,
    pub at_ms: i64,
    /// Last entry into Done after this result, if the card is still there.
    pub done_at_ms: Option<i64>,
    pub has_before: bool,
    pub has_after: bool,
}

/// Keep a result in place of its card's earlier one, announced as
/// `result.shown`; the card's number, or `None` for a run without a card.
pub fn show(tx: &mut Tx<'_>, new: &NewResult) -> Result<Option<i64>> {
    let run = runs::get(tx.conn(), &new.run_id)?;
    let Some((card, run)) = run.and_then(|run| Some((run.card?, run.number))) else {
        return Ok(None);
    };
    let tainted = runs::tainted(tx.conn(), &new.run_id)?;
    let tried = json!(new.tried).to_string();
    let now = tx.now_ms();
    let conn = tx.conn();
    conn.execute("DELETE FROM results WHERE card = ?1", [card])?;
    conn.execute(
        "INSERT INTO results (card, run_id, words, tried, tainted, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![card, new.run_id, new.words, tried, tainted, now],
    )?;
    for (side, picture) in [(Side::Before, &new.before), (Side::After, &new.after)] {
        if let Some(picture) = picture {
            conn.execute(
                "INSERT INTO result_pictures (card, side, mime_type, bytes) VALUES (?1, ?2, ?3, ?4)",
                params![card, side.as_str(), picture.mime_type, picture.bytes],
            )?;
        }
    }
    make_room(conn, card, MAX_ALL_BYTES)?;
    tx.event(
        "result.shown",
        &format!("card:{card}"),
        json!({ "card": card, "run": run }),
    )?;
    Ok(Some(card))
}

/// Let the oldest results go, but never `card`'s, until the pictures of
/// those that stay take at most `most`.
fn make_room(conn: &Connection, card: i64, most: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM results WHERE card <> ?1 AND card IN (
             SELECT card FROM (
                 SELECT r.card, SUM(COALESCE(p.size, 0)) OVER (
                     ORDER BY r.card = ?1 DESC, r.created_at DESC, r.card DESC) AS so_far
                 FROM results r LEFT JOIN (
                     SELECT card, SUM(LENGTH(bytes)) AS size FROM result_pictures GROUP BY card
                 ) p ON p.card = r.card)
             WHERE so_far > ?2)",
        [card, most],
    )?;
    Ok(())
}

fn row(r: &Row<'_>) -> rusqlite::Result<Shown> {
    Ok(Shown {
        card: r.get(0)?,
        title: r.get(1)?,
        project: r.get(2)?,
        bot: r.get(3)?,
        run: r.get(4)?,
        words: r.get(5)?,
        tried: list_of(r, 6)?,
        tainted: r.get(7)?,
        at_ms: r.get(8)?,
        has_before: r.get(9)?,
        has_after: r.get(10)?,
        done_at_ms: r.get(11)?,
    })
}

// Moves and result.shown are already durable card events. Sequence order
// distinguishes acceptance from a replacement even in the same millisecond;
// card edits and moves between two Done-like columns are not new acceptances.
const SELECT_SHOWN: &str = "SELECT r.card, c.title, c.project, u.bot, u.number, r.words, r.tried,
    r.tainted, r.created_at,
    EXISTS (SELECT 1 FROM result_pictures WHERE card = r.card AND side = 'before'),
    EXISTS (SELECT 1 FROM result_pictures WHERE card = r.card AND side = 'after'),
    CASE WHEN c.column_key = 'done' THEN (
        SELECT e.ts FROM events e WHERE e.subject = 'card:' || r.card AND e.kind = 'card.moved'
            AND json_extract(e.data, '$.to') = 'done'
            AND json_extract(e.data, '$.from') <> 'done'
            AND e.seq > (SELECT seq FROM events WHERE subject = e.subject AND kind = 'result.shown'
                ORDER BY seq DESC LIMIT 1)
        ORDER BY e.seq DESC LIMIT 1) END
    FROM results r JOIN cards c ON c.number = r.card JOIN runs u ON u.id = r.run_id";

/// The newest `limit` results, the last shown first.
pub fn list(conn: &Connection, limit: u32) -> Result<Vec<Shown>> {
    let mut st = conn.prepare_cached(&format!(
        "{SELECT_SHOWN} ORDER BY r.created_at DESC, r.card DESC LIMIT ?1"
    ))?;
    let rows = st.query_map([limit], row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

const FINISHED: &str = "c.column_key = 'done' AND u.status = 'completed'
    AND NOT EXISTS (SELECT 1 FROM approvals WHERE kind = 'done' AND status = 'pending'
        AND json_extract(payload, '$.card') = r.card)";

/// Results of completed runs on cards in Done, not still waiting for a yes.
/// Filtering precedes the limit, so unfinished newer work hides nothing.
pub fn finished_list(conn: &Connection, limit: u32) -> Result<Vec<Shown>> {
    let mut st = conn.prepare_cached(&format!(
        "{SELECT_SHOWN} WHERE {FINISHED}
         ORDER BY r.created_at DESC, r.card DESC LIMIT ?1"
    ))?;
    let rows = st.query_map([limit], row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A completed run's result picture for a phone, or a pending Done preview.
///
/// Only cards in Done or with a current pending Done ask. Reads result
/// bytes, never the files or attachments they once came from.
pub fn finished_picture(conn: &Connection, card: i64, side: Side) -> Result<Option<Picture>> {
    let visible: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM results r JOIN runs u ON u.id = r.run_id
         JOIN cards c ON c.number = r.card WHERE r.card = ?1 AND u.status = 'completed'
         AND (c.column_key = 'done' OR EXISTS (SELECT 1 FROM approvals
             WHERE kind = 'done' AND status = 'pending' AND json_extract(payload, '$.card') = r.card)))",
        [card], |r| r.get(0),
    )?;
    if !visible {
        return Ok(None);
    }
    picture(conn, card, side)
}

/// One of the pictures of `card`'s result, if it has it.
pub fn picture(conn: &Connection, card: i64, side: Side) -> Result<Option<Picture>> {
    let read = |r: &Row<'_>| {
        Ok(Picture {
            mime_type: r.get(0)?,
            bytes: r.get(1)?,
        })
    };
    let found = conn.query_row(
        "SELECT mime_type, bytes FROM result_pictures WHERE card = ?1 AND side = ?2",
        params![card, side.as_str()],
        read,
    );
    Ok(found.optional()?)
}

#[cfg(test)]
mod tests;
