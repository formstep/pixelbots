//! `mcp/servers.toml`: the MCP servers a factory's bots may use, set up once
//! for the factory, without secrets (spec §11).
//!
//! What a server needs to let forged in (a token, a sign-in, a local
//! server's keys) is given on each Mac with `/connect`, and kept there.

use super::{Issues, read_toml};
use crate::config::{Bot, McpRuleToml, is_credential_name};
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
    /// Variables a local server gets with values `/connect` asks you for,
    /// such as its API key.
    #[serde(default)]
    pub secrets: Vec<String>,
    /// How a remote server lets forged in.
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub instances: Instances,
}

/// How a remote server lets forged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Auth {
    /// It needs nothing.
    #[default]
    None,
    /// A bearer token, which `/connect` asks you for.
    Token,
    /// OAuth: `/connect` signs you in, in your browser.
    OAuth,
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpServer {
    pub id: Slug,
    pub reach: Reach,
    /// See [`ServerToml::env`].
    pub env: Vec<String>,
    pub instances: Instances,
}

/// Where a server is, and what `/connect` gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Reach {
    /// A local server, and the variables it gets from `/connect`.
    Command {
        command: Vec<String>,
        secrets: Vec<String>,
    },
    Url {
        url: String,
        auth: Auth,
    },
}

impl McpServer {
    /// What its entry says besides where it is, a line each as the file
    /// has it (`secrets = ["GITHUB_TOKEN"]`). With where it is, that's all
    /// an OK of the entry covers: every field is named here.
    pub fn settings(&self) -> Vec<String> {
        // Each field by name, the unused ones too: a new one doesn't compile
        // until it's shown here.
        let Self {
            id: _id,
            reach,
            env,
            instances,
        } = self;
        let list = |names: &[String]| {
            let quoted: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
            format!("[{}]", quoted.join(", "))
        };
        let given = match reach {
            Reach::Command {
                command: _command,
                secrets,
            } => format!("secrets = {}", list(secrets)),
            Reach::Url { url: _url, auth } => format!(
                "auth = \"{}\"",
                match auth {
                    Auth::None => "none",
                    Auth::Token => "token",
                    Auth::OAuth => "oauth",
                }
            ),
        };
        let instances = match instances {
            Instances::Shared => "shared",
            Instances::PerRun => "per-run",
        };
        vec![
            given,
            format!("env = {}", list(env)),
            format!("instances = \"{instances}\""),
        ]
    }

