//! `mcp.*` (spec §11): the factory's MCP servers, how each is now, and
//! their tools.

use super::{Failure, host, loaded};
use crate::daemon::Daemon;
use crate::mcp;
use forge_core::config::{Instances, McpServer};
use forge_proto::{
    FactoryParams, McpServerInfo, McpServerParams, McpTestReport, McpToolInfo, code,
};
use std::time::Instant;

/// Every server in `mcp/servers.toml`, with how its shared instance is.
pub async fn servers(daemon: &Daemon, p: FactoryParams) -> Result<Vec<McpServerInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let mut infos = Vec::new();
    for server in loaded.factory.mcp.values() {
        let status = daemon.mcp.status(&mcp::instance(&host, server, None)).await;
        infos.push(McpServerInfo {
            id: server.id.to_string(),
            reach: mcp::reach(server),
            instances: match server.instances {
                Instances::Shared => "shared",
                Instances::PerRun => "per-run",
            }
            .into(),
            running: status.running,
            tools: status.tools.and_then(|n| u32::try_from(n).ok()),
            last_error: status.last_error,
        });
    }
    Ok(infos)
}

fn server(loaded: &crate::host::Loaded, id: &str) -> Result<McpServer, Failure> {
    loaded
        .factory
        .mcp
        .values()
        .find(|s| s.id.as_str() == id)
        .cloned()
        .ok_or_else(|| {
            Failure::new(
                code::NOT_FOUND,
                format!("there's no server `{id}` in mcp/servers.toml"),
            )
        })
}

/// A server's tools, as it lists them now.
pub async fn tools(daemon: &Daemon, p: McpServerParams) -> Result<Vec<McpToolInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let server = server(&loaded, &p.server)?;
    let tools = mcp::tools(daemon, &host, &server, None)
        .await
        .map_err(|e| Failure::new(code::CONFLICT, format!("`{}`: {e}", server.id)))?;
    Ok(tools
        .into_iter()
        .map(|t| McpToolInfo {
            name: t.name,
            description: t.description,
            hash: t.hash,
        })
        .collect())
}

/// Start a server if it isn't running and list its tools: whether it
/// works, and why not.
pub async fn test(daemon: &Daemon, p: McpServerParams) -> Result<McpTestReport, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let server = server(&loaded, &p.server)?;
    let started = Instant::now();
    let listed = mcp::tools(daemon, &host, &server, None).await;
    let took_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(match listed {
        Ok(tools) => McpTestReport {
            ok: true,
            tools: u32::try_from(tools.len()).unwrap_or(u32::MAX),
            took_ms,
            error: None,
        },
        Err(e) => McpTestReport {
            ok: false,
            tools: 0,
            took_ms,
            error: Some(e.to_string()),
        },
    })
}
