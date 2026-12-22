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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    #[test]
    fn a_server_says_how_its_reached_and_what_it_needs_from_you() {
        on_the_wire(
            &McpServerInfo {
                id: "github".into(),
                reach: "https://api.githubcopilot.com/mcp/".into(),
                instances: "one".into(),
                running: true,
                tools: Some(12),
                last_error: None,
                connect: McpConnect::Values(vec!["GITHUB_TOKEN".into()]),
                connected: false,
            },
            &json!({
                "id": "github", "reach": "https://api.githubcopilot.com/mcp/",
                "instances": "one", "running": true, "tools": 12, "last_error": null,
                "connect": { "kind": "values", "names": ["GITHUB_TOKEN"] }, "connected": false,
            }),
        );
        on_the_wire(
            &McpToolInfo {
                name: "create_issue".into(),
                description: "Open an issue.".into(),
                hash: "9f2c".into(),
                offered: true,
            },
            &json!({
                "name": "create_issue", "description": "Open an issue.", "hash": "9f2c",
                "offered": true,
            }),
        );
        on_the_wire(
            &McpTestReport {
                ok: false,
                tools: 0,
                took_ms: 1500,
                error: Some("it didn't answer".into()),
            },
            &json!({ "ok": false, "tools": 0, "took_ms": 1500, "error": "it didn't answer" }),
        );
    }

    /// A server is named by its id in the factory's files: where it is, and
    /// what it runs, are never the caller's to say.
    #[test]
    fn a_server_is_named_and_given_values_never_an_address_or_a_command() {
        on_the_wire(
            &McpServerParams {
                factory: None,
                server: "github".into(),
            },
            &json!({ "factory": null, "server": "github" }),
        );
        let bare: McpConnectParams = read(json!({ "server": "github" }));
        assert!(bare.values.is_empty());
        on_the_wire(
            &McpConnectParams {
                factory: None,
                server: "db".into(),
                values: [("DB_KEY".to_string(), "k".to_string())].into(),
            },
            &json!({ "factory": null, "server": "db", "values": { "DB_KEY": "k" } }),
        );
        for extra in ["url", "command", "args", "env", "token"] {
            let mut named = json!({ "server": "github" });
            named[extra] = json!("x");
            refused::<McpServerParams>(named.clone());
            refused::<McpConnectParams>(named);
        }
        on_the_wire(
            &McpConnectReply {
                sign_in: Some("https://github.com/login/oauth".into()),
            },
            &json!({ "sign_in": "https://github.com/login/oauth" }),
        );
    }

    #[test]
    fn an_ask_for_tools_lists_each_with_its_schema() {
        let ask = McpToolsAsk {
            server: "github".into(),
            reach: "npx -y github-mcp".into(),
            settings: vec!["GITHUB_TOKEN".into()],
            known: false,
            tools: vec![McpToolAsked {
                name: "create_issue".into(),
                description: "Open an issue.".into(),
                arguments: vec!["title".into(), "body".into()],
                schema: "{}".into(),
                changed: true,
            }],
        };
        on_the_wire(
            &ask,
            &json!({
                "server": "github", "reach": "npx -y github-mcp", "settings": ["GITHUB_TOKEN"],
                "known": false,
                "tools": [{
                    "name": "create_issue", "description": "Open an issue.",
                    "arguments": ["title", "body"], "schema": "{}", "changed": true,
                }],
            }),
        );
        assert!(!ask.server_only(), "it asks about a tool");
        let new_server = McpToolsAsk {
            tools: Vec::new(),
            ..ask.clone()
        };
        assert!(new_server.server_only());
        let known = McpToolsAsk {
            known: true,
            tools: Vec::new(),
            ..ask
        };
        assert!(
            !known.server_only(),
            "a server you allowed asks about its tools"
        );
    }
}
