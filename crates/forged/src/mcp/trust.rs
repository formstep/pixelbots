//! Your OK for an MCP server's tools (spec §11): bots are offered only the
//! versions of its tools you OK'd, of the server as `mcp/servers.toml` has
//! it, so a new server, a tool that says something new and an entry that
//! now points somewhere else all wait for you. Listing a server's tools
//! asks about the rest, once for each set: an ask you turned down isn't
//! asked again until the set changes.

use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_approval_notice, post_notice};
use forge_core::approval::{
    ApprovalKind, ApprovalStatus, Ask, Closed, McpToolAsked, McpToolsAsk, Notice,
};
use forge_core::config::McpServer;
use forge_mcp::Tool;
use forge_store::approvals::{self, NewApproval};
use forge_store::mcp::{self as stored, StoredTool};
use forge_store::{Connection, StoreError, Tx, channels};
use serde_json::Value;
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
/// asked about them; if that fails you're told, as nothing else waits for
/// you then.
pub fn list_okd(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, server: McpServer) {
    let (listing, host) = (Arc::clone(daemon), Arc::clone(host));
    daemon.in_background(async move {
        let Err(e) = super::tools(&listing, &host, &server, None).await else {
            return;
        };
        tracing::warn!(server = %server.id, error = %e, "an OK'd server's tools weren't listed");
        if let Err(e) = tell_unlisted(&listing, &host, &server).await {
            tracing::warn!(server = %server.id, error = %e, "you weren't told of it");
        }
    });
}

/// Say that `server`'s tools couldn't be listed, in Forge's words alone:
/// `forge mcp test` shows you the server's own.
async fn tell_unlisted(
    daemon: &Daemon,
    host: &FactoryHost,
    server: &McpServer,
) -> Result<(), StoreError> {
    let id = &server.id;
    let text = format!(
        "Forge couldn't list the tools of the MCP server `{id}`, so bots have none of them. \
         `forge mcp test {id}` says why, and asks you about them once it works."
    );
    let notice_id = daemon.ids.new_uuid().to_string();
    host.write(daemon.now_ms(), move |tx| {
        channels::ensure(tx, CHANNEL, "factory")?;
        post_notice(tx, &notice_id, CHANNEL, &text, None)
    })
    .await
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
        schema: laid_out(&tool.input_schema),
        changed: false,
    }
}

/// How many times longer than it's listed a schema may be laid out.
const MOST_LAID_OUT: usize = 4;

/// `schema` over several lines, to read. One nested so deep that the blanks
/// before its lines would be most of it stays as it's listed: an ask is
/// kept, and sent to whoever lists asks.
fn laid_out(schema: &Value) -> String {
    let listed = schema.to_string();
    let mut page = vec![0; MOST_LAID_OUT * listed.len()];
    let mut left = page.as_mut_slice();
    if serde_json::to_writer_pretty(&mut left, schema).is_err() {
        return listed; // the page is full
    }
    let left = left.len();
    page.truncate(page.len() - left);
    String::from_utf8(page).unwrap_or(listed)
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

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::config::{Instances, Reach};
    use forge_core::ids::Slug;
    use std::time::{Duration, Instant};

    /// What a server lists is bounded, and so is what's kept of it.
    #[test]
    fn a_schema_is_laid_out_to_read_unless_that_makes_it_far_longer() {
        let mut deep = serde_json::json!(vec![0; 1_000]);
        for _ in 0..100 {
            deep = serde_json::json!([deep]);
        }
        for (schema, reads) in [
            (serde_json::json!({}), "{}".to_string()),
            (
                serde_json::json!({ "a": [0] }),
                "{\n  \"a\": [\n    0\n  ]\n}".into(),
            ),
            (deep.clone(), deep.to_string()),
        ] {
            assert_eq!(laid_out(&schema), reads);
        }
    }

    fn alive(pid: i32) -> bool {
        nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok()
    }

    /// A listing under way as forged stops ends with it, and so does the
    /// server it was starting: nothing forged started outlives it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_listing_under_way_ends_with_forged_and_its_server_too() {
        let (home, daemon, host) = crate::testing::forged_with_factory().await;
        // A server that never answers: it's started, and waited for.
        let pid_file = home.path().join("server.pid");
        let server = McpServer {
            id: Slug::new("silent").expect("a slug"),
            reach: Reach::Command {
                command: vec![
                    "/bin/sh".into(),
                    "-c".into(),
                    format!("echo $$ > '{}'; exec sleep 30", pid_file.display()),
                ],
                secrets: Vec::new(),
            },
            env: Vec::new(),
            instances: Instances::Shared,
        };
        list_okd(&daemon, &host, server);
        let mut pid = None;
        for _ in 0..200 {
            pid = std::fs::read_to_string(&pid_file)
                .ok()
                .and_then(|p| p.trim().parse::<i32>().ok());
            if pid.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        let pid = pid.expect("the server started");
        let began = Instant::now();
        daemon.drain(Duration::ZERO).await;
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "forged waited for the listing"
        );
        for _ in 0..200 {
            if !alive(pid) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(!alive(pid), "the server a listing started outlived forged");
        // And none is started once forged stops.
        list_okd(
            &daemon,
            &host,
            McpServer {
                id: Slug::new("later").expect("a slug"),
                reach: Reach::Command {
                    command: vec![
                        "/bin/sh".into(),
                        "-c".into(),
                        format!("touch '{}'", home.path().join("later").display()),
                    ],
                    secrets: Vec::new(),
                },
                env: Vec::new(),
                instances: Instances::Shared,
            },
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(
            !home.path().join("later").exists(),
            "started as forged stopped"
        );
    }
}
