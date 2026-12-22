//! Questions between bots (spec §5.5).
//!
//! The answer-only run a question starts is linked to the call of the run
//! that asked it, so the asking run finds the one run its call started
//! however often it's driven again.

use crate::runs::{self, Run};
use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension, params};

/// Link the run `child` to the call `call_key` of the run that asked it.
/// A call starts one run: a second link is refused by the store.
pub fn link(tx: &mut Tx<'_>, child: &str, call_key: &str) -> Result<()> {
    tx.conn().execute(
        "UPDATE runs SET asked_by_call = ?2 WHERE id = ?1",
        params![child, call_key],
    )?;
    Ok(())
}

/// The run the call `call_key` of `asker` started, if it started one.
pub fn asked(conn: &Connection, asker: &str, call_key: &str) -> Result<Option<Run>> {
    let id: Option<String> = conn
        .query_row(
            "SELECT id FROM runs WHERE parent_id = ?1 AND asked_by_call = ?2",
            params![asker, call_key],
            |r| r.get(0),
        )
        .optional()?;
    match id {
        Some(id) => runs::get(conn, &id),
        None => Ok(None),
    }
}

/// The runs `asker`'s questions started that haven't ended.
pub fn open(conn: &Connection, asker: &str) -> Result<Vec<Run>> {
    let mut st = conn.prepare_cached(
        "SELECT id FROM runs WHERE parent_id = ?1 AND asked_by_call IS NOT NULL ORDER BY number",
    )?;
    let ids: Vec<String> = st
        .query_map([asker], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut found = Vec::new();
    for id in ids {
        if let Some(run) = runs::get(conn, &id)?
            && !run.status.is_terminal()
        {
            found.push(run);
        }
    }
    Ok(found)
}

/// The tokens the runs `asker`'s questions started have used, theirs
/// included: they count against its budget too.
pub fn tokens(conn: &Connection, asker: &str) -> Result<i64> {
    Ok(conn.query_row(
        "WITH RECURSIVE asked(id) AS (
             SELECT id FROM runs WHERE parent_id = ?1 AND asked_by_call IS NOT NULL
             UNION ALL
             SELECT r.id FROM runs r JOIN asked a ON r.parent_id = a.id
              WHERE r.asked_by_call IS NOT NULL
         )
         SELECT COALESCE(SUM(tokens_in + tokens_out), 0) FROM runs WHERE id IN asked",
        [asker],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};
    use forge_core::authz::Authorization;
    use forge_core::run::{RunMode, RunStatus, WorkspaceKind};

    fn child(tx: &mut Tx<'_>, id: &str, parent: &Run, key: &str) -> Result<Run> {
        let run = runs::insert(
            tx,
            runs::NewRun {
                id,
                bot: "qa",
                channel: "all",
                authorization: Authorization::Question,
                mode: RunMode::Question,
                workspace: WorkspaceKind::Checkout,
                parent: Some(parent),
                trigger_message: None,
                config_snapshot: "snap",
                budget_tokens: 1000,
                project: None,
                workspace_path: None,
                budget: None,
                card: None,
                automation: None,
                at_commit: None,
                workflow: None,
            },
        )?;
        link(tx, id, key)?;
        Ok(run)
    }

    #[tokio::test]
    async fn a_call_starts_one_run_whose_tokens_count_for_the_asker() {
        let (_dir, store) = store().await;
        store
            .write(10, |tx| {
                let asker = insert_run(tx, "a")?;
                let first = child(tx, "c1", &asker, "a/1/0")?;
                assert_eq!((first.depth, first.parent_id.as_deref()), (1, Some("a")));
                assert!(
                    child(tx, "c2", &asker, "a/1/0").is_err(),
                    "one run per call"
                );
                let deeper = child(tx, "c3", &first, "c1/1/0")?;
                assert_eq!(deeper.depth, 2);
                assert_eq!(
                    asked(tx.conn(), "a", "a/1/0")?.map(|r| r.id),
                    Some("c1".into())
                );
                assert_eq!(asked(tx.conn(), "a", "a/2/0")?, None);
                for (id, n) in [("a", 5), ("c1", 7), ("c3", 11)] {
                    runs::add_usage(
                        tx,
                        id,
                        runs::Usage {
                            tokens_in: n,
                            tokens_out: n,
                            tokens_cached: 0,
                        },
                    )?;
                }
                assert_eq!(tokens(tx.conn(), "a")?, 36, "its questions', not its own");
                assert_eq!(tokens(tx.conn(), "c1")?, 22);
                assert_eq!(open(tx.conn(), "a")?.len(), 1);
                runs::set_status(tx, "c1", RunStatus::Cancelled, None, None)?;
                assert!(open(tx.conn(), "a")?.is_empty());
                Ok(())
            })
            .await
            .unwrap();
    }
}
