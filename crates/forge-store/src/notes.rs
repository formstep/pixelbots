//! Notes one bot leaves another (spec §5.5, Appendix A `notes`).
//!
//! A note is `sent`, then `delivered` into the other bot's next run, then
//! `applied` when that run completes; if the run ends any other way, the
//! note is `sent` again, for the run after. Each step is an event, so the
//! log shows its trail. A note from a run that had read untrusted content
//! is `tainted`. Texts are checked before they come here.
//!
//! One a card's run left the lead is a finding ([`findings`]).

pub mod findings;

use crate::{Result, Tx};
use rusqlite::{Connection, Row, params};
use serde_json::json;

/// The most notes waiting for one bot: a bot isn't flooded.
pub const MAX_WAITING: usize = 20;
/// The most notes one run is given.
pub const PER_RUN: u32 = 10;

/// A note as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub id: i64,
    pub from_bot: String,
    pub to_bot: String,
    pub body: String,
    /// The number of the run that left it.
    pub from_run: Option<i64>,
    /// The project of that run.
    pub project: Option<String>,
    /// Whose finding it passes on, if that run was the lead's that did
    /// ([`crate::runs::Run::passes_findings_on`]).
    pub found_by: Option<String>,
    pub tainted: bool,
    pub status: String,
}

/// A note to send.
#[derive(Debug, Clone, Copy)]
pub struct NewNote<'a> {
    pub from_bot: &'a str,
    pub to_bot: &'a str,
    pub body: &'a str,
    /// The run sending it, whose taint it takes (spec §16.1).
    pub run_id: &'a str,
}

/// As many notes wait already as may: [`MAX_WAITING`] for the bot, or of
/// findings [`findings::MAX_LEFT`] of the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full;

const COLUMNS: &str =
    "n.id, n.from_bot, n.to_bot, n.body, r.number, n.tainted, n.status, r.project, f.bot";

/// `r` is the run that left it, and `f` the one whose finding that passed on.
fn joined() -> String {
    let passes_on = crate::runs::unasked("r");
    format!(
        "notes n LEFT JOIN runs r ON r.id = n.origin_run_id
         LEFT JOIN runs f ON f.id = r.parent_id AND {passes_on}"
    )
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: r.get(0)?,
        from_bot: r.get(1)?,
        to_bot: r.get(2)?,
        body: r.get(3)?,
        from_run: r.get(4)?,
        tainted: r.get(5)?,
        status: r.get(6)?,
        project: r.get(7)?,
        found_by: r.get(8)?,
    })
}

fn data(n: &Note, run: Option<i64>) -> serde_json::Value {
    json!({
        "id": n.id,
        "from": n.from_bot,
        "to": n.to_bot,
        "from_run": n.from_run,
        "run": run,
        "tainted": n.tainted,
    })
}

/// Send a note, unless its bot has [`MAX_WAITING`] waiting; announced as
/// `note.sent`.
pub fn send(tx: &mut Tx<'_>, new: NewNote<'_>) -> Result<Result<Note, Full>> {
    if waiting(tx.conn(), new.to_bot)? >= MAX_WAITING {
        return Ok(Err(Full));
    }
    insert(tx, new).map(Ok)
}

/// Write a note there's room for; announced as `note.sent`.
fn insert(tx: &mut Tx<'_>, new: NewNote<'_>) -> Result<Note> {
    let tainted = crate::runs::tainted(tx.conn(), new.run_id)?;
    tx.conn().execute(
        "INSERT INTO notes (from_bot, to_bot, body, origin_run_id, tainted, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            new.from_bot,
            new.to_bot,
            new.body,
            new.run_id,
            tainted,
            tx.now_ms()
        ],
    )?;
    let id = tx.conn().last_insert_rowid();
    let note = get(tx.conn(), id)?
        .ok_or_else(|| crate::StoreError::NotFound(format!("there's no note {id}")))?;
    tx.event("note.sent", &subject(id), data(&note, None))?;
    Ok(note)
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<Note>> {
    let from = joined();
    let mut st = conn.prepare_cached(&format!("SELECT {COLUMNS} FROM {from} WHERE n.id = ?1"))?;
    let mut rows = st.query_map([id], from_row)?;
    Ok(rows.next().transpose()?)
}

/// How many notes wait for the next run of `bot`. Findings don't: they wait
/// for the run they're of to end, which may take days.
pub fn waiting(conn: &Connection, bot: &str) -> Result<usize> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM notes WHERE to_bot = ?1 AND status = 'sent' AND finding = 0",
        [bot],
        |r| r.get(0),
    )?;
    Ok(usize::try_from(n).unwrap_or(usize::MAX))
}

