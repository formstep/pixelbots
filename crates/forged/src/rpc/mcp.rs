//! `mcp.*` (spec §11): the factory's MCP servers, how each is now, their
//! tools, and connecting them (`/connect`).

use super::{Failure, host, loaded};
use crate::daemon::Daemon;
use crate::mcp::{self, ServerError};
use forge_core::config::{Instances, McpServer};
use forge_core::text::{Lines, marked};
use forge_proto::{
    FactoryParams, McpConnectParams, McpConnectReply, McpServerInfo, McpServerParams,
    McpTestReport, McpToolInfo, code,
};
use std::sync::Arc;
use std::time::Instant;

impl From<ServerError> for Failure {
    fn from(e: ServerError) -> Self {
        // It may quote the server, so what you wouldn't see is marked.
        Failure::new(code::CONFLICT, marked(&e.to_string(), Lines::Many))
    }
}

/// Every server in `mcp/servers.toml`, with how its shared instance is.
/// You connect one on these words, so what you wouldn't see in them is
/// marked.
pub async fn servers(daemon: &Daemon, p: FactoryParams) -> Result<Vec<McpServerInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let mut infos = Vec::new();
    for server in loaded.factory.mcp.values() {
        let status = daemon.mcp.status(&mcp::instance(&host, server, None)).await;
        infos.push(McpServerInfo {
            id: server.id.to_string(),
            reach: marked(&mcp::reach(server), Lines::One).into_owned(),
            instances: match server.instances {
                Instances::Shared => "shared",
                Instances::PerRun => "per-run",
            }
            .into(),
            running: status.running,
            tools: status.tools.and_then(|n| u32::try_from(n).ok()),
            last_error: status
                .last_error
                .map(|why| marked(&why, Lines::Many).into_owned()),
            connect: mcp::connects(server),
            connected: mcp::connected(daemon, &host, server),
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

/// A server's tools, as it lists them now, with a mark for each character
/// you wouldn't see.
pub async fn tools(daemon: &Daemon, p: McpServerParams) -> Result<Vec<McpToolInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let server = server(&loaded, &p.server)?;
    let tools = mcp::tools(daemon, &host, &server, None).await?;
    let listed = server.clone();
    let offered: Vec<(String, String)> = host
        .store
        .read(move |c| mcp::trust::offered(c, &listed))
        .await?
        .into_iter()
        .map(|t| (t.name, t.hash))
        .collect();
    Ok(tools
        .into_iter()
        .map(|t| McpToolInfo {
            offered: offered.contains(&(t.name.clone(), t.hash.clone())),
            name: marked(&t.name, Lines::One).into_owned(),
            description: marked(&t.description, Lines::Many).into_owned(),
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
            error: Some(marked(&e.to_string(), Lines::Many).into_owned()),
        },
    })
}

/// `/connect`: keep what a server needs on this Mac; for a sign-in, the
/// page to sign in on.
pub async fn connect(
    daemon: &Arc<Daemon>,
    p: McpConnectParams,
) -> Result<McpConnectReply, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let server = server(&loaded, &p.server)?;
    let sign_in = mcp::connect(daemon, &host, &server, p.values).await?;
    Ok(McpConnectReply { sign_in })
}

/// Wait for a sign-in `mcp.connect` started to finish.
pub async fn connect_wait(daemon: &Daemon, p: McpServerParams) -> Result<(), Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let server = server(&loaded, &p.server)?;
    match mcp::signed_in(daemon, &host, &server).await {
        Some(Ok(())) => Ok(()),
        Some(Err(why)) => Err(Failure::new(
            code::CONFLICT,
            marked(&format!("`{}`: {why}", server.id), Lines::Many),
        )),
        None => Err(Failure::new(
            code::NOT_FOUND,
            format!(
                "no sign-in to `{}` is under way: `/connect {}`",
                server.id, server.id
            ),
        )),
    }
}

/// Forget what this Mac keeps for a server, and stop it.
pub async fn disconnect(daemon: &Daemon, p: McpServerParams) -> Result<(), Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let server = server(&loaded, &p.server)?;
    Ok(mcp::disconnect(daemon, &host, &server).await?)
}
