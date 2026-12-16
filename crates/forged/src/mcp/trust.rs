//! Your OK for an MCP server's tools (spec §11): bots are offered only the
//! versions of its tools you OK'd, of the server as `mcp/servers.toml` has
//! it, so a new server, a tool that says something new and an entry that
//! now points somewhere else all wait for you. Listing a server's tools
//! asks about the rest, once for each set: an ask you turned down isn't
//! asked again until the set changes.

use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_approval_notice};
use forge_core::approval::{
    ApprovalKind, ApprovalStatus, Ask, Closed, McpToolAsked, McpToolsAsk, Notice,
};
use forge_core::config::McpServer;
use forge_mcp::Tool;
use forge_store::approvals::{self, NewApproval};
use forge_store::mcp::{self as stored, StoredTool};
use forge_store::{Connection, StoreError, Tx, channels};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// Where asks about tools are posted.
const CHANNEL: &str = "all";

/// The hash of `server`'s entry: an OK is for the entry as it was.
pub fn entry(server: &McpServer) -> String {
    forge_mcp::hash(&serde_json::json!(server))
}

/// The tools of `server` bots may be offered: the versions you OK'd.
pub fn offered(conn: &Connection, server: &McpServer) -> Result<Vec<StoredTool>, StoreError> {
    stored::offered(conn, server.id.as_str(), &entry(server))
}

/// Ask you about each of `servers` you haven't OK'd as its entry is now,
/// by its entry alone: a server isn't started for bots before you OK it
/// (spec §11), and nothing else would tell you of one that's new. An ask
/// about it that's open, or that you turned down, isn't asked again.
pub async fn ask_new(
    daemon: &Daemon,
    host: &FactoryHost,
    servers: &[McpServer],
) -> Result<(), StoreError> {
    let asks: Vec<McpToolsAsk> = servers
        .iter()
        .map(|s| McpToolsAsk {
            server: s.id.to_string(),
            reach: super::reach(s),
            settings: s.settings(),
            entry: entry(s),
            known: false,
            tools: Vec::new(),
        })
        .collect();
    let new = |c: &Connection, ask: &McpToolsAsk| {
        Ok::<_, StoreError>(stored::trusted_server(c, &ask.server)?.as_ref() != Some(&ask.entry))
    };
    let checking = asks.clone();
    let any = host
        .store
        .read(move |c| {
            for ask in &checking {
                if new(c, ask)? {
                    return Ok(true);
                }
            }
            Ok(false)
        })
        .await?;
    if !any {
        return Ok(());
    }
    let notice_ids: Vec<String> = asks
        .iter()
        .map(|_| daemon.ids.new_uuid().to_string())
        .collect();
    host.write(daemon.now_ms(), move |tx| {
        for (ask, notice_id) in asks.iter().zip(&notice_ids) {
            if new(tx.conn(), ask)? {
                raise(tx, ask, notice_id)?;
            }
        }
        Ok(())
    })
    .await
}

/// After you OK a server by its entry alone, list its tools, so you're
/// asked about them.
pub fn list_okd(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, server: McpServer) {
    let (daemon, host) = (Arc::clone(daemon), Arc::clone(host));
    tokio::spawn(async move {
        if let Err(e) = super::tools(&daemon, &host, &server, None).await {
            tracing::warn!(server = %server.id, error = %e, "an OK'd server's tools weren't listed");
        }
    });
}

/// Ask you about `server`'s tools as just listed, unless you OK'd every
/// one, or were asked about these already and the ask is open or you
/// turned it down. An open ask about another set is closed: this one takes
/// its place.
pub async fn ask_about(
    daemon: &Daemon,
    host: &FactoryHost,
    server: &McpServer,
    tools: &[Tool],
) -> Result<(), StoreError> {
    let listed: Vec<McpToolAsked> = tools.iter().map(asked).collect();
    let (id, reach, entry) = (server.id.to_string(), super::reach(server), entry(server));
    let settings = server.settings();
    let notice_id = daemon.ids.new_uuid().to_string();
    host.write(daemon.now_ms(), move |tx| {
        let known = stored::trusted_server(tx.conn(), &id)?.as_deref() == Some(entry.as_str());
        let trusted: HashMap<String, Option<String>> = stored::tools(tx.conn(), &id)?
            .into_iter()
            .map(|t| (t.name, t.trusted))
            .collect();
        let asking: Vec<McpToolAsked> = listed
            .into_iter()
            .filter_map(|mut tool| {
                let before = trusted.get(&tool.name).cloned().flatten();
                if known && before.as_deref() == Some(tool.hash.as_str()) {
                    return None;
                }
                tool.changed = before.is_some_and(|b| b != tool.hash);
                Some(tool)
            })
            .collect();
        let ask = McpToolsAsk {
            server: id,
            reach,
            settings,
            entry,
            known,
            tools: asking,
        };
        raise(tx, &ask, &notice_id)
    })
    .await
}

