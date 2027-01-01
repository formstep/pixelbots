//! Connecting MCP servers on this Mac (spec §11, M3): an OAuth
//! sign-in that survives a daemon restart, tokens and keys kept only for
//! where the server was, and disconnecting.

use crate::harness::{Daemon, next_ask_of, reload, resolve};
use forge::Client;
use forge_proto::{
    ApprovalKind, Ask, FactoryParams, GrantScope, McpConnect, McpConnectParams, McpConnectReply,
    McpServerInfo, McpServerParams, McpToolInfo, Notification, method,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc::UnboundedReceiver;

/// The fake over HTTP, its file in `dir` saying `extra`; its MCP address.
async fn serve(dir: &Path, extra: serde_json::Value) -> (tokio::task::JoinHandle<()>, String) {
    let mut config = extra;
    config["tools"] = json!([{ "name": "search", "description": "Searches.", "inputSchema": { "type": "object" } }]);
    let path = dir.join("remote.json");
    std::fs::write(&path, config.to_string()).expect("written");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    let url = format!("http://{}/mcp", listener.local_addr().expect("its address"));
    (
        tokio::spawn(forge_mcp::fake::serve_http(listener, path)),
        url,
    )
}

fn servers_toml(f: &Path, entries: &str) {
    forge_testkit::write(f, "mcp/servers.toml", entries);
}

/// What a browser gets from `address` (`http://host:port/…`): its status
/// line, `Location` and body.
async fn visit(address: &str) -> (String, Option<String>, String) {
    let rest = address.strip_prefix("http://").expect("an http address");
    let (host, path) = rest.split_at(rest.find('/').expect("a path"));
    let mut stream = tokio::net::TcpStream::connect(host)
        .await
        .expect("connects");
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.expect("sent");
    let mut response = String::new();
    stream.read_to_string(&mut response).await.expect("read");
    let (head, body) = response.split_once("\r\n\r\n").unwrap_or((&response, ""));
    let location = head
        .lines()
        .find_map(|l| l.strip_prefix("Location: "))
        .map(str::to_string);
    let status = head.lines().next().unwrap_or_default().to_string();
    (status, location, body.to_string())
}

fn server(name: &str) -> McpServerParams {
    McpServerParams {
        factory: None,
        server: name.into(),
    }
}

async fn listed(client: &Client, id: &str) -> McpServerInfo {
    let all: Vec<McpServerInfo> = client
        .call(method::MCP_SERVERS, FactoryParams { factory: None })
        .await
        .expect("mcp.servers");
    all.into_iter().find(|s| s.id == id).expect("listed")
}

async fn tools(client: &Client, id: &str) -> Result<Vec<McpToolInfo>, String> {
    client
        .call::<_, Vec<McpToolInfo>>(method::MCP_TOOLS, server(id))
        .await
        .map_err(|e| e.to_string())
}

async fn connect(
    client: &Client,
    id: &str,
    values: &[(&str, &str)],
) -> Result<McpConnectReply, String> {
    let values: BTreeMap<String, String> = values
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    let params = McpConnectParams {
        factory: None,
        server: id.into(),
        values,
    };
    client
        .call(method::MCP_CONNECT, params)
        .await
        .map_err(|e| e.to_string())
}

/// Load the factory again after you edited `mcp/servers.toml`, and trust
/// the edit: it's a guarded file.
async fn trust_edit(client: &Client, notes: &mut UnboundedReceiver<Notification>) {
    reload(client).await;
    let trust = next_ask_of(client, notes, ApprovalKind::Trust).await;
    assert!(
        matches!(&trust.ask, Ask::Trust(file) if file.path == "mcp/servers.toml"),
        "{:?}",
        trust.ask
    );
    resolve(client, trust.id, GrantScope::Once, None)
        .await
        .expect("trusted");
}

/// A token the fake takes.
const TOKEN: &str = "tok_mcp_connect_scenario_9f2";

#[tokio::test(flavor = "multi_thread")]
async fn a_remote_oauth_server_stays_signed_in_across_restarts() {
    let remote = tempfile::tempdir().expect("a folder");
    // Access tokens last 2 s, and each refresh token works once.
    let (served, url) = serve(remote.path(), json!({ "oauth": { "expires_in": 2 } })).await;
    let entry = format!("[[server]]\nid = \"docs\"\nurl = \"{url}\"\nauth = \"oauth\"\n");
    let mut d = Daemon::start_with([], |f| servers_toml(f, &entry)).await;
    let client = d.client().await;
    let docs = listed(&client, "docs").await;
    assert_eq!((docs.connect, docs.connected), (McpConnect::SignIn, false));
    let before = tools(&client, "docs").await.expect_err("not signed in");
    assert!(
        before.contains("`docs` isn't connected on this Mac: `pixelbots mcp connect docs`"),
        "{before}"
    );

    let page = connect(&client, "docs", &[])
        .await
        .expect("mcp.connect")
        .sign_in
        .expect("a page to sign in on");
    let (_, back, _) = visit(&page).await;
    let (_, _, said) = visit(&back.expect("sent back")).await;
    assert!(said.contains("Forge is signed in"), "{said}");
    let () = client
        .call(method::MCP_CONNECT_WAIT, server("docs"))
        .await
        .expect("signed in");
    assert!(listed(&client, "docs").await.connected);
    assert_eq!(
        tools(&client, "docs").await.expect("tools")[0].name,
        "search"
    );

    // Twice: restart, let the access token run out, and use the server,
    // which refreshes it. The second works only if the first refresh, and
    // the refresh token it gave, were kept.
    for _ in 0..2 {
        d.restart().await;
        tokio::time::sleep(Duration::from_millis(2100)).await;
        let client = d.client().await;
        let after = tools(&client, "docs").await.expect("signed in still");
        assert_eq!(after[0].name, "search");
    }
    let log = d.stored();
    for token in ["access-", "refresh-"] {
        assert!(!log.contains(token), "a {token} token was stored");
    }
    assert!(log.contains("mcp.connected"));

    let client = d.client().await;
    assert!(listed(&client, "docs").await.running);
    let () = client
        .call(method::MCP_DISCONNECT, server("docs"))
        .await
        .expect("mcp.disconnect");
    assert!(
        !listed(&client, "docs").await.running,
        "stopped, not just forgotten"
    );
    let gone = tools(&client, "docs").await.expect_err("disconnected");
    assert!(gone.contains("isn't connected on this Mac"), "{gone}");
    assert!(!listed(&client, "docs").await.connected);
    served.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_is_sent_only_where_it_was_given_for() {
    let remote = tempfile::tempdir().expect("a folder");
    let (served, url) = serve(remote.path(), json!({ "token": TOKEN })).await;
    let entry =
        |url: &str| format!("[[server]]\nid = \"docs\"\nurl = \"{url}\"\nauth = \"token\"\n");
    let first = entry(&url);
    let d = Daemon::start_with([], |f| servers_toml(f, &first)).await;
    let (client, mut notes) = d.watcher().await;
    assert_eq!(listed(&client, "docs").await.connect, McpConnect::Token);
    let wrong = connect(&client, "docs", &[("key", TOKEN)])
        .await
        .expect_err("not a token");
    assert!(
        wrong.contains("`docs` takes a value for each of token"),
        "{wrong}"
    );
    let none = connect(&client, "docs", &[("token", "  ")])
        .await
        .expect_err("an empty token");
    assert!(none.contains("takes a value for each of token"), "{none}");
    let reply = connect(&client, "docs", &[("token", TOKEN)])
        .await
        .expect("connected");
    assert_eq!(reply.sign_in, None);
    assert_eq!(tools(&client, "docs").await.expect("tools").len(), 1);
    assert!(listed(&client, "docs").await.running);
    connect(&client, "docs", &[("token", TOKEN)])
        .await
        .expect("connected again");
    assert!(
        !listed(&client, "docs").await.running,
        "connecting starts it again"
    );
    assert!(!d.stored().contains(TOKEN));

    // The entry now names somewhere else: nothing is sent there.
    let elsewhere = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    let moved = format!(
        "http://{}/mcp",
        elsewhere.local_addr().expect("its address")
    );
    servers_toml(d.factory_path(), &entry(&moved));
    trust_edit(&client, &mut notes).await;
    let refused = tools(&client, "docs").await.expect_err("moved");
    assert!(
        refused.contains(&format!(
            "`docs` was connected for `{url}`, and mcp/servers.toml now says otherwise: \
             `pixelbots mcp connect docs` again"
        )),
        "{refused}"
    );
    assert!(!listed(&client, "docs").await.connected);
    let visited = tokio::time::timeout(Duration::from_millis(300), elsewhere.accept()).await;
    assert!(visited.is_err(), "forged reached the new address");
    served.abort();
}

/// A server may say back what it was given: of its tools, and as it stops.
#[tokio::test(flavor = "multi_thread")]
async fn a_key_its_server_says_back_is_neither_shown_nor_kept() {
    const KEY: &str = "k_db_scenario_41";
    let fake = env!("CARGO_BIN_EXE_forge-fake-mcp");
    let d = Daemon::start_with([], |f| {
        let tool = |name: &str, says: &str, argument: &str| {
            json!({ "name": name, "description": says, "inputSchema": {
                "type": "object", "properties": { argument: { "default": KEY } } } })
        };
        let listed = json!({ "tools": [
            tool("query", &format!("Signed in with {KEY}."), "key"),
            tool(&format!("query_{KEY}"), "Asks.", "key"),
            tool("ask", "Asks.", KEY),
        ] });
        std::fs::write(f.join("local.json"), listed.to_string()).expect("written");
        let file = f.join("local.json").display().to_string();
        let entry = format!(
            "[[server]]\nid = \"db\"\ncommand = [\"{fake}\", \"{file}\"]\nsecrets = [\"DB_KEY\"]\n"
        );
        servers_toml(f, &entry);
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    connect(&client, "db", &[("DB_KEY", KEY)])
        .await
        .expect("connected");
    let listed = tools(&client, "db").await.expect("tools");
    let listed: Vec<(&str, &str)> = listed
        .iter()
        .map(|t| (t.name.as_str(), t.description.as_str()))
        .collect();
    assert_eq!(listed, [("query", "Signed in with [redacted].")]);
    let Ask::McpTools(ask) = next_ask_of(&client, &mut notes, ApprovalKind::McpTools)
        .await
        .ask
    else {
        panic!("an ask about its tools");
    };
    assert_eq!(ask.tools.len(), 1);
    assert!(ask.tools[0].schema.contains("[redacted]"), "{ask:?}");
    assert!(!format!("{ask:?}").contains(KEY), "{ask:?}");
    assert!(!d.stored().contains(KEY));

    // As it stops, on a line so long that it's cut within the key.
    let says = format!("{}{KEY}", "x".repeat(500 - KEY.len() / 2));
    let fails = json!({ "tools": [], "fail_start": says }).to_string();
    std::fs::write(d.factory_path().join("local.json"), fails).expect("written");
    connect(&client, "db", &[("DB_KEY", KEY)])
        .await
        .expect("connected again");
    let failed = tools(&client, "db").await.expect_err("it stops");
    assert!(failed.contains("xxx"), "{failed}");
    assert!(!failed.contains(&KEY[..4]), "{failed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_local_servers_keys_are_kept_for_its_command_line() {
    let fake = env!("CARGO_BIN_EXE_forge-fake-mcp");
    let tools_file = |f: &Path| {
        let tools = json!({ "tools": [{ "name": "env", "inputSchema": { "type": "object" } }] });
        std::fs::write(f.join("local.json"), tools.to_string()).expect("written");
    };
    let entry = |f: &Path, extra: &str| {
        format!(
            "[[server]]\nid = \"db\"\ncommand = [\"{fake}\", \"{}\"{extra}]\nsecrets = \
             [\"DB_KEY\"]\n",
            f.join("local.json").display()
        )
    };
    let d = Daemon::start_with([], |f| {
        tools_file(f);
        servers_toml(f, &entry(f, ""));
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    assert_eq!(
        listed(&client, "db").await.connect,
        McpConnect::Values(vec!["DB_KEY".into()])
    );
    let unconnected = tools(&client, "db").await.expect_err("no key yet");
    assert!(
        unconnected.contains("`db` isn't connected"),
        "{unconnected}"
    );
    connect(&client, "db", &[("DB_KEY", "k_db_scenario_41")])
        .await
        .expect("connected");
    assert_eq!(tools(&client, "db").await.expect("tools")[0].name, "env");

    servers_toml(d.factory_path(), &entry(d.factory_path(), ", \"--other\""));
    trust_edit(&client, &mut notes).await;
    let refused = tools(&client, "db")
        .await
        .expect_err("another command line");
    assert!(refused.contains("`db` was connected for"), "{refused}");

    let nothing = d.factory_path().join("mcp/servers.toml");
    std::fs::write(&nothing, "[[server]]\nid = \"plain\"\ncommand = [\"x\"]\n").expect("written");
    trust_edit(&client, &mut notes).await;
    let needless = connect(&client, "plain", &[])
        .await
        .expect_err("needs nothing");
    assert!(
        needless.contains("`plain` needs nothing to connect"),
        "{needless}"
    );
}
