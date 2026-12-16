//! `mcp/servers.toml`: the MCP servers a factory's bots may use, set up once
//! for the factory, without secrets (spec §11).

use super::{Issues, read_toml};
use crate::config::{Bot, is_credential_name};
use crate::ids::Slug;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The file, as written.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ServersToml {
    pub server: Vec<ServerToml>,
}

/// One `[[server]]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerToml {
    pub id: Slug,
    /// A local server: the program forged starts, and its arguments.
    #[serde(default)]
    pub command: Option<Vec<String>>,
    /// A remote server's address, over Streamable HTTP.
    #[serde(default)]
    pub url: Option<String>,
    /// Variables a local server gets from your login environment; nothing
    /// else of it is passed on.
    #[serde(default)]
    pub env: Vec<String>,
    #[serde(default)]
    pub instances: Instances,
}

/// How many instances of a server run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Instances {
    /// One, which the factory's runs share.
    #[default]
    Shared,
    /// One for each run that uses it, for a server that keeps state
    /// between calls; it stops when the run ends.
    PerRun,
}

/// A server, checked.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct McpServer {
    pub id: Slug,
    pub reach: Reach,
    /// See [`ServerToml::env`].
    pub env: Vec<String>,
    pub instances: Instances,
}

/// Where a server is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Reach {
    Command(Vec<String>),
    Url(String),
}

const FILE: &str = "mcp/servers.toml";

/// The factory's servers by id, every problem recorded in `issues`; a
/// factory without the file has none.
pub(super) fn load(
    root: &Path,
    files: super::Files<'_>,
    issues: &mut Issues,
) -> BTreeMap<Slug, McpServer> {
    let file: ServersToml = read_toml(root, files, FILE, issues).unwrap_or_default();
    check(file, issues)
}

fn check(file: ServersToml, issues: &mut Issues) -> BTreeMap<Slug, McpServer> {
    let mut servers = BTreeMap::new();
    for (n, s) in file.server.into_iter().enumerate() {
        let at = format!("server[{n}] (`{}`)", s.id);
        if servers.contains_key(&s.id) {
            issues.push(FILE, format!("{at}: the id is used twice"));
            continue;
        }
        let reach = match (s.command, s.url) {
            (Some(command), None) if command.first().is_some_and(|p| !p.is_empty()) => {
                Reach::Command(command)
            }
            (Some(_), None) => {
                issues.push(FILE, format!("{at}: command is empty"));
                continue;
            }
            (None, Some(url)) if url.starts_with("https://") || url.starts_with("http://") => {
                if !s.env.is_empty() {
                    issues.push(FILE, format!("{at}: env is for a local server (command)"));
                }
                Reach::Url(url)
            }
            (None, Some(url)) => {
                issues.push(FILE, format!("{at}: url `{url}` isn't an http(s) address"));
                continue;
            }
            _ => {
                issues.push(FILE, format!("{at}: give it a command or a url, not both"));
                continue;
            }
        };
        for name in &s.env {
            if is_credential_name(name) {
                issues.push(
                    FILE,
                    format!(
                        "{at}: env `{name}` looks like a credential; a server never gets one \
                         from your shell"
                    ),
                );
            }
        }
        servers.insert(
            s.id.clone(),
            McpServer {
                id: s.id,
                reach,
                env: s.env,
                instances: s.instances,
            },
        );
    }
    servers
}

