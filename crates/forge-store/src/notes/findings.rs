//! Findings (ADR 52): notes a card's run left the factory's lead, so that it
//! passes on what others should know.
//!
//! They wait for the run to end and then go, all of one run together, into
//! one run of the lead's ([`crate::runs::StartedBy::Findings`]); its ordinary
//! runs aren't given them. One that such a run didn't get through, or that
//! none can be started for, is an ordinary note again, for the lead's next
//! run.

use super::{COLUMNS, Full, NewNote, Note, from_row, joined};
use crate::{Result, Tx};
use forge_core::run::RunStatus;
use rusqlite::Connection;

/// The most findings of one run. They're given to one run of the lead's all
/// at once, so this bounds what that one reads. No other run's count.
pub const MAX_LEFT: usize = 20;

/// Send a note that's a finding, unless its run has left [`MAX_LEFT`];
/// announced as `note.sent`.
pub fn send(tx: &mut Tx<'_>, new: NewNote<'_>) -> Result<Result<Note, Full>> {
    let left: i64 = tx.conn().query_row(
        "SELECT COUNT(*) FROM notes WHERE origin_run_id = ?1 AND finding = 1",
        [new.run_id],
        |r| r.get(0),
    )?;
    if usize::try_from(left).unwrap_or(usize::MAX) >= MAX_LEFT {
        return Ok(Err(Full));
    }
    let note = super::insert(tx, new)?;
    tx.conn()
        .execute("UPDATE notes SET finding = 1 WHERE id = ?1", [note.id])?;
    Ok(Ok(note))
}