/// A tool as the ask shows it: all the model would be shown of it.
fn asked(tool: &Tool) -> McpToolAsked {
    let arguments = tool.input_schema["properties"]
        .as_object()
        .map(|p| p.keys().cloned().collect())
        .unwrap_or_default();
    McpToolAsked {
        name: tool.name.clone(),
        hash: tool.hash.clone(),
        description: tool.description.clone(),
        arguments,
        schema: serde_json::to_string_pretty(&tool.input_schema).unwrap_or_default(),
        changed: false,
    }
}

/// The versions an ask is about: the server's entry and its tools.
fn set(ask: &McpToolsAsk) -> (&str, BTreeSet<(&str, &str)>) {
    let tools = ask.tools.iter().map(|t| (t.name.as_str(), t.hash.as_str()));
    (ask.entry.as_str(), tools.collect())
}

/// Whether `earlier` asked what `ask` would: the same versions, or, for
/// an ask about the server alone, anything about the same entry.
fn same(earlier: &McpToolsAsk, ask: &McpToolsAsk) -> bool {
    if ask.server_only() {
        earlier.entry == ask.entry
    } else {
        set(earlier) == set(ask)
    }
}

/// Ask `ask`, closing open asks about the server's other versions; with
/// nothing to ask (no tool of a server you OK'd), close them all.
fn raise(tx: &mut Tx<'_>, ask: &McpToolsAsk, notice_id: &str) -> Result<(), StoreError> {
    let nothing = ask.known && ask.tools.is_empty();
    let mut asked_already = false;
    for status in [ApprovalStatus::Pending, ApprovalStatus::Rejected] {
        for earlier in approvals::of_kind(tx.conn(), ApprovalKind::McpTools, status)? {
            let Ask::McpTools(about) = &earlier.ask else {
                continue;
            };
            if about.server != ask.server {
                continue;
            }
            if !nothing && same(about, ask) {
                asked_already = true;
            } else if status == ApprovalStatus::Pending {
                approvals::close(tx, earlier.id, Closed::Superseded, "forge")?;
            }
        }
    }
    if asked_already || nothing {
        return Ok(());
    }
    channels::ensure(tx, CHANNEL, "factory")?;
    let approval = approvals::ask(
        tx,
        NewApproval {
            ask: &Ask::McpTools(ask.clone()),
            run_id: None,
            call_key: None,
            requested_by: "forge",
            channel: Some(CHANNEL),
        },
    )?;
    let (server, count) = (&ask.server, ask.tools.len());
    let tools = if count == 1 { "tool" } else { "tools" };
    let what = if ask.server_only() {
        format!(
            "The MCP server `{server}` (`{}`) is new, or its entry in mcp/servers.toml changed; \
             Forge doesn't start it for bots until you OK it, and then asks about its tools",
            ask.reach
        )
    } else if ask.known {
        format!(
            "The MCP server `{server}` has {count} new or changed {tools}; bots aren't offered \
             them until you OK them"
        )
    } else {
        format!(
            "The MCP server `{server}` (`{}`) isn't one you've OK'd as mcp/servers.toml has it; \
             bots aren't offered its {count} {tools} until you do",
            ask.reach
        )
    };
    let id = approval.id;
    let text = format!("{what} (approval {id}).");
    let about = Notice::Asks { id, what };
    post_approval_notice(tx, notice_id, CHANNEL, &text, None, "factory", &about)
}
