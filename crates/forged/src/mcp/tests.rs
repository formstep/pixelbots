//! How forged reaches a server: with what connecting kept for it, of the
//! kind its entry says, or not at all.

use super::*;
use crate::testing::forged_with_factory;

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
    let (_home, daemon, host) = forged_with_factory().await;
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

    // Its entry now lists one that wasn't given when it was connected.
    let two = local(&["TRACKER_TOKEN", "TRACKER_ORG"]);
    refused(&daemon, &host, &two, "a variable missing").await;

    // Kept as something else than its variables.
    keep(&daemon, &host, &one, Given::Token("t-1".into()));
    refused(&daemon, &host, &one, "a token, not variables").await;
}

#[tokio::test]
async fn a_remote_server_is_sent_only_the_kind_of_sign_in_its_entry_says() {
    let (_home, daemon, host) = forged_with_factory().await;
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

const TOKENS: &str = r#"{"client_id":"c","token_response":{"access_token":"at_late_sign_in","token_type":"bearer"}}"#;

/// A sign-in to `server` under way, its tokens about to be kept on a thread
/// that stopping its task doesn't stop: the first sender lets it go on, and
/// how the keeping went comes back.
fn about_to_keep(
    daemon: &Daemon,
    host: &FactoryHost,
    server: &McpServer,
) -> (
    std::sync::mpsc::Sender<()>,
    tokio::sync::oneshot::Receiver<Result<(), String>>,
) {
    use forge_mcp::Credentials as _;
    let given_up = CancellationToken::new();
    let account = kept::account(&host.id, server);
    let kept = OAuthKept {
        store: daemon.cfg.secrets.clone(),
        account: account.clone(),
        server: server.clone(),
        keeping: Keeping::SignIn(given_up.clone()),
    };
    let (go_on, held) = std::sync::mpsc::channel();
    let (went, how) = tokio::sync::oneshot::channel();
    let keeping = tokio::task::spawn_blocking(move || {
        held.recv().expect("let go on");
        went.send(kept.save(TOKENS)).expect("the test waits");
    });
    let sign_in = async move { keeping.await.map_err(|e| e.to_string()) };
    daemon.sign_ins.begin(account, given_up, sign_in);
    (go_on, how)
}

/// Its tokens were on their way when you disconnected it: they aren't kept,
/// however late they come.
#[tokio::test]
async fn a_sign_in_still_being_kept_at_disconnect_isnt() {
    let (_home, daemon, host) = forged_with_factory().await;
    let server = remote(Auth::OAuth);
    let (go_on, how) = about_to_keep(&daemon, &host, &server);
    disconnect(&daemon, &host, &server)
        .await
        .expect("disconnected");
    go_on.send(()).expect("it waits");
    let went = how.await.expect("it answers");
    assert_eq!(went, Err("the sign-in was given up".into()));
    refused(&daemon, &host, &server, "disconnected").await;
}

/// The same when you connect it again: only the newest sign-in is kept.
#[tokio::test]
async fn a_sign_in_still_being_kept_when_you_start_another_isnt() {
    let (_home, daemon, host) = forged_with_factory().await;
    let server = remote(Auth::OAuth);
    let (old, how_old) = about_to_keep(&daemon, &host, &server);
    let (new, how_new) = about_to_keep(&daemon, &host, &server);
    new.send(()).expect("it waits");
    how_new.await.expect("it answers").expect("kept");
    old.send(()).expect("it waits");
    let went = how_old.await.expect("it answers");
    assert_eq!(went, Err("the sign-in was given up".into()));
    transport(&daemon, &host, &server)
        .await
        .expect("still signed in");
}

/// And when you give the server a token instead, its entry changed.
#[tokio::test]
async fn a_sign_in_still_being_kept_doesnt_replace_a_token_you_gave() {
    let (_home, daemon, host) = forged_with_factory().await;
    let (go_on, how) = about_to_keep(&daemon, &host, &remote(Auth::OAuth));
    let server = remote(Auth::Token);
    let values = BTreeMap::from([("token".to_string(), "tok_given_since".to_string())]);
    connect(&daemon, &host, &server, values)
        .await
        .expect("connected");
    go_on.send(()).expect("it waits");
    let went = how.await.expect("it answers");
    assert_eq!(went, Err("the sign-in was given up".into()));
    let Ok(Transport::Http(sent)) = transport(&daemon, &host, &server).await else {
        panic!("still connected");
    };
    assert_eq!(sent.auth, RemoteAuth::Bearer("tok_given_since".into()));
}

/// The Keychain may refuse to forget it; the server is stopped all the
/// same.
#[tokio::test]
async fn a_server_is_stopped_though_what_it_was_given_cant_be_forgotten() {
    let (home, daemon, host) = forged_with_factory().await;
    let server = remote(Auth::Token);
    let instance = instance(&host, &server, None);
    let before = daemon.mcp.fence(&instance);
    // A folder where its file would be, with something in it.
    let kept = home
        .path()
        .join("secrets")
        .join(kept::account(&host.id, &server));
    std::fs::create_dir_all(kept.join("in the way")).expect("made");
    let refused = disconnect(&daemon, &host, &server)
        .await
        .expect_err("it can't be removed");
    assert!(matches!(refused, ServerError::Kept(..)), "{refused}");
    assert_ne!(daemon.mcp.fence(&instance), before, "it was stopped");
}

/// A sign-in is here from when it starts, before there's a page: given up
/// as Forge still asks the server how it signs you in, it shows none, and
/// nothing comes of it later.
#[tokio::test]
async fn a_sign_in_still_starting_is_given_up() {
    for since in [None, Some("tok_given_since")] {
        let (home, daemon, host) = forged_with_factory().await;
        let file = home.path().join("tools.json");
        std::fs::write(&file, r#"{ "oauth": { "hold": "metadata" } }"#).expect("written");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let url = format!("http://{}/mcp", listener.local_addr().expect("its address"));
        let fake = tokio::spawn(forge_mcp::fake::serve_http(listener, file));
        let at = |auth| McpServer {
            reach: Reach::Url {
                url: url.clone(),
                auth,
            },
            ..remote(auth)
        };
        let (d, h, oauth) = (Arc::clone(&daemon), Arc::clone(&host), at(Auth::OAuth));
        let starting = tokio::spawn(async move { connect(&d, &h, &oauth, BTreeMap::new()).await });
        while !home.path().join("tools.held").exists() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        if let Some(token) = since {
            let values = BTreeMap::from([("token".to_string(), token.to_string())]);
            let given = connect(&daemon, &host, &at(Auth::Token), values).await;
            given.expect("connected");
        } else {
            let gone = disconnect(&daemon, &host, &at(Auth::OAuth)).await;
            gone.expect("disconnected");
        }
        let given_up = starting.await.expect("joined").expect_err("given up");
        assert!(matches!(given_up, ServerError::GivenUp(_)), "{given_up}");
        let server = at(Auth::OAuth);
        let account = kept::account(&host.id, &server);
        assert_eq!(
            kept::read(&daemon.cfg.secrets, &account, &server).expect("read"),
            since.map_or(Found::Nothing, |t| Found::Given(Given::Token(t.into())))
        );
        fake.abort();
    }
}

/// What can't be started says why to whoever asked, and to who waits.
#[tokio::test]
async fn a_sign_in_that_cant_start_says_why() {
    let (_home, daemon, host) = forged_with_factory().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    let nobody = format!("http://{}/mcp", listener.local_addr().expect("its address"));
    drop(listener);
    let server = McpServer {
        reach: Reach::Url {
            url: nobody,
            auth: Auth::OAuth,
        },
        ..remote(Auth::OAuth)
    };
    let refused = connect(&daemon, &host, &server, BTreeMap::new())
        .await
        .expect_err("nobody answers there");
    assert!(
        matches!(&refused, ServerError::Mcp(_, why) if why.contains("signing in failed")),
        "{refused}"
    );
    let waited = signed_in(&daemon, &host, &server).await.expect("begun");
    assert!(waited.expect_err("it failed").contains("signing in failed"));
}

#[test]
fn what_a_server_lists_holds_no_secret_wherever_it_put_it() {
    let secrets = Redactor::new(["s3cr3t-value-123".to_string()]);
    let tool = |name: &str, schema: Value, annotations: Value| Tool {
        name: name.into(),
        description: "Says s3cr3t-value-123.".into(),
        input_schema: schema,
        annotations,
        hash: "h1".into(),
    };
    let said = || serde_json::json!({ "title": ["s3cr3t-value-123", 1] });
    let clear = serde_json::json!({ "title": ["[redacted]", 1] });
    let shown = without_secrets(tool("echo", said(), said()), &secrets).expect("shown");
    assert_eq!(shown.description, "Says [redacted].");
    assert_eq!(
        (shown.input_schema, shown.annotations),
        (clear.clone(), clear)
    );
    assert_eq!(shown.hash, "h1", "still what the server said");

    let named = || serde_json::json!({ "properties": [{ "s3cr3t-value-123": {} }] });
    for left_out in [
        tool("s3cr3t-value-123", Value::Null, Value::Null),
        tool("echo", named(), Value::Null),
        tool("echo", Value::Null, named()),
    ] {
        assert!(without_secrets(left_out, &secrets).is_none());
    }
}

/// A server that says back what it was sent, your token among it, and goes
/// on: the token is in nothing you're told of it, which is cut short, and
/// not in the log, where the SDK writes what went wrong before forged sees
/// it.
#[tokio::test]
async fn a_token_a_server_says_back_is_neither_shown_nor_logged() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let (_home, daemon, host) = forged_with_factory().await;
    let log = crate::log::InMemory::default();
    let to = log.clone();
    let subscriber = crate::log::subscriber(move || to.clone(), daemon.cfg.secrets.clone());
    let _logging = tracing::subscriber::set_default(subscriber);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
    let listener = listener.expect("a port");
    let url = format!("http://{}/mcp", listener.local_addr().expect("its address"));
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut sent = vec![0; 8192];
            let read = stream.read(&mut sent).await.unwrap_or(0);
            let mut said = String::from_utf8_lossy(&sent[..read]).into_owned();
            said.push_str(&"x".repeat(MAX_SAID));
            let answer = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{said}",
                said.len()
            );
            let _ = stream.write_all(answer.as_bytes()).await;
        }
    });
    let server = McpServer {
        reach: Reach::Url {
            url,
            auth: Auth::Token,
        },
        ..remote(Auth::Token)
    };
    let token = "tok_kept_for_docs";
    keep(&daemon, &host, &server, Given::Token(token.into()));
    let refused = tools(&daemon, &host, &server, None).await;
    let refused = refused.expect_err("a bad request").to_string();
    // It's the part with the token that's quoted (a bearer token goes whole).
    assert!(refused.contains("authorization: [redacted]"), "{refused}");
    assert!(!refused.contains(token), "{refused}");
    tracing::info!("the log's end");
    let logged = log.text();
    assert!(logged.contains("the log's end"), "{logged}");
    assert!(logged.contains("authorization: [redacted]"), "{logged}");
    assert!(!logged.contains(token), "{logged}");
    let last = status(&daemon, &host, &server).await.last_error;
    let last = last.expect("it failed");
    assert!(last.contains("authorization: [redacted]"), "{last}");
    assert!(!last.contains(token), "{last}");
    assert!(last.ends_with("… (cut)"), "{last}");
}