/// The runs that have ended, however they did, and whose findings wait; the
/// one whose finding waits longest first.
pub fn ready(conn: &Connection) -> Result<Vec<String>> {
    let ended: Vec<&str> = RunStatus::ALL
        .iter()
        .filter(|status| status.is_terminal())
        .map(|status| status.as_str())
        .collect();
    let mut st = conn.prepare_cached(
        "SELECT r.id FROM notes n JOIN runs r ON r.id = n.origin_run_id
         WHERE n.finding = 1 AND n.status = 'sent'
             AND r.status IN (SELECT value FROM json_each(?1))
         GROUP BY r.id ORDER BY MIN(n.id)",
    )?;
    let ended = serde_json::json!(ended).to_string();
    let rows = st.query_map([ended], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The findings of the run `run_id` that wait, oldest first: all of them,
/// however many.
pub fn of(conn: &Connection, run_id: &str) -> Result<Vec<Note>> {
    let from = joined();
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM {from} WHERE n.origin_run_id = ?1 AND n.finding = 1
             AND n.status = 'sent' ORDER BY n.id"
    ))?;
    let rows = st.query_map([run_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// `found` are ordinary notes from now on: nothing passes them on, and their
/// bot's next run is given them.
pub fn let_go(tx: &mut Tx<'_>, found: &[Note]) -> Result<()> {
    for note in found {
        tx.conn()
            .execute("UPDATE notes SET finding = 0 WHERE id = ?1", [note.id])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{
        self as notes, MAX_WAITING, PER_RUN, deliver, for_run, get, run_ended, waiting,
    };
    use super::*;
    use crate::runs::{self, NewRun, StartedBy};
    use crate::testing::{insert_run, store};
    use forge_core::run::RunMode;

    fn new<'a>(run_id: &'a str, body: &'a str) -> NewNote<'a> {
        NewNote {
            from_bot: "developer",
            to_bot: "lead",
            body,
            run_id,
        }
    }

    /// An ordinary note.
    fn leave(tx: &mut Tx<'_>, run_id: &str, body: &str) -> Result<Note> {
        Ok(notes::send(tx, new(run_id, body))?.expect("room"))
    }

    fn find(tx: &mut Tx<'_>, run_id: &str, body: &str) -> Result<Note> {
        Ok(send(tx, new(run_id, body))?.expect("room"))
    }

    fn ids(notes: &[Note]) -> Vec<i64> {
        notes.iter().map(|n| n.id).collect()
    }

    /// Whatever the run came to, what it found out holds.
    #[tokio::test]
    async fn a_finding_waits_for_its_run_to_end_and_for_no_ordinary_run() {
        for &status in RunStatus::ALL {
            let (_dir, store) = store().await;
            store
                .write(10, move |tx| {
                    insert_run(tx, "r")?;
                    let found = find(tx, "r", "Exports need semicolons.")?;
                    let plain = leave(tx, "r", "Hello.")?;
                    tx.conn()
                        .execute("UPDATE runs SET status = ?1", [status.as_str()])?;
                    let waits: &[&str] = if status.is_terminal() { &["r"] } else { &[] };
                    assert_eq!(ready(tx.conn())?, waits, "{status}");
                    assert_eq!(ids(&of(tx.conn(), "r")?), [found.id]);
                    assert_eq!(ids(&for_run(tx.conn(), "lead")?), [plain.id]);
                    Ok(())
                })
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn all_of_a_runs_findings_go_together_and_once() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                insert_run(tx, "r")?;
                tx.conn().execute("UPDATE runs SET status = 'failed'", [])?;
                let many = i64::from(PER_RUN) + 5;
                for n in 0..many {
                    find(tx, "r", &format!("finding {n}"))?;
                }
                assert_eq!(ready(tx.conn())?, ["r"], "one run of the lead's");
                let found = of(tx.conn(), "r")?;
                assert_eq!(ids(&found), (1..=many).collect::<Vec<_>>());
                deliver(tx, &found, "r", 2)?;
                assert!(ready(tx.conn())?.is_empty());
                // It was cut off: they're the lead's as any note is.
                run_ended(tx, "r", 2, false)?;
                assert!(ready(tx.conn())?.is_empty(), "one try");
                assert_eq!(for_run(tx.conn(), "lead")?.len(), PER_RUN as usize);
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_finding_let_go_is_an_ordinary_note() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                insert_run(tx, "r")?;
                tx.conn()
                    .execute("UPDATE runs SET status = 'completed'", [])?;
                let id = find(tx, "r", "Exports need semicolons.")?.id;
                let found = of(tx.conn(), "r")?;
                let_go(tx, &found)?;
                assert!(ready(tx.conn())?.is_empty() && of(tx.conn(), "r")?.is_empty());
                assert_eq!(ids(&for_run(tx.conn(), "lead")?), [id]);
                Ok(())
            })
            .await
            .unwrap();
    }

    /// Runs that wait for you for days leave the lead room for any other
    /// note, and its full inbox leaves them room for theirs.
    #[tokio::test]
    async fn findings_and_ordinary_notes_take_no_room_from_each_other() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                insert_run(tx, "r")?;
                for n in 0..MAX_LEFT {
                    find(tx, "r", &format!("finding {n}"))?;
                }
                assert_eq!(waiting(tx.conn(), "lead")?, 0);
                for n in 0..MAX_WAITING {
                    leave(tx, "r", &format!("note {n}"))?;
                }
                let more = notes::send(tx, new("r", "one more"))?;
                assert_eq!(more.err(), Some(Full));
                insert_run(tx, "other")?;
                find(tx, "other", "The inbox is full.").map(drop)
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_run_leaves_at_most_20_findings_whatever_others_left() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                for run in ["r", "other"] {
                    insert_run(tx, run)?;
                    for n in 0..MAX_LEFT {
                        find(tx, run, &format!("finding {n}"))?;
                    }
                    let more = send(tx, new(run, "one more"))?;
                    assert_eq!(more.err(), Some(Full), "{run}");
                    assert_eq!(of(tx.conn(), run)?.len(), MAX_LEFT, "{run}");
                }
                Ok(())
            })
            .await
            .unwrap();
    }

    /// Only a note of the lead's run that passes findings on carries one.
    #[tokio::test]
    async fn a_note_knows_its_project_and_whose_finding_it_passes_on() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                crate::testing::project(tx, "csv-export")?;
                let source = insert_run(tx, "r")?;
                let own = leave(tx, "r", "Exports need semicolons.")?;
                assert_eq!((own.project, own.found_by), (Some(source.project), None));
                let by = runs::get(tx.conn(), "r")?.expect("the run");
                let mut noted = |id: &str, mode, started_by| {
                    let new = NewRun {
                        id,
                        mode,
                        started_by,
                        bot: "lead",
                        project: "csv-export",
                        ..runs::tests::new_run(id)
                    };
                    runs::insert(tx, new)?;
                    let sent = leave(tx, id, "Exports need semicolons.")?;
                    let read = get(tx.conn(), sent.id)?.expect("the note");
                    Ok::<_, crate::StoreError>((read.project, read.found_by))
                };
                let project = Some("csv-export".to_string());
                assert_eq!(
                    noted("passes", RunMode::RollCall, StartedBy::Findings(&by))?,
                    (project.clone(), Some(by.bot.clone()))
                );
                let card = StartedBy::Card {
                    number: 3,
                    message: None,
                    by: Some(&by),
                };
                assert_eq!(
                    noted("led-to", RunMode::Interactive, card)?,
                    (project, None)
                );
                Ok(())
            })
            .await
            .unwrap();
    }
}
