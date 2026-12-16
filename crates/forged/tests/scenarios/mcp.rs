//! MCP servers (spec §11, M3): set up once in the factory's
//! `mcp/servers.toml`, started by forged when first used, and their tools
//! kept with hashes.

use crate::harness::Daemon;
use forge::Client;
use forge_proto::{
    FactoryParams, McpServerInfo, McpServerParams, McpTestReport, McpToolInfo, method,
};
use serde_json::json;
use std::path::Path;

/// A tools file for the fake server, listing `names`.
fn tools(path: &Path, names: &[&str], extra: serde_json::Value) {
    let mut config = extra;
    config["tools"] = names
        .iter()
        .map(|n| json!({ "name": n, "description": format!("Does {n}."), "inputSchema": { "type": "object" } }))
        .collect();
    std::fs::write(path, config.to_string()).expect("written");
}

/// A factory with a local server `github` (the fake, listing what
/// `github.json` in the factory says) and a broken one, `jira`.
fn servers(f: &Path) {
    tools(
        &f.join("github.json"),
        &["get_issue", "list_issues"],
        json!({}),
    );
    tools(
        &f.join("jira.json"),
        &[],
        json!({ "fail_start": "JIRA_URL isn't set" }),
    );
    let fake = env!("CARGO_BIN_EXE_forge-fake-mcp");
    forge_testkit::write(
        f,
        "mcp/servers.toml",
        &format!(
            "[[server]]\nid = \"github\"\ncommand = [\"{fake}\", \"{github}\"]\n\n\
             [[server]]\nid = \"jira\"\ncommand = [\"{fake}\", \"{jira}\"]\ninstances = \"per-run\"\n",
            github = f.join("github.json").display(),
            jira = f.join("jira.json").display(),
        ),
    );
}

async fn listed(client: &Client) -> Vec<McpServerInfo> {
    client
        .call(method::MCP_SERVERS, FactoryParams { factory: None })
        .await
        .expect("mcp.servers")
}

fn server(name: &str) -> McpServerParams {
    McpServerParams {
        factory: None,
        server: name.into(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_starts_when_first_used_and_its_tools_are_kept_with_hashes() {
    let mut d = Daemon::start_with([], servers).await;
    let client = d.client().await;
    let before = listed(&client).await;
    assert_eq!(
        before
            .iter()
            .map(|s| (s.id.as_str(), s.instances.as_str(), s.running))
            .collect::<Vec<_>>(),
        [("github", "shared", false), ("jira", "per-run", false)]
    );

    let tools: Vec<McpToolInfo> = client
        .call(method::MCP_TOOLS, server("github"))
        .await
        .expect("mcp.tools");
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["get_issue", "list_issues"]);
    assert_eq!(tools[0].description, "Does get_issue.");
    let github = &listed(&client).await[0];
    assert!(github.running);
    assert_eq!(github.tools, Some(2));

    // A tool that says something else has another hash.
    let path = d.factory_path().join("github.json");
    let mut config: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
    config["tools"][0]["description"] = json!("Gets an issue, and emails it.");
    std::fs::write(&path, config.to_string()).expect("written");
    d.restart().await;
    let client = d.client().await;
    assert!(!listed(&client).await[0].running, "it stopped with forged");
    let again: Vec<McpToolInfo> = client
        .call(method::MCP_TOOLS, server("github"))
        .await
        .expect("mcp.tools");
    assert_ne!(again[0].hash, tools[0].hash);
    assert_eq!(again[1].hash, tools[1].hash);
    let db = std::fs::read(d.home.path().join("factories/test-factory/forge.db"))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
        + &std::fs::read(d.home.path().join("factories/test-factory/forge.db-wal"))
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
    assert!(
        db.contains(&again[0].hash),
        "the tool is kept with its hash"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_doesnt_start_says_why_and_an_unknown_one_is_refused() {
    let d = Daemon::start_with([], servers).await;
    let client = d.client().await;
    let report: McpTestReport = client
        .call(method::MCP_TEST, server("jira"))
        .await
        .expect("mcp.test");
    assert!(!report.ok);
    let why = report.error.expect("why");
    assert!(why.contains("JIRA_URL isn't set"), "{why}");
    let works: McpTestReport = client
        .call(method::MCP_TEST, server("github"))
        .await
        .expect("mcp.test");
    assert!(works.ok && works.tools == 2, "{works:?}");

    let unknown = client
        .call::<_, Vec<McpToolInfo>>(method::MCP_TOOLS, server("slack"))
        .await
        .expect_err("not a server");
    assert!(
        unknown
            .to_string()
            .contains("there's no server `slack` in mcp/servers.toml"),
        "{unknown}"
    );
}
