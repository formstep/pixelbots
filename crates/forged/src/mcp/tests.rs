//! How forged reaches a server: with what `/connect` kept for it, of the
//! kind its entry says, or not at all.

use super::*;
use crate::daemon::DaemonConfig;

async fn daemon() -> (tempfile::TempDir, Arc<Daemon>, Arc<FactoryHost>) {
    let home = tempfile::tempdir().expect("a home");
    let cfg = DaemonConfig {
        login_env: Some(login_env::Env::from([(
            "PATH".to_string(),
            "/usr/bin:/bin".to_string(),
        )])),
        ..DaemonConfig::in_dir(home.path().to_path_buf())
    };
    let daemon = Daemon::start(cfg).await.expect("forged starts");
    let factory = home.path().join("acme");
    forge_testkit::write_factory(&factory);
    let host = daemon.register("acme", &factory).await.expect("registered");
    (home, daemon, host)
}

fn local(secrets: &[&str]) -> McpServer {
    McpServer {
        id: Slug::new("tracker").expect("a slug"),
        reach: Reach::Command {
            command: vec!["tracker-mcp".into()],
            secrets: secrets.iter().map(ToString::to_string).collect(),
        },
        env: Vec::new(),
        instances: Instances::Shared,
    }
}

fn remote(auth: Auth) -> McpServer {
    McpServer {
        id: Slug::new("docs").expect("a slug"),
        reach: Reach::Url {
            url: "https://docs.example/mcp".into(),
            auth,
        },
        env: Vec::new(),
        instances: Instances::Shared,
    }
}

fn keep(daemon: &Daemon, host: &FactoryHost, server: &McpServer, given: Given) {
    kept::write(
        &daemon.cfg.secrets,
        &kept::account(&host.id, server),
        server,
        given,
    )
    .expect("kept");
}

fn values(pairs: &[(&str, &str)]) -> Given {
    Given::Values(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect(),
    )
}

async fn refused(daemon: &Daemon, host: &FactoryHost, server: &McpServer, why: &str) {
    let refused = transport(daemon, host, server).await.expect_err(why);
    assert!(
        matches!(&refused, ServerError::NotConnected(id) if *id == server.id),
        "{why}: {refused}"
    );
}

#[tokio::test]
async fn a_local_server_gets_each_variable_its_entry_lists_or_doesnt_start() {
    let (_home, daemon, host) = daemon().await;
    let one = local(&["TRACKER_TOKEN"]);
    keep(&daemon, &host, &one, values(&[("TRACKER_TOKEN", "t-1")]));
    let Ok(Transport::Stdio(launch)) = transport(&daemon, &host, &one).await else {
        panic!("a local server, started");
    };
    assert!(
        launch
            .env
            .contains(&("TRACKER_TOKEN".to_string(), "t-1".to_string())),
        "{:?}",
        launch.env.iter().map(|(k, _)| k).collect::<Vec<_>>()
    );

    // Its entry now lists one `/connect` wasn't given.
    let two = local(&["TRACKER_TOKEN", "TRACKER_ORG"]);
    refused(&daemon, &host, &two, "a variable missing").await;

    // Kept as something else than its variables.
    keep(&daemon, &host, &one, Given::Token("t-1".into()));
    refused(&daemon, &host, &one, "a token, not variables").await;
}

#[tokio::test]
async fn a_remote_server_is_sent_only_the_kind_of_sign_in_its_entry_says() {
    let (_home, daemon, host) = daemon().await;
    let token = remote(Auth::Token);
    keep(&daemon, &host, &token, Given::Token("t-1".into()));
    let Ok(Transport::Http(sent)) = transport(&daemon, &host, &token).await else {
        panic!("a remote server");
    };
    assert_eq!(sent.auth, RemoteAuth::Bearer("t-1".into()));

    // The entry switched to OAuth: the token isn't sent as a sign-in.
    refused(&daemon, &host, &remote(Auth::OAuth), "a token for OAuth").await;

    // And back: a sign-in isn't sent as a token, nor variables as either.
    keep(&daemon, &host, &token, Given::OAuth("{}".into()));
    refused(&daemon, &host, &token, "a sign-in for a token").await;
    keep(&daemon, &host, &token, values(&[("TOKEN", "t-1")]));
    refused(&daemon, &host, &token, "variables for a token").await;
    refused(&daemon, &host, &remote(Auth::OAuth), "variables for OAuth").await;

    // One that needs nothing is sent nothing, whatever is kept.
    let Ok(Transport::Http(sent)) = transport(&daemon, &host, &remote(Auth::None)).await else {
        panic!("a remote server");
    };
    assert_eq!(sent.auth, RemoteAuth::None);
}
