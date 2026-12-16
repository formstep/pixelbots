//! The factories' MCP servers, as forged runs them (spec §11): how each is
//! reached, from `mcp/servers.toml` and this Mac, and its tools, as listed
//! and kept with their hashes.

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::platform::login_env;
use forge_core::config::{Instances, McpServer, Reach};
use forge_mcp::{Instance, Launch, McpError, Remote, Tool, Transport};
use forge_store::mcp::{self as stored, Listed};

/// The instance of `server` a run uses: its factory's shared one, or the
/// run's own for a server that keeps state.
pub fn instance(host: &FactoryHost, server: &McpServer, run: Option<&str>) -> Instance {
    Instance {
        server: server.id.to_string(),
        factory: host.id.clone(),
        run: match server.instances {
            Instances::Shared => None,
            Instances::PerRun => run.map(str::to_string),
        },
    }
}

/// How forged reaches `server`. A local one gets the basic variables of
/// your login environment and the ones its entry lists, nothing else, and
/// starts in a folder of Forge's, not a project's.
pub async fn transport(daemon: &Daemon, server: &McpServer) -> Transport {
    match &server.reach {
        Reach::Command(command) => {
            let login = daemon.login_env().await;
            Transport::Stdio(Launch {
                command: command.clone(),
                env: login_env::for_command(&login, &server.env),
                cwd: daemon.cfg.data_dir.join("mcp"),
            })
        }
        Reach::Url(url) => Transport::Http(Remote {
            url: url.clone(),
            token: None,
        }),
    }
}

/// The server's tools, as it lists them now, kept with their hashes so a
/// change to one is noticed.
pub async fn tools(
    daemon: &Daemon,
    host: &FactoryHost,
    server: &McpServer,
    run: Option<&str>,
) -> Result<Vec<Tool>, McpError> {
    let instance = instance(host, server, run);
    let transport = transport(daemon, server).await;
    let tools = daemon.mcp.tools(&instance, &transport).await?;
    let rows: Vec<(String, String, String)> = tools
        .iter()
        .map(|t| {
            let json = serde_json::json!({
                "description": t.description,
                "inputSchema": t.input_schema,
                "annotations": t.annotations,
            });
            (t.name.clone(), t.hash.clone(), json.to_string())
        })
        .collect();
    let id = server.id.to_string();
    let recorded = host
        .store
        .write(daemon.now_ms(), move |tx| {
            let listed: Vec<Listed<'_>> = rows
                .iter()
                .map(|(name, hash, json)| Listed { name, hash, json })
                .collect();
            stored::record(tx, &id, &listed)
        })
        .await;
    if let Err(e) = recorded {
        tracing::warn!(server = %server.id, error = %e, "the server's tools weren't kept");
    }
    Ok(tools)
}

/// Where a server's entry is shown: its command line or its address.
pub fn reach(server: &McpServer) -> String {
    match &server.reach {
        Reach::Command(command) => command.join(" "),
        Reach::Url(url) => url.clone(),
    }
}
