//! The factory's durable pause and the gate all run claims use.
//! Project pause is deliberately not stored yet; its project reaches the
//! same gate so adding it later cannot leave a start path out.

use crate::{Connection, Result, Tx};
use rusqlite::OptionalExtension;
use serde_json::json;

/// When you paused the factory, or `None` while work may start.
pub fn paused_at(conn: &Connection) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT paused_at FROM factory_pause WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .optional()?)
}

/// The single admission decision, made in the transaction that claims a
/// run. The project is deliberately an input for future project pause.
pub fn may_start(conn: &Connection, _project: &str) -> Result<bool> {
    Ok(paused_at(conn)?.is_none())
}

/// Pause without changing when an existing pause began.
pub fn pause(tx: &mut Tx<'_>) -> Result<()> {
    let changed = tx.conn().execute(
        "INSERT INTO factory_pause (id, paused_at) VALUES (1, ?1) ON CONFLICT(id) DO NOTHING",
        [tx.now_ms()],
    )?;
    if changed > 0 {
        tx.event(
            "factory.paused",
            "factory",
            json!({"paused_at_ms": tx.now_ms()}),
        )?;
    }
    Ok(())
}

/// Let work go on; only the human-facing RPC calls this.
pub fn resume(tx: &mut Tx<'_>) -> Result<()> {
    if tx.conn().execute("DELETE FROM factory_pause", [])? > 0 {
        tx.event("factory.resumed", "factory", json!({"paused_at_ms": null}))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Store, StoreError, runs, snapshots};
    use forge_core::authz::Authorization;
    use forge_core::run::{RunMode, RunStatus, WorkspaceKind};
    use runs::{NewRun, StartedBy};

    #[tokio::test]
    async fn every_kind_of_run_waits_and_the_pause_survives_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("forge.db");
        let store = Store::open(&path).unwrap();
        store
            .write(10, |tx| {
                crate::projects::make(
                    tx,
                    &crate::projects::NewProject {
                        name: forge_core::Slug::new("shop").unwrap(),
                        about: String::new(),
                        folder: None,
                        columns: None,
                        bots: Vec::new(),
                    },
                )?;
                snapshots::put(tx, "snap", "{}")?;
                pause(tx)?;
                pause(tx)?;
                for (i, mode) in RunMode::ALL.iter().copied().enumerate() {
                    let id = i.to_string();
                    runs::insert(
                        tx,
                        NewRun {
                            id: &id,
                            bot: "developer",
                            channel: "project:shop",
                            authorization: Authorization::YouConfirmed,
                            mode,
                            workspace: WorkspaceKind::None,
                            started_by: StartedBy::Message("m"),
                            config_snapshot: "snap",
                            budget_tokens: 1000,
                            budget: None,
                            project: "shop",
                            workspace_path: None,
                        },
                    )?;
                }
                Ok(())
            })
            .await
            .unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.read(paused_at).await.unwrap(), Some(10));
        for i in 0..RunMode::ALL.len() {
            let error = store
                .write(20, move |tx| {
                    // A late claim cannot leave preparatory journal/events
                    // behind when pause wins the transaction order.
                    tx.event("test.claim", "run", json!({}))?;
                    runs::set_status(tx, &i.to_string(), RunStatus::Running, None, None)
                })
                .await
                .unwrap_err();
            assert!(matches!(error, StoreError::Paused));
        }
        assert_eq!(
            store
                .read(|c| runs::with_status(c, &[RunStatus::Queued]))
                .await
                .unwrap()
                .len(),
            RunMode::ALL.len()
        );
        let claims = store
            .read(|c| {
                Ok(c.query_row(
                    "SELECT count(*) FROM events WHERE kind = 'test.claim'",
                    [],
                    |r| r.get::<_, i64>(0),
                )?)
            })
            .await
            .unwrap();
        assert_eq!(
            claims, 0,
            "a deferred claim rolled back its whole transaction"
        );
        store.write(30, resume).await.unwrap();
        store
            .write(31, |tx| {
                for i in 0..RunMode::ALL.len() {
                    runs::set_status(tx, &i.to_string(), RunStatus::Running, None, None)?;
                }
                Ok(())
            })
            .await
            .unwrap();
    }
}
