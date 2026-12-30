//! How many asks ended, read at once: what a page of a chat says beside
//! Forge's notices about them.

use super::{COLUMNS, from_row};
use crate::Result;
use forge_core::approval::AskEnded;
use rusqlite::Connection;
use std::collections::HashMap;

/// How each of the approvals `ids` ended, by its id. One that still waits
/// isn't among them, nor is one that's gone or that doesn't read: the
/// messages about it are there all the same.
pub fn ended_of(conn: &Connection, ids: &[i64]) -> Result<HashMap<i64, AskEnded>> {
    let ids = serde_json::to_string(ids).unwrap_or_default();
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM approvals
         WHERE id IN (SELECT value FROM json_each(?1)) AND status <> 'pending'"
    ))?;
    let mut ended = HashMap::new();
    for row in st.query_map([ids], |r| Ok((r.get::<_, i64>(0)?, from_row(r))))? {
        let (id, approval) = row?;
        match approval {
            Ok(approval) => ended.extend(approval.ended().map(|how| (id, how))),
            Err(error @ rusqlite::Error::FromSqlConversionFailure(..)) => {
                tracing::warn!(approval = id, %error, "an ask doesn't read; its lines stay whole");
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(ended)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{answered, asking, permission};
    use super::super::{answer, ask, close};
    use super::*;
    use crate::testing::{insert_run, store};
    use forge_core::approval::{
        AskTarget, Closed, Ending, GrantScope, Keep, PermissionAsk, Resolution,
    };
    use forge_core::run::FileOp;
    use serde_json::json;

    /// What an ask's last event says of how it ended is what's read of it
    /// later.
    #[tokio::test]
    async fn how_an_ask_ended_is_in_its_event_and_read_of_many_at_once() {
        let (_dir, store) = store().await;
        let file = forge_core::approval::Ask::Permission(PermissionAsk {
            tool: "delete_file".into(),
            target: AskTarget::File {
                op: FileOp::Delete,
                path: "a.txt".into(),
                write: None,
            },
            reason: None,
            keep: Keep::Rules(vec!["files.delete".into()]),
        });
        let ((ids, found), events) = store
            .write(5, move |tx| {
                insert_run(tx, "r")?;
                let mut ids = Vec::new();
                for key in ["once", "edited", "deny", "expired", "superseded", "waits"] {
                    ids.push(ask(tx, permission(key, &asking()))?.id);
                }
                ids.push(ask(tx, permission("file", &file))?.id);
                let edited = Resolution {
                    command: Some("ls -a".into()),
                    ..answered(GrantScope::Run)
                };
                answer(tx, ids[0], &answered(GrantScope::Once), "you")?;
                answer(tx, ids[1], &edited, "you")?;
                answer(tx, ids[2], &answered(GrantScope::Deny), "you")?;
                close(tx, ids[3], Closed::Expired, "forge")?;
                close(tx, ids[4], Closed::Superseded, "forge")?;
                answer(tx, ids[6], &answered(GrantScope::Deny), "you")?;
                let mut asked = ids.clone();
                asked.push(999);
                let found = ended_of(tx.conn(), &asked)?;
                Ok((ids, found))
            })
            .await
            .unwrap();
        let how = |answer, edited| Ending::Answered { answer, edited };
        // Whether it asked for a command, and how it ended.
        let wanted = [
            Some((true, how(GrantScope::Once, false))),
            Some((true, how(GrantScope::Run, true))),
            Some((true, how(GrantScope::Deny, false))),
            Some((true, Ending::Expired)),
            Some((true, Ending::Superseded)),
            None,
            Some((false, how(GrantScope::Deny, false))),
        ];
        let read = |id| found.get(id).map(|e| (e.command, e.how));
        assert_eq!(ids.iter().map(read).collect::<Vec<_>>(), wanted);
        assert_eq!(found.len(), 6, "not one that waits, nor one that's gone");
        let ends = |kind: &str| !matches!(kind, "approval.requested" | "approval.edited");
        for event in events.iter().filter(|e| e.kind.starts_with("approval.")) {
            let id = event.data["id"].as_i64().unwrap();
            let said = event.data.get("ended").cloned();
            let wanted = found.get(&id).filter(|_| ends(&event.kind));
            assert_eq!(said, wanted.map(|e| json!(e)), "{}", event.kind);
        }
    }

    /// A page of a chat is read with it: one bad row can't hide the rest.
    #[tokio::test]
    async fn an_ask_that_doesnt_read_keeps_no_other_from_being_read() {
        let (_dir, store) = store().await;
        let (found, _) = store
            .write(5, |tx| {
                insert_run(tx, "r")?;
                for key in ["answer", "ask", "fine"] {
                    let id = ask(tx, permission(key, &asking()))?.id;
                    answer(tx, id, &answered(GrantScope::Once), "you")?;
                }
                for (column, key) in [("resolution", "answer"), ("payload", "ask")] {
                    let spoil = format!("UPDATE approvals SET {column} = '7' WHERE call_key = ?1");
                    tx.conn().execute(&spoil, [key])?;
                }
                ended_of(tx.conn(), &[1, 2, 3])
            })
            .await
            .unwrap();
        assert_eq!(found.into_keys().collect::<Vec<_>>(), [3]);
    }
}
