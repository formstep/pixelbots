//! A run's own conversation with the model (spec §7.4, §15.2).
//!
//! The messages it started with, each model turn and each tool result. A
//! resumed run continues from exactly this, not from the channel as it is now.

use crate::{Result, StoreError, Tx};
use forge_core::run::MessageRole;
use rusqlite::{Connection, params};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunMessage {
    pub seq: i64,
    pub role: MessageRole,
    pub content: String,
    /// The tool calls of an assistant turn, as JSON.
    pub tool_calls: Option<String>,
    /// The call a tool result answers.
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct NewRunMessage<'a> {
    pub role: MessageRole,
    pub content: &'a str,
    pub tool_calls: Option<&'a str>,
    pub tool_call_id: Option<&'a str>,
}

/// Append a message to the run's conversation; returns its number.
pub fn append(tx: &mut Tx<'_>, run_id: &str, m: NewRunMessage<'_>) -> Result<i64> {
    let seq: i64 = tx.conn().query_row(
        "SELECT COALESCE(MAX(seq), 0) + 1 FROM run_messages WHERE run_id = ?1",
        [run_id],
        |r| r.get(0),
    )?;
    tx.conn().execute(
        "INSERT INTO run_messages (run_id, seq, role, content, tool_calls, tool_call_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            run_id,
            seq,
            m.role.as_str(),
            m.content,
            m.tool_calls,
            m.tool_call_id,
            tx.now_ms()
        ],
    )?;
    Ok(seq)
}

/// The run's conversation, in order.
pub fn list(conn: &Connection, run_id: &str) -> Result<Vec<RunMessage>> {
    let mut st = conn.prepare_cached(
        "SELECT seq, role, content, tool_calls, tool_call_id
         FROM run_messages WHERE run_id = ?1 ORDER BY seq",
    )?;
    let rows = st.query_map([run_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, Option<String>>(4)?,
        ))
    })?;
    rows.map(|row| {
        let (seq, role, content, tool_calls, tool_call_id) = row?;
        let role = MessageRole::parse(&role)
            .ok_or_else(|| StoreError::Corrupt(format!("unknown message role `{role}`")))?;
        Ok(RunMessage {
            seq,
            role,
            content,
            tool_calls,
            tool_call_id,
        })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};

    #[tokio::test]
    async fn messages_keep_their_order_per_run() {
        let (_dir, store) = store().await;
        store
            .write(2, |tx| {
                insert_run(tx, "a")?;
                insert_run(tx, "b")?;
                for (run, role, content) in [
                    ("a", MessageRole::System, "be brief"),
                    ("a", MessageRole::Assistant, ""),
                    ("b", MessageRole::User, "hi"),
                ] {
                    let calls = (role == MessageRole::Assistant).then_some("[{\"id\":\"c1\"}]");
                    append(
                        tx,
                        run,
                        NewRunMessage {
                            role,
                            content,
                            tool_calls: calls,
                            tool_call_id: None,
                        },
                    )?;
                }
                append(
                    tx,
                    "a",
                    NewRunMessage {
                        role: MessageRole::Tool,
                        content: "done",
                        tool_calls: None,
                        tool_call_id: Some("c1"),
                    },
                )
            })
            .await
            .unwrap();
        let a = store.read(|c| list(c, "a")).await.unwrap();
        let roles: Vec<MessageRole> = a.iter().map(|m| m.role).collect();
        assert_eq!(
            roles,
            [
                MessageRole::System,
                MessageRole::Assistant,
                MessageRole::Tool
            ]
        );
        assert_eq!(a.iter().map(|m| m.seq).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(a[1].tool_calls.as_deref(), Some("[{\"id\":\"c1\"}]"));
        assert_eq!(a[2].tool_call_id.as_deref(), Some("c1"));
        assert_eq!(store.read(|c| list(c, "b")).await.unwrap().len(), 1);
    }
}