    /// Whether `/connect` has anything to give it.
    pub fn connects(&self) -> bool {
        match &self.reach {
            Reach::Command { secrets, .. } => !secrets.is_empty(),
            Reach::Url { auth, .. } => *auth != Auth::None,
        }
    }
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
                if s.auth != Auth::None {
                    issues.push(FILE, format!("{at}: auth is for a remote server (url)"));
                }
                check_secrets(&at, &s.secrets, &s.env, issues);
                Reach::Command {
                    command,
                    secrets: s.secrets,
                }
            }
            (Some(_), None) => {
                issues.push(FILE, format!("{at}: command is empty"));
                continue;
            }
            (None, Some(url)) if url.starts_with("https://") || url.starts_with("http://") => {
                if !s.env.is_empty() || !s.secrets.is_empty() {
                    issues.push(
                        FILE,
                        format!("{at}: env and secrets are for a local server (command)"),
                    );
                }
                if s.auth != Auth::None && !crate::address::keeps_secrets(&url) {
                    issues.push(
                        FILE,
                        format!(
                            "{at}: `{url}` isn't https, so a token sent to it could be read \
                             on the way"
                        ),
                    );
                }
                Reach::Url { url, auth: s.auth }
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
                         from your shell (list it in secrets)"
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

/// A local server's `secrets` are variable names, each given once and not
/// also passed on from your shell.
fn check_secrets(at: &str, secrets: &[String], env: &[String], issues: &mut Issues) {
    for (n, var) in secrets.iter().enumerate() {
        let well_formed = var
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !well_formed {
            issues.push(FILE, format!("{at}: `{var}` isn't a variable name"));
        } else if secrets[..n].contains(var) || env.contains(var) {
            issues.push(FILE, format!("{at}: `{var}` is given twice"));
        }
    }
}

/// Each bot's `permissions.mcp` rules, checked as [`check_rules`] does.
pub(super) fn check_bots_rules(
    bots: &BTreeMap<Slug, Bot>,
    servers: &BTreeMap<Slug, McpServer>,
    issues: &mut Issues,
) {
    for (id, bot) in bots {
        let file = format!("bots/{id}/bot.toml");
        check_rules(
            &file,
            "permissions.mcp",
            &bot.config.permissions.mcp,
            servers,
            issues,
        );
    }
}

/// An `mcp` rule, a bot's or a policy's, must name one of the factory's
/// servers, and each tool it names must be a name.
pub(super) fn check_rules(
    file: &str,
    key: &str,
    rules: &[McpRuleToml],
    servers: &BTreeMap<Slug, McpServer>,
    issues: &mut Issues,
) {
    for (n, rule) in rules.iter().enumerate() {
        if !servers.contains_key(&rule.server) {
            issues.push(
                file,
                format!("{key}[{n}]: `{}` isn't a server in {FILE}", rule.server),
            );
        }
        if rule.tools.iter().any(|t| t.trim().is_empty()) {
            issues.push(file, format!("{key}[{n}]: a tool's name is empty"));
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
            secrets = ["GITHUB_PERSONAL_ACCESS_TOKEN"]

            [[server]]
            id = "db"
            command = ["db-mcp"]
            instances = "per-run"

            [[server]]
            id = "sentry"
            url = "https://mcp.sentry.dev/mcp"
            auth = "oauth"

            [[server]]
            id = "linear"
            url = "https://mcp.linear.app/mcp"
            auth = "token"

            [[server]]
            id = "docs"
            url = "http://localhost:4000/mcp"
            auth = "token"
            "#,
        );
        assert_eq!(issues, Vec::<String>::new());
        let server = |s: &str| &servers[&Slug::new(s).expect("a slug")];
        let github = server("github");
        assert_eq!(github.instances, Instances::Shared);
        assert_eq!(github.env, ["NODE_OPTIONS"]);
        assert_eq!(
            github.reach,
            Reach::Command {
                command: vec![
                    "npx".into(),
                    "-y".into(),
                    "@modelcontextprotocol/server-github".into()
                ],
                secrets: vec!["GITHUB_PERSONAL_ACCESS_TOKEN".into()],
            }
        );
        assert!(github.connects());
        assert_eq!(server("db").instances, Instances::PerRun);
        assert!(!server("db").connects());
        assert_eq!(
            server("sentry").reach,
            Reach::Url {
                url: "https://mcp.sentry.dev/mcp".into(),
                auth: Auth::OAuth
            }
        );
        assert!(server("linear").connects());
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
    fn a_policys_mcp_rule_only_caps_and_names_a_server_and_its_tools() {
        use super::super::tests::{FORGE, PO, factory, messages};
        let bot = PO.replace(
            "[permissions]",
            "[permissions]
mcp = [{ server = \"github\", tools = [\"\"], mode = \"always\" }]",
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
            (
                "policies/careful.toml",
                "mcp = [{ server = \"github\", mode = \"always\" }, \
                 { server = \"jira\", mode = \"never\" }, \
                 { server = \"github\", tools = [\"merge_pull_request\"], mode = \"never\" }]\n",
            ),
        ]);
        assert_eq!(
            messages(&dir),
            [
                "bots/product-owner/bot.toml: permissions.mcp[0]: a tool's name is empty",
                "policies/careful.toml: mcp[0]: a policy can only cap: use `ask` or `never`",
                "policies/careful.toml: mcp[1]: `jira` isn't a server in mcp/servers.toml",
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
            secrets = ["API_KEY"]

            [[server]]
            id = "leaky"
            command = ["a"]
            env = ["GITHUB_TOKEN"]

            [[server]]
            id = "leaky"
            command = ["b"]

            [[server]]
            id = "twice"
            command = ["a"]
            env = ["LANG"]
            auth = "token"
            secrets = ["API_KEY", "API_KEY", "LANG", "1X"]

            [[server]]
            id = "plain"
            url = "http://mcp.a.example/mcp"
            auth = "oauth"

            [[server]]
            id = "plain-token"
            url = "http://127.0.0.1.a.example:80/mcp"
            auth = "token"

            [[server]]
            id = "plain-open"
            url = "http://mcp.a.example/mcp"

            [[server]]
            id = "here"
            url = "http://[::1]:4000/mcp"
            auth = "oauth"

            [[server]]
            id = "masked"
            url = 'http://evil.example\@127.0.0.1/mcp'
            auth = "token"
            "#,
        );
        assert_eq!(
            issues,
            [
                "server[0] (`both`): give it a command or a url, not both",
                "server[1] (`neither`): give it a command or a url, not both",
                "server[2] (`empty`): command is empty",
                "server[3] (`ftp`): url `ftp://a.example` isn't an http(s) address",
                "server[4] (`remote-env`): env and secrets are for a local server (command)",
                "server[5] (`leaky`): env `GITHUB_TOKEN` looks like a credential; a server \
                 never gets one from your shell (list it in secrets)",
                "server[6] (`leaky`): the id is used twice",
                "server[7] (`twice`): auth is for a remote server (url)",
                "server[7] (`twice`): `API_KEY` is given twice",
                "server[7] (`twice`): `LANG` is given twice",
                "server[7] (`twice`): `1X` isn't a variable name",
                "server[8] (`plain`): `http://mcp.a.example/mcp` isn't https, so a token sent to \
                 it could be read on the way",
                "server[9] (`plain-token`): `http://127.0.0.1.a.example:80/mcp` isn't https, so \
                 a token sent to it could be read on the way",
                "server[12] (`masked`): `http://evil.example\\@127.0.0.1/mcp` isn't https, so \
                 a token sent to it could be read on the way",
            ]
        );
        assert_eq!(servers.len(), 8);
        let unknown = toml::from_str::<ServersToml>(
            "[[server]]\nid = \"a\"\ncommand = [\"a\"]\nsecret = \"x\"",
        );
        unknown.expect_err("unknown keys are an error");
        let token = toml::from_str::<ServersToml>(
            "[[server]]\nid = \"a\"\nurl = \"https://a\"\ntoken = \"A_TOKEN\"",
        );
        token.expect_err("a token is given with /connect, never written here");
    }
}
