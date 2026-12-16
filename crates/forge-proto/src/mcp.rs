//! `mcp.*`: the factory's MCP servers (spec §11), as `forge mcp` and
//! `/doctor` show them.

use serde::{Deserialize, Serialize};

/// `mcp.tools` and `mcp.test`: one of the factory's servers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpServerParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub server: String,
}

/// A server in `mcp/servers.toml`, and how it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpServerInfo {
    pub id: String,
    /// Its command line, or its address.
    pub reach: String,
    /// `shared`, or `per-run` for a server each run gets its own of.
    pub instances: String,
    /// Whether its shared instance is running.
    pub running: bool,
    /// How many tools it listed last.
    pub tools: Option<u32>,
    /// Why it last failed, since it last worked.
    pub last_error: Option<String>,
}

/// One of a server's tools, as it listed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
    /// The hash of everything the model is shown of it.
    pub hash: String,
}

/// `mcp.test`: whether the server starts and lists its tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpTestReport {
    pub ok: bool,
    /// How many tools it listed.
    pub tools: u32,
    pub took_ms: u64,
    /// Why it failed, if it did.
    pub error: Option<String>,
}