/// A bot's `permissions.mcp` rule must name one of the factory's servers.
pub(super) fn check_rules(
    bots: &BTreeMap<Slug, Bot>,
    servers: &BTreeMap<Slug, McpServer>,
    issues: &mut Issues,
) {
    for (id, bot) in bots {
        for (n, rule) in bot.config.permissions.mcp.iter().enumerate() {
            if !servers.contains_key(&rule.server) {
                issues.push(
                    format!("bots/{id}/bot.toml"),
                    format!(
                        "permissions.mcp[{n}]: `{}` isn't a server in {FILE}",
                        rule.server
                    ),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(text: &str) -> (BTreeMap<Slug, McpServer>, Vec<String>) {
        let mut issues = Issues::default();
        let file: ServersToml = toml::from_str(text).expect("parses");
        let servers = check(file, &mut issues);
        (servers, issues.0.into_iter().map(|i| i.message).collect())
    }

    #[test]
    fn a_server_is_local_or_remote_and_says_how_many_run() {
        let (servers, issues) = checked(
            r#"
            [[server]]
            id = "github"
            command = ["npx", "-y", "@modelcontextprotocol/server-github"]
            env = ["NODE_OPTIONS"]

            [[server]]
            id = "db"
            command = ["db-mcp"]
            instances = "per-run"

            [[server]]
            id = "sentry"
            url = "https://mcp.sentry.dev/mcp"
            "#,
        );
        assert_eq!(issues, Vec::<String>::new());
        let github = &servers[&Slug::new("github").expect("a slug")];
        assert_eq!(github.instances, Instances::Shared);
        assert_eq!(github.env, ["NODE_OPTIONS"]);
        assert!(matches!(&github.reach, Reach::Command(c) if c[0] == "npx"));
        assert_eq!(
            servers[&Slug::new("db").expect("a slug")].instances,
            Instances::PerRun
        );
        assert_eq!(
            servers[&Slug::new("sentry").expect("a slug")].reach,
            Reach::Url("https://mcp.sentry.dev/mcp".into())
        );
    }

    #[test]
    fn a_bots_mcp_rule_names_one_of_the_factorys_servers() {
        use super::super::tests::{FORGE, PO, factory, messages};
        let bot = PO.replace(
            "[permissions]",
            "[permissions]
mcp = [{ server = \"github\", tools = [\"get_issue\"], mode = \"always\" }, \
             { server = \"jira\", mode = \"ask\" }]",
        );
        let dir = factory(&[
            ("forge.toml", FORGE),
            ("bots/product-owner/bot.toml", &bot),
            ("bots/product-owner/system.md", "Cards."),
            (
                "skills/grill-me/SKILL.md",
                "---\nname: grill-me\ndescription: Ask hard questions.\n---\n",
            ),
            (
                "mcp/servers.toml",
                "[[server]]\nid = \"github\"\ncommand = [\"gh-mcp\"]\n",
            ),
        ]);
        assert_eq!(
            messages(&dir),
            [
                "bots/product-owner/bot.toml: permissions.mcp[1]: `jira` isn't a server in \
              mcp/servers.toml"
            ]
        );
    }

    #[test]
    fn a_server_that_cant_be_reached_or_would_get_a_credential_is_refused() {
        let (servers, issues) = checked(
            r#"
            [[server]]
            id = "both"
            command = ["a"]
            url = "https://a.example/mcp"

            [[server]]
            id = "neither"

            [[server]]
            id = "empty"
            command = []

            [[server]]
            id = "ftp"
            url = "ftp://a.example"

            [[server]]
            id = "remote-env"
            url = "https://a.example/mcp"
            env = ["LANG"]

            [[server]]
            id = "leaky"
            command = ["a"]
            env = ["GITHUB_TOKEN"]

            [[server]]
            id = "leaky"
            command = ["b"]
            "#,
        );
        assert_eq!(
            issues,
            [
                "server[0] (`both`): give it a command or a url, not both",
                "server[1] (`neither`): give it a command or a url, not both",
                "server[2] (`empty`): command is empty",
                "server[3] (`ftp`): url `ftp://a.example` isn't an http(s) address",
                "server[4] (`remote-env`): env is for a local server (command)",
                "server[5] (`leaky`): env `GITHUB_TOKEN` looks like a credential; a server \
                 never gets one from your shell",
                "server[6] (`leaky`): the id is used twice",
            ]
        );
        assert_eq!(servers.len(), 2);
        let unknown = toml::from_str::<ServersToml>(
            "[[server]]\nid = \"a\"\ncommand = [\"a\"]\nsecret = \"x\"",
        );
        unknown.expect_err("unknown keys are an error");
    }
}
