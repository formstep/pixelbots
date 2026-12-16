//! MCP servers and their tools, as stored (spec §11).
//!
//! Each tool as its server listed it last, and the versions of servers and
//! tools you allowed. Rows are kept when a tool goes away, so if it comes
//! back changed it's asked about again.

use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

/// A tool as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed<'a> {
    pub name: &'a str,
    pub hash: &'a str,
    /// The tool as the server described it, as JSON.
    pub json: &'a str,
}

/// A tool as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredTool {
    pub name: String,
    /// The hash of the version listed last.
    pub hash: String,
    pub json: String,
    /// The hash of the version you allowed, if you allowed one.
    pub trusted: Option<String>,
    pub first_seen: i64,
    pub changed_at: i64,
}

/// Keep what a server listed: a tool seen first is added, and a tool whose
/// hash differs from last time is marked changed.
pub fn record(tx: &mut Tx<'_>, server: &str, tools: &[Listed<'_>]) -> Result<()> {
    let now = tx.now_ms();
    for tool in tools {
        tx.conn().execute(
            "INSERT INTO mcp_tools (server_id, tool_name, schema_hash, schema_json,
                 trusted_hash, first_seen, changed_at)
             VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?5)
             ON CONFLICT(server_id, tool_name) DO UPDATE SET
                 changed_at = CASE WHEN schema_hash = ?3 THEN changed_at ELSE ?5 END,
                 schema_hash = ?3, schema_json = ?4",
            params![server, tool.name, tool.hash, tool.json, now],
        )?;
    }
    Ok(())
}

/// A server's tools, as stored, by name.
pub fn tools(conn: &Connection, server: &str) -> Result<Vec<StoredTool>> {
    let mut stmt = conn.prepare(
        "SELECT tool_name, schema_hash, schema_json, trusted_hash, first_seen, changed_at
         FROM mcp_tools WHERE server_id = ?1 ORDER BY tool_name",
    )?;
    let rows = stmt.query_map([server], |r| {
        Ok(StoredTool {
            name: r.get(0)?,
            hash: r.get(1)?,
            json: r.get(2)?,
            trusted: r.get(3)?,
            first_seen: r.get(4)?,
            changed_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The hash of the version of a server's entry you allowed, if any.
pub fn trusted_server(conn: &Connection, server: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT trusted_hash FROM mcp_servers WHERE server_id = ?1",
            [server],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

/// You allowed a server's entry as it is (`hash`), and these versions of
/// its tools.
pub fn trust(tx: &mut Tx<'_>, server: &str, hash: &str, tools: &[(&str, &str)]) -> Result<()> {
    let now = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO mcp_servers (server_id, trusted_hash, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(server_id) DO UPDATE SET trusted_hash = ?2, updated_at = ?3",
        params![server, hash, now],
    )?;
    for (name, tool_hash) in tools {
        tx.conn().execute(
            "UPDATE mcp_tools SET trusted_hash = ?3 WHERE server_id = ?1 AND tool_name = ?2",
            params![server, name, tool_hash],
        )?;
    }
    let names: Vec<&str> = tools.iter().map(|(name, _)| *name).collect();
    tx.event(
        "mcp.trusted",
        &format!("mcp:{server}"),
        json!({ "server": server, "hash": hash, "tools": names }),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    #[tokio::test]
    async fn a_tool_is_kept_as_listed_and_marked_when_it_changes() {
        let (_dir, store) = store().await;
        let listed = |hash: &'static str| Listed {
            name: "get_issue",
            hash,
            json: "{}",
        };
        let at = |now: i64, hash: &'static str| {
            store.write(now, move |tx| record(tx, "github", &[listed(hash)]))
        };
        at(10, "h1").await.expect("written");
        at(20, "h1").await.expect("written");
        let tool = &store.read(|c| tools(c, "github")).await.expect("read")[0];
        assert_eq!(
            (tool.first_seen, tool.changed_at),
            (10, 10),
            "the same version"
        );
        assert_eq!(tool.trusted, None);

        store
            .write(30, |tx| trust(tx, "github", "s1", &[("get_issue", "h1")]))
            .await
            .expect("written");
        let server = store
            .read(|c| trusted_server(c, "github"))
            .await
            .expect("read");
        assert_eq!(server.as_deref(), Some("s1"));
        at(40, "h2").await.expect("written");
        let tool = &store.read(|c| tools(c, "github")).await.expect("read")[0];
        assert_eq!((tool.hash.as_str(), tool.changed_at), ("h2", 40));
        assert_eq!(
            tool.trusted.as_deref(),
            Some("h1"),
            "the version you allowed"
        );
        let none = store
            .read(|c| trusted_server(c, "jira"))
            .await
            .expect("read");
        assert_eq!(none, None);
    }
}
