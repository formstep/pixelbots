//! Findings (ADR 52): notes a card's run left the factory's lead, so that it
//! passes on what others should know.
//!
//! They wait for the run to end and then go, all of one run together, into
//! one run of the lead's ([`crate::runs::StartedBy::Findings`]); its ordinary
//! runs aren't given them. One that such a run didn't get through, or that
//! none can be started for, is an ordinary note again, for the lead's next
//! run.

use super::{COLUMNS, Note, from_row, joined};
use crate::{Result, Tx};
use forge_core::run::RunStatus;
use rusqlite::Connection;

/// The note `id`, just sent, is a finding.
pub fn set_aside(tx: &mut Tx<'_>, id: i64) -> Result<()> {
    tx.conn()
        .execute("UPDATE notes SET finding = 1 WHERE id = ?1", [id])?;
    Ok(())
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
    use super::super::{NewNote, PER_RUN, deliver, for_run, get, run_ended, send};
    use super::*;
    use crate::runs::{self, NewRun, StartedBy};
    use crate::testing::{insert_run, store};
    use forge_core::run::RunMode;

    fn leave(tx: &mut Tx<'_>, run_id: &str, body: &str) -> Result<Note> {
        let new = NewNote {
            from_bot: "developer",
            to_bot: "lead",
            body,
            run_id,
        };
        Ok(send(tx, new)?.expect("room"))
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
                    let found = leave(tx, "r", "Exports need semicolons.")?;
                    set_aside(tx, found.id)?;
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
                    let found = leave(tx, "r", &format!("finding {n}"))?;
                    set_aside(tx, found.id)?;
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
                let id = leave(tx, "r", "Exports need semicolons.")?.id;
                set_aside(tx, id)?;
                let found = of(tx.conn(), "r")?;
                let_go(tx, &found)?;
                assert!(ready(tx.conn())?.is_empty() && of(tx.conn(), "r")?.is_empty());
                assert_eq!(ids(&for_run(tx.conn(), "lead")?), [id]);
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
