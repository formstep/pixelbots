//! `forge mcp`: the factory's MCP servers (spec §11), how each is now, and
//! their tools.

use clap::Subcommand;
use forge::Client;
use forge_proto::{
    FactoryParams, McpServerInfo, McpServerParams, McpTestReport, McpToolInfo, method,
};

#[derive(Subcommand)]
pub enum McpCommand {
    /// The servers in `mcp/servers.toml`, and whether each is running.
    Servers,
    /// A server's tools, as it lists them now (it starts if it isn't
    /// running).
    Tools { server: String },
    /// Start a server and list its tools, to see that it works.
    Test { server: String },
}

pub async fn mcp(
    client: &Client,
    factory: Option<String>,
    command: McpCommand,
) -> anyhow::Result<()> {
    match command {
        McpCommand::Servers => {
            let servers: Vec<McpServerInfo> = client
                .call(method::MCP_SERVERS, FactoryParams { factory })
                .await?;
            if servers.is_empty() {
                println!("No MCP servers: list them in mcp/servers.toml.");
            }
            for s in servers {
                println!("{}", server_line(&s));
            }
        }
        McpCommand::Tools { server } => {
            let params = McpServerParams { factory, server };
            let tools: Vec<McpToolInfo> = client.call(method::MCP_TOOLS, params).await?;
            for t in tools {
                println!("{}  {}", t.name, t.description);
            }
        }
        McpCommand::Test { server } => {
            let params = McpServerParams {
                factory,
                server: server.clone(),
            };
            let report: McpTestReport = client.call(method::MCP_TEST, params).await?;
            match report.error {
                None => println!(
                    "✓ {server} works: {} tools, in {} ms",
                    report.tools, report.took_ms
                ),
                Some(why) => anyhow::bail!("{server} doesn't work: {why}"),
            }
        }
    }
    Ok(())
}

/// A server as listed: `● github  npx -y … · shared · 12 tools`.
fn server_line(s: &McpServerInfo) -> String {
    let mark = if s.running { "●" } else { "○" };
    let tools = s.tools.map(|n| format!(" · {n} tools")).unwrap_or_default();
    let error = s
        .last_error
        .as_ref()
        .map(|e| format!("\n    last failed: {e}"))
        .unwrap_or_default();
    format!(
        "{mark} {}  {} · {}{tools}{error}",
        s.id, s.reach, s.instances
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_line_says_where_it_is_and_how_it_is() {
        let mut s = McpServerInfo {
            id: "github".into(),
            reach: "npx -y server-github".into(),
            instances: "shared".into(),
            running: true,
            tools: Some(12),
            last_error: None,
        };
        assert_eq!(
            server_line(&s),
            "● github  npx -y server-github · shared · 12 tools"
        );
        s.running = false;
        s.tools = None;
        s.last_error = Some("it didn't start: GITHUB_TOKEN isn't set".into());
        assert_eq!(
            server_line(&s),
            "○ github  npx -y server-github · shared\n    last failed: it didn't start: \
             GITHUB_TOKEN isn't set"
        );
    }
}