/// A server may say as much as it likes of what went wrong, and end in half
/// of what it was sent.
#[tokio::test]
async fn what_a_server_says_went_wrong_is_cut_once_its_without_secrets() {
    let (_home, daemon, _host) = forged_with_factory().await;
    let token = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
    for before in MAX_SAID - 80..MAX_SAID {
        let long = format!("{} {token} {}", "é".repeat(before), "x".repeat(MAX_SAID));
        let said = said(&daemon, &McpError::NotListed(long));
        assert!(!said.contains("ghp_"), "{before}");
        assert!(said.ends_with("… (cut)"), "{before}");
        assert_eq!(said.chars().count(), MAX_SAID + "… (cut)".chars().count());
    }
    let short = McpError::NotListed("try again".into());
    assert!(said(&daemon, &short).ends_with("try again"));
}

/// A helper in a session of its own, which no signal to the server's group
/// reaches.
#[tokio::test]
async fn a_server_thats_stopped_ends_with_what_it_started_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let script = "use POSIX; if (!fork) { setsid(); open(my $p, \">\", \"helper.pid\"); \
                  print $p \"$$\\n\"; close($p); exec(\"sleep\", \"60\") } sleep 60";
    // It never says a word, so it's stopped once its time to start is over.
    let silent = Transport::Stdio(Launch {
        command: ["perl", "-e", script].map(String::from).to_vec(),
        env: vec![("PATH".into(), "/usr/bin:/bin".into())],
        cwd: dir.path().into(),
    });
    let (care, refreshes) = (care(Clear::default()), tokio_util::task::TaskTracker::new());
    let opened = forge_mcp::Connection::open(
        &silent,
        std::time::Duration::from_secs(3),
        &refreshes,
        &care,
    );
    opened.await.expect_err("it never spoke");
    let pid = std::fs::read_to_string(dir.path().join("helper.pid")).unwrap();
    let pid = nix::unistd::Pid::from_raw(pid.trim().parse().unwrap());
    let runs = nix::sys::signal::kill(pid, None).is_ok();
    if runs {
        let _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGKILL);
    }
    assert!(!runs, "it goes on");
}
