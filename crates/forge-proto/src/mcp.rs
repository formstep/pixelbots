//! `mcp.*`: the factory's MCP servers (spec §11), as `forge mcp` and
//! `/doctor` show them, and connecting them (`/connect`); and the ask to
//! OK a server's tools before bots are offered them.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `mcp.tools`, `mcp.test`, `mcp.connect_wait` and `mcp.disconnect`: one
/// of the factory's servers.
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
    /// What `/connect` gives it.
    pub connect: McpConnect,
    /// Whether it's connected on this Mac: always, for a server that
    /// needs nothing.
    pub connected: bool,
}

/// What `/connect` gives a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "names")]
pub enum McpConnect {
    /// Nothing: it lets forged in as it is.
    Nothing,
    /// An OAuth sign-in, in your browser.
    SignIn,
    /// A remote server's bearer token.
    Token,
    /// A local server's variables, such as its API key.
    Values(Vec<String>),
}

/// `mcp.connect`: give a server what it needs, kept on this Mac. `values`
/// holds `token` for a token, or each variable a local server gets; a
/// sign-in takes none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpConnectParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub server: String,
    #[serde(default)]
    pub values: BTreeMap<String, String>,
}

/// `mcp.connect`'s reply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpConnectReply {
    /// For a sign-in, the page to sign in on; forged waits for you to
    /// finish there (`mcp.connect_wait`).
    pub sign_in: Option<String>,
}

/// One of a server's tools, as it listed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
    /// The hash of everything the model is shown of it.
    pub hash: String,
    /// Whether bots may be offered it: you OK'd this version of it.
    pub offered: bool,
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

/// An MCP server's tools that bots aren't offered until you OK them.
///
/// Every tool of a server you haven't OK'd as `mcp/servers.toml` now has
/// it, else the ones new or changed since (spec §11). Without tools, a
/// server you haven't OK'd that Forge hasn't started: its tools are asked
/// about once you OK it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpToolsAsk {
    pub server: String,
    /// Its command line or address.
    pub reach: String,
    /// The rest of its entry, a line each (`env = ["SSH_AUTH_SOCK"]`),
    /// which an OK covers too.
    pub settings: Vec<String>,
    /// Whether you OK'd the server as its entry now is.
    pub known: bool,
    pub tools: Vec<McpToolAsked>,
}

impl McpToolsAsk {
    /// Whether it asks about the server alone, before it's started.
    pub fn server_only(&self) -> bool {
        !self.known && self.tools.is_empty()
    }
}

/// A tool asked about: all the model would be shown of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpToolAsked {
    pub name: String,
    pub description: String,
    /// Its arguments' names.
    pub arguments: Vec<String>,
    /// Its input schema as JSON, as the model is given it.
    pub schema: String,
    /// Whether you OK'd another version of it.
    pub changed: bool,
}