/// How many notes wait for each bot that has some, findings too.
pub fn waiting_by_bot(conn: &Connection) -> Result<Vec<(String, u32)>> {
    let mut st = conn.prepare_cached(
        "SELECT to_bot, COUNT(*) FROM notes WHERE status = 'sent' GROUP BY to_bot",
    )?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The notes waiting for `bot` that its next run is given: oldest first,
/// at most [`PER_RUN`], and none that waits to be passed on.
///
/// Read them in the transaction that [`deliver`]s them, so two runs are
/// never given one note.
pub fn for_run(conn: &Connection, bot: &str) -> Result<Vec<Note>> {
    let from = joined();
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM {from} WHERE n.to_bot = ?1 AND n.status = 'sent'
             AND n.finding = 0
         ORDER BY n.id LIMIT ?2"
    ))?;
    let rows = st.query_map(params![bot, PER_RUN], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Deliver `found` into the run `run_id`, numbered `run`; announced as
/// `note.delivered`.
pub fn deliver(tx: &mut Tx<'_>, found: &[Note], run_id: &str, run: i64) -> Result<()> {
    for n in found {
        tx.conn().execute(
            "UPDATE notes SET status = 'delivered', delivered_run_id = ?2 WHERE id = ?1",
            params![n.id, run_id],
        )?;
        tx.event("note.delivered", &subject(n.id), data(n, Some(run)))?;
    }
    Ok(())
}

/// A run has ended: the notes delivered into it are applied if it
/// completed (`note.applied`), else sent again for the bot's next run
/// (`note.returned`), a finding too: it's tried to be passed on once.
pub fn run_ended(tx: &mut Tx<'_>, run_id: &str, run: i64, completed: bool) -> Result<()> {
    let delivered: Vec<Note> = {
        let from = joined();
        let mut st = tx.conn().prepare_cached(&format!(
            "SELECT {COLUMNS} FROM {from} WHERE n.delivered_run_id = ?1
             AND n.status = 'delivered' ORDER BY n.id"
        ))?;
        let rows = st.query_map([run_id], from_row)?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let now = tx.now_ms();
    for n in &delivered {
        if completed {
            tx.conn().execute(
                "UPDATE notes SET status = 'applied', applied_at = ?2 WHERE id = ?1",
                params![n.id, now],
            )?;
            tx.event("note.applied", &subject(n.id), data(n, Some(run)))?;
        } else {
            tx.conn().execute(
                "UPDATE notes SET status = 'sent', delivered_run_id = NULL, finding = 0
                 WHERE id = ?1",
                [n.id],
            )?;
            tx.event("note.returned", &subject(n.id), data(n, Some(run)))?;
        }
    }
    Ok(())
}

fn subject(id: i64) -> String {
    format!("note:{id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};

    fn note<'a>(to: &'a str, body: &'a str) -> NewNote<'a> {
        NewNote {
            from_bot: "domain-expert",
            to_bot: to,
            body,
            run_id: "r",
        }
    }

    #[tokio::test]
    async fn a_note_is_delivered_once_then_applied_or_sent_again() {
        let (_dir, store) = store().await;
        let (ids, events) = store
            .write(10, |tx| {
                let run = insert_run(tx, "r")?;
                let a =
                    send(tx, note("qa", "Tests say customer; it's account now."))?.expect("sent");
                let b = send(tx, note("qa", "The glossary moved."))?.expect("sent");
                send(tx, note("developer", "Not for qa."))?.expect("sent");
                assert_eq!(waiting(tx.conn(), "qa")?, 2);
                assert_eq!(a.from_run, Some(run.number));
                let given = for_run(tx.conn(), "qa")?;
                assert_eq!(given.iter().map(|n| n.id).collect::<Vec<_>>(), [a.id, b.id]);
                deliver(tx, &given, "r", 7)?;
                assert!(for_run(tx.conn(), "qa")?.is_empty(), "once");
                assert_eq!(waiting(tx.conn(), "qa")?, 0);
                Ok((a.id, b.id))
            })
            .await
            .unwrap();
        let kinds: Vec<&str> = events
            .iter()
            .map(|e| e.kind.as_str())
            .filter(|k| k.starts_with("note."))
            .collect();
        assert_eq!(
            kinds,
            [
                "note.sent",
                "note.sent",
                "note.sent",
                "note.delivered",
                "note.delivered"
            ]
        );
        let by_bot = store.read(waiting_by_bot).await.unwrap();
        assert_eq!(by_bot, [("developer".to_string(), 1)]);

        // The run failed: sent again, for the next.
        let ((), events) = store
            .write(20, |tx| run_ended(tx, "r", 7, false))
            .await
            .unwrap();
        assert_eq!(events.len(), 2);
        assert!(events.iter().all(|e| e.kind == "note.returned"));
        let status = |id: i64| {
            let store = store.clone();
            async move {
                store
                    .read(move |c| get(c, id))
                    .await
                    .unwrap()
                    .unwrap()
                    .status
            }
        };
        assert_eq!(status(ids.0).await, "sent");
        let ((), events) = store
            .write(30, |tx| {
                let given = for_run(tx.conn(), "qa")?;
                deliver(tx, &given, "r", 8)?;
                run_ended(tx, "r", 8, true)
            })
            .await
            .unwrap();
        assert_eq!(
            events.iter().filter(|e| e.kind == "note.applied").count(),
            2
        );
        assert_eq!(status(ids.1).await, "applied");
        // Applied stays applied.
        store
            .write(40, |tx| run_ended(tx, "r", 8, false))
            .await
            .unwrap();
        assert_eq!(status(ids.1).await, "applied");
    }

    #[tokio::test]
    async fn a_bot_has_at_most_20_notes_waiting() {
        let (_dir, store) = store().await;
        let (full, _) = store
            .write(10, |tx| {
                insert_run(tx, "r")?;
                for n in 0..MAX_WAITING {
                    let body = format!("note {n}");
                    send(tx, note("qa", &body))?.expect("room");
                }
                Ok((
                    send(tx, note("qa", "one more"))?.err(),
                    send(tx, note("developer", "mine"))?.is_ok(),
                ))
            })
            .await
            .unwrap();
        assert_eq!(full, (Some(Full), true));
    }
}
