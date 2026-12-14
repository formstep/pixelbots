//! MCP client for Forge. Built in milestone M3 (spec §19) on the official
//! Rust MCP SDK (`rmcp`): stdio and HTTP transports, OAuth tokens in the
//! Keychain, a supervisor that restarts crashed servers, and a tool cache whose
//! schema hashes let forged ask again when a server changes a tool.
//!
//! Until then this crate only holds the types the rest of Forge refers to.

use serde::{Deserialize, Serialize};

/// How forged reaches an MCP server, from `mcp/servers.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "transport", rename_all = "lowercase")]
pub enum ServerSpec {
    Stdio { command: Vec<String> },
    Http { url: String },
}
