//! Signing in to a remote server with OAuth, against the fake's own OAuth
//! server: the sign-in, the tokens kept, refreshing them as they run out,
//! and what's refused. A test plays the browser.

use forge_mcp::{
    Clear, Connection, Credentials, Instance, Limits, McpError, Remote, RemoteAuth, SignIn,
    Supervisor, Transport,
};
use serde_json::{Map, Value, json};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::task::TaskTracker;

const LIMIT: Duration = Duration::from_secs(10);

/// A sign-in kept in memory, as forged keeps one in the Keychain.
#[derive(Debug, Default)]
struct Memory(Mutex<Option<String>>);

impl Memory {
    fn kept(&self) -> Option<String> {
        self.0.lock().expect("kept").clone()
    }
}

impl Credentials for Memory {
    fn key(&self) -> &'static str {
        "test/mcp/docs"
    }

    fn load(&self) -> Result<Option<String>, String> {
        Ok(self.kept())
    }

    fn save(&self, value: &str) -> Result<(), String> {
        *self.0.lock().expect("kept") = Some(value.to_string());
        Ok(())
    }

    fn clear(&self) -> Result<(), String> {
        *self.0.lock().expect("kept") = None;
        Ok(())
    }
}

/// The fake, serving `echo` and signing clients in with tokens that last
/// `expires_in` seconds; its MCP address.
async fn fake(expires_in: u64) -> (tempfile::TempDir, tokio::task::JoinHandle<()>, String) {
    fake_with(json!({ "expires_in": expires_in })).await
}

async fn fake_with(oauth: Value) -> (tempfile::TempDir, tokio::task::JoinHandle<()>, String) {
    let dir = tempfile::tempdir().expect("a folder");
    let config = dir.path().join("tools.json");
    say(&dir, &oauth);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    let url = format!("http://{}/mcp", listener.local_addr().expect("its address"));
    (
        dir,
        tokio::spawn(forge_mcp::fake::serve_http(listener, config)),
        url,
    )
}

/// Have the fake in `dir` sign clients in as `oauth` says, from now on.
fn say(dir: &tempfile::TempDir, oauth: &Value) {
    let tools = json!({
        "oauth": oauth,
        "tools": [{ "name": "echo", "description": "Says it back.", "inputSchema": { "type": "object" } }],
    });
    // Whole at once: the fake may be reading it.
    let next = dir.path().join("tools.next");
    std::fs::write(&next, tools.to_string()).expect("written");
    std::fs::rename(next, dir.path().join("tools.json")).expect("in place");
}

fn docs() -> Instance {
    Instance {
        server: "docs".into(),
        factory: "acme".into(),
        run: None,
    }
}

/// What a browser gets from `address`: its status line, `Location` and
/// body.
async fn visit(address: &str) -> (String, Option<String>, String) {
    let parsed = url::Url::parse(address).expect("an address");
    let host = format!(
        "{}:{}",
        parsed.host_str().expect("a host"),
        parsed.port().expect("a port")
    );
    let mut stream = tokio::net::TcpStream::connect(&host)
        .await
        .expect("connects");
    let target = &address[address.find(parsed.path()).expect("a path")..];
    let request = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.expect("sent");
    let mut response = String::new();
    stream.read_to_string(&mut response).await.expect("read");
    let (head, body) = response.split_once("\r\n\r\n").unwrap_or((&response, ""));
    let status = head.lines().next().unwrap_or_default().to_string();
    let location = head
        .lines()
        .find_map(|l| l.strip_prefix("Location: "))
        .map(str::to_string);
    (status, location, body.to_string())
}

fn signed_in(url: &str, kept: &Arc<Memory>) -> Transport {
    let credentials: Arc<dyn Credentials> = Arc::clone(kept) as Arc<dyn Credentials>;
    Transport::Http(Remote {
        url: url.to_string(),
        auth: RemoteAuth::OAuth(credentials),
    })
}

/// A connection whose refreshes nobody waits for.
async fn open(transport: &Transport) -> Result<Connection, McpError> {
    Connection::open(transport, LIMIT, &TaskTracker::new(), &Clear::default()).await
}

async fn echo(c: &Connection) -> Result<String, McpError> {
    let mut args = Map::new();
    args.insert("a".into(), json!(1));
    let called = c.call("echo", args, LIMIT).await?;
    Ok(format!("{:?}", called.content))
}

#[tokio::test]
async fn a_remote_server_signs_in_and_its_tokens_are_kept_and_refreshed() {
    let (_dir, served, url) = fake(2).await;
    let kept = Arc::new(Memory::default());
    let before = open(&signed_in(&url, &kept))
        .await
        .expect_err("not signed in yet");
    assert!(matches!(before, McpError::SignedOut), "{before}");

    let sign_in = SignIn::start(&url, Arc::clone(&kept) as Arc<dyn Credentials>, LIMIT)
        .await
        .expect("starts");
    let page = sign_in.url().to_string();
    assert!(
        page.starts_with(&url.replace("/mcp", "/authorize?")),
        "{page}"
    );
    let finished = tokio::spawn(sign_in.finish(LIMIT));
    let (status, back, _) = visit(&page).await;
    assert!(status.contains("302"), "{status}");
    let back = back.expect("sent back");
    assert!(back.starts_with("http://127.0.0.1:"), "{back}");
    let (status, _, said) = visit(&back).await;
    assert!(status.contains("200"), "{status}");
    assert!(said.contains("Forge is signed in"), "{said}");
    finished.await.expect("joined").expect("signed in");
    let first = kept.kept().expect("kept");
    assert!(first.contains("access-"), "{first}");

    let c = open(&signed_in(&url, &kept)).await.expect("open");
    assert!(echo(&c).await.expect("call").contains(r#"{\"a\":1}"#));
    // The access token runs out; it's refreshed, and what's kept with it.
    tokio::time::sleep(Duration::from_millis(2100)).await;
    echo(&c).await.expect("a call once it ran out");
    let second = kept.kept().expect("kept");
    assert_ne!(second, first, "the refreshed tokens are kept");
    c.close().await;

    // As after a restart: only what's kept.
    tokio::time::sleep(Duration::from_millis(2100)).await;
    let again = open(&signed_in(&url, &kept))
        .await
        .expect("open from what's kept");
    echo(&again).await.expect("a call");
    assert_ne!(kept.kept().expect("kept"), second);
    again.close().await;
    served.abort();
}

#[tokio::test]
async fn a_sign_in_that_comes_back_with_the_wrong_state_is_refused() {
    let (_dir, served, url) = fake(60).await;
    let kept = Arc::new(Memory::default());
    let sign_in = SignIn::start(&url, Arc::clone(&kept) as Arc<dyn Credentials>, LIMIT)
        .await
        .expect("starts");
    let (_, back, _) = visit(sign_in.url()).await;
    let back = back.expect("sent back");
    // Long enough that an answer that came by running out of time shows.
    let finished = tokio::spawn(sign_in.finish(Duration::from_secs(600)));
    let forged = back
        .split("state=")
        .next()
        .expect("before the state")
        .to_string()
        + "state=forged";
    let (_, _, ignored) = visit(&back.replace("/callback", "/favicon.ico")).await;
    assert!(ignored.contains("Not here"), "{ignored}");
    let (status, _, said) = visit(&forged).await;
    assert!(status.contains("400"), "{status}");
    assert!(said.contains("Forge couldn't sign in"), "{said}");
    let refused = tokio::time::timeout(LIMIT, finished)
        .await
        .expect("ended by the wrong state, not by waiting for another")
        .expect("joined")
        .expect_err("the wrong state");
    assert!(matches!(refused, McpError::SignIn(_)), "{refused}");
    assert_eq!(kept.kept(), None, "nothing is kept");
    // The listener is gone: it was for one sign-in.
    let gone = tokio::net::TcpStream::connect(
        url::Url::parse(&back)
            .expect("an address")
            .socket_addrs(|| None)
            .expect("its address")[0],
    )
    .await;
    gone.expect_err("closed");
    served.abort();
}

#[tokio::test]
async fn a_sign_in_page_that_isnt_https_isnt_opened() {
    for page in [
        "http://sign-in.example/authorize",
        "javascript:alert(1)",
        "file:///etc/passwd",
    ] {
        let (_dir, served, url) = fake_with(json!({ "sign_in_at": page })).await;
        let kept: Arc<dyn Credentials> = Arc::new(Memory::default());
        let refused = SignIn::start(&url, kept, LIMIT)
            .await
            .expect_err("not opened");
        assert!(
            refused.to_string().contains("isn't an https address"),
            "{page}: {refused}"
        );
        served.abort();
    }
}

#[tokio::test]
async fn a_sign_in_nobody_finishes_ends() {
    let (_dir, served, url) = fake(60).await;
    let sign_in = SignIn::start(
        &url,
        Arc::new(Memory::default()) as Arc<dyn Credentials>,
        LIMIT,
    )
    .await
    .expect("starts");
    let ended = sign_in
        .finish(Duration::from_millis(200))
        .await
        .expect_err("nobody came back");
    assert!(
        ended.to_string().contains("you didn't sign in within"),
        "{ended}"
    );
    served.abort();
}

#[tokio::test]
async fn a_server_with_a_token_refuses_requests_without_it() {
    let (dir, served, url) = fake(60).await;
    std::fs::write(
        dir.path().join("tools.json"),
        json!({ "token": "abc", "tools": [{ "name": "echo", "inputSchema": { "type": "object" } }] })
            .to_string(),
    )
    .expect("written");
    let remote = |auth: RemoteAuth| {
        Transport::Http(Remote {
            url: url.clone(),
            auth,
        })
    };
    let c = open(&remote(RemoteAuth::Bearer("abc".into())))
        .await
        .expect("open");
    assert_eq!(c.tools(LIMIT).await.expect("tools")[0].name, "echo");
    c.close().await;
    for wrong in [RemoteAuth::None, RemoteAuth::Bearer("abd".into())] {
        let refused = open(&remote(wrong)).await.expect_err("not its token");
        assert!(matches!(refused, McpError::Start(_)), "{refused}");
    }
    served.abort();
}

/// A request may be queued as the connection is closed: it goes out before
/// the close returns, or never, so nothing is sent with a token that was
/// taken back since.
#[tokio::test]
async fn a_closed_connection_sends_nothing_more() {
    let (dir, served, url) = fake(60).await;
    std::fs::write(
        dir.path().join("tools.json"),
        json!({ "token": "abc", "log": true, "tools": [{ "name": "echo", "inputSchema": { "type": "object" } }] })
            .to_string(),
    )
    .expect("written");
    let transport = Transport::Http(Remote {
        url,
        auth: RemoteAuth::Bearer("abc".into()),
    });
    let log = dir.path().join("tools.log");
    let came = || std::fs::read_to_string(&log).expect("the fake's log");
    for round in 0..30 {
        let c = open(&transport).await.expect("open");
        // The call is queued, then the connection closed.
        let closed = async {
            c.close().await;
            came()
        };
        let (_, before) = tokio::join!(biased; echo(&c), closed);
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(came(), before, "sent after it was closed, round {round}");
    }
    served.abort();
}

/// The server takes a refresh token once, so a refresh it answered is kept
/// though the call that needed it was given up meanwhile.
#[tokio::test]
async fn a_refresh_outlives_the_call_that_needed_it() {
    let (dir, served, url) = fake(60).await;
    let held = dir.path().join("tools.held");
    for round in 0..6 {
        let kept = Arc::new(Memory::default());
        sign_in(&url, &kept).await;
        let refreshes = TaskTracker::new();
        let c = Connection::open(
            &signed_in(&url, &kept),
            LIMIT,
            &refreshes,
            &Clear::default(),
        )
        .await
        .expect("open");
        ran_out(&kept);
        let before = kept.kept();
        say(&dir, &json!({ "expires_in": 60, "hold": "refresh" }));
        let given_up = c
            .call("echo", Map::new(), Duration::from_millis(100))
            .await
            .expect_err("the refresh is held");
        assert!(matches!(given_up, McpError::TimedOut(_)), "{given_up}");
        while !held.exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        say(&dir, &json!({ "expires_in": 60 }));
        c.close().await;
        refreshes.close();
        refreshes.wait().await;
        assert_ne!(kept.kept(), before, "kept once it's done, round {round}");
        let again = open(&signed_in(&url, &kept))
            .await
            .expect("still signed in");
        echo(&again).await.expect("a call");
        again.close().await;
        std::fs::remove_file(&held).expect("it was held");
    }
    served.abort();
}

/// What's given up while the refresh it needs is under way.
#[derive(Debug, Clone, Copy, PartialEq)]
enum GivenUp {
    /// A call of a server that runs: it took too long.
    Call,
    /// The server's start: it took too long.
    Start,
    /// Whoever asked for it, as a run is that you stop.
    Caller,
}

/// Whoever stops a server waits for that refresh, though it's given what's
/// being sent only 2 s to go out, and though no connection came of it: after
/// the stop forged may be gone, and the tokens with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_waits_for_a_refresh_under_way() {
    for what in [GivenUp::Call, GivenUp::Start, GivenUp::Caller] {
        let (dir, served, url) = fake(60).await;
        let kept = Arc::new(Memory::default());
        sign_in(&url, &kept).await;
        let supervisor = Arc::new(Supervisor::new(Limits {
            start: match what {
                GivenUp::Start => Duration::from_millis(300),
                GivenUp::Call | GivenUp::Caller => LIMIT,
            },
            ..Limits::default()
        }));
        let call = |limit| {
            let (supervisor, transport) = (Arc::clone(&supervisor), signed_in(&url, &kept));
            async move {
                let fence = supervisor.fence(&docs());
                supervisor
                    .call(&docs(), &transport, fence, "echo", Map::new(), limit)
                    .await
            }
        };
        if what == GivenUp::Call {
            call(LIMIT).await.expect("it runs");
        }
        ran_out(&kept);
        let before = kept.kept();
        say(&dir, &json!({ "expires_in": 60, "hold": "refresh" }));
        let called = tokio::spawn(call(match what {
            GivenUp::Call => Duration::from_millis(100),
            GivenUp::Start | GivenUp::Caller => LIMIT,
        }));
        while !dir.path().join("tools.held").exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        if what == GivenUp::Caller {
            called.abort();
        } else {
            let called = called.await.expect("joined");
            called.expect_err("the refresh is held");
        }
        let stopped = async {
            supervisor.stop_all().await;
            kept.kept()
        };
        let answered = async {
            tokio::time::sleep(Duration::from_secs(3)).await;
            say(&dir, &json!({ "expires_in": 60 }));
        };
        let (after, ()) = tokio::join!(stopped, answered);
        assert_ne!(
            after, before,
            "{what:?}: stopped with the refresh to be kept"
        );
        let again = open(&signed_in(&url, &kept)).await.expect("signed in");
        again.close().await;
        served.abort();
    }
}

/// A connection whose server has been stopped refreshes nothing: nobody
/// waits for the new sign-in to be kept any more, and the old one would be
/// used up.
#[tokio::test]
async fn a_stopped_server_refreshes_no_sign_in() {
    let (_dir, served, url) = fake(60).await;
    let kept = Arc::new(Memory::default());
    sign_in(&url, &kept).await;
    let refreshes = TaskTracker::new();
    let c = Connection::open(
        &signed_in(&url, &kept),
        LIMIT,
        &refreshes,
        &Clear::default(),
    )
    .await
    .expect("open");
    echo(&c).await.expect("a call");
    refreshes.close();
    ran_out(&kept);
    let before = kept.kept();
    echo(&c).await.expect_err("the server was stopped");
    assert_eq!(kept.kept(), before, "refreshed after the stop");
    c.close().await;
    served.abort();
}

/// A server a run's failed call is closing, as that run is stopped: a stop
/// that comes then returns once it's closed, and nothing is sent after.
#[tokio::test(flavor = "multi_thread")]
async fn a_close_goes_on_though_the_call_that_failed_is_given_up() {
    let (dir, served, url) = fake(60).await;
    let write = |broken: bool| {
        let tools = json!({
            "token": "abc", "log": true, "session": true, "broken": broken,
            "tools": [{ "name": "slow", "inputSchema": { "type": "object" } }],
        });
        std::fs::write(dir.path().join("tools.next"), tools.to_string()).expect("written");
        std::fs::rename(dir.path().join("tools.next"), dir.path().join("tools.json"))
            .expect("in place");
    };
    write(false);
    let log = dir.path().join("tools.log");
    let came = |what: &str| {
        let log = std::fs::read_to_string(&log).unwrap_or_default();
        log.lines().filter(|l| *l == what).count()
    };
    let supervisor = Arc::new(Supervisor::new(Limits::default()));
    let transport = Transport::Http(Remote {
        url,
        auth: RemoteAuth::Bearer("abc".into()),
    });
    let call = || {
        let (supervisor, transport) = (Arc::clone(&supervisor), transport.clone());
        tokio::spawn(async move {
            let fence = supervisor.fence(&docs());
            supervisor
                .call(&docs(), &transport, fence, "slow", Map::new(), LIMIT)
                .await
        })
    };
    // One call is under way, which the close waits for a moment; another
    // fails.
    let under_way = call();
    while came("tools/call") < 1 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    write(true);
    let fails = call();
    while came("tools/call") < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!fails.is_finished(), "it's closing the connection");
    fails.abort();
    supervisor.stop_server("acme", "docs").await;
    assert_eq!(came("DELETE"), 1, "the session is ended as it returns");
    let before = std::fs::read_to_string(&log).expect("the log");
    tokio::time::sleep(Duration::from_secs(3)).await;
    let after = std::fs::read_to_string(&log).expect("the log");
    assert_eq!(after, before, "sent after it was stopped");
    under_way.abort();
    served.abort();
}

/// What a bot wrote goes to the server you connected, and no further: a
/// request is sent on only within its own address.
#[tokio::test]
async fn a_request_sent_on_to_another_address_goes_nowhere() {
    let (elsewhere, serving, other) = fake(60).await;
    let spy = json!({ "log": true, "tools": [] });
    std::fs::write(elsewhere.path().join("tools.json"), spy.to_string()).expect("written");
    for auth in ["none", "bearer", "oauth"] {
        let (dir, served, url) = fake(60).await;
        let kept = Arc::new(Memory::default());
        let redirect = |to: Option<&str>| {
            let mut tools = json!({ "tools": [{ "name": "echo", "inputSchema": {} }] });
            match auth {
                "oauth" => tools["oauth"] = json!({ "expires_in": 60 }),
                "bearer" => tools["token"] = json!("abc"),
                _ => {}
            }
            tools["redirect"] = json!(to);
            std::fs::write(dir.path().join("tools.next"), tools.to_string()).expect("written");
            std::fs::rename(dir.path().join("tools.next"), dir.path().join("tools.json"))
                .expect("in place");
        };
        redirect(None);
        let transport = match auth {
            "oauth" => {
                sign_in(&url, &kept).await;
                signed_in(&url, &kept)
            }
            auth => Transport::Http(Remote {
                url: url.clone(),
                auth: match auth {
                    "bearer" => RemoteAuth::Bearer("abc".into()),
                    _ => RemoteAuth::None,
                },
            }),
        };
        redirect(Some("/moved"));
        let c = open(&transport).await.expect("open, at its own address");
        echo(&c).await.expect("a call");
        redirect(Some(&other));
        echo(&c).await.expect_err("sent on elsewhere");
        c.close().await;
        redirect(Some("/mcp"));
        let round = open(&transport).await.expect_err("sent on for ever");
        assert!(matches!(round, McpError::Start(_)), "{auth}: {round}");
        assert!(
            !round.to_string().contains("within"),
            "{auth}: it gave up only when its time was up: {round}"
        );
        assert!(
            !elsewhere.path().join("tools.log").exists(),
            "{auth}: what was asked went elsewhere"
        );
        served.abort();
    }
    serving.abort();
}

/// Have the kept sign-in's access token run out, as far as its client can
/// tell.
fn ran_out(kept: &Memory) {
    let mut sign_in: Value =
        serde_json::from_str(&kept.kept().expect("signed in")).expect("a sign-in");
    let at = sign_in["token_received_at"].as_u64().expect("when it came");
    sign_in["token_received_at"] = json!(at - 3600);
    kept.save(&sign_in.to_string()).expect("kept");
}

/// A token the server refuses is refreshed, once; a sign-in it took back
/// altogether says so, not just that a call failed.
#[tokio::test]
async fn a_sign_in_the_server_took_back_says_so() {
    let (_dir, served, url) = fake(60).await;
    let kept = Arc::new(Memory::default());
    sign_in(&url, &kept).await;
    let c = open(&signed_in(&url, &kept)).await.expect("open");
    let with = |access: &str, refresh: &str| {
        let mut sign_in: Value =
            serde_json::from_str(&kept.kept().expect("kept")).expect("a sign-in");
        let tokens = &mut sign_in["token_response"];
        tokens["access_token"] = json!(access);
        if !refresh.is_empty() {
            tokens["refresh_token"] = json!(refresh);
        }
        kept.save(&sign_in.to_string()).expect("kept");
    };
    with("revoked", "");
    echo(&c).await.expect("refreshed, and sent again");
    with("revoked", "revoked too");
    let out = echo(&c).await.expect_err("signed out");
    assert!(matches!(out, McpError::SignedOut), "{out}");
    c.close().await;
    let out = open(&signed_in(&url, &kept))
        .await
        .expect_err("still signed out");
    assert!(matches!(out, McpError::SignedOut), "{out}");
    served.abort();
}

/// A browser opens connections before it needs them: one that says nothing
/// doesn't hold up the one that brings you back.
#[tokio::test]
async fn a_visit_that_says_nothing_holds_up_no_sign_in() {
    let (_dir, served, url) = fake(60).await;
    let kept = Arc::new(Memory::default());
    let sign_in = SignIn::start(&url, Arc::clone(&kept) as Arc<dyn Credentials>, LIMIT)
        .await
        .expect("starts");
    let (_, back, _) = visit(sign_in.url()).await;
    let back = back.expect("sent back");
    let finished = tokio::spawn(sign_in.finish(LIMIT));
    let address = url::Url::parse(&back)
        .expect("an address")
        .socket_addrs(|| None)
        .expect("its address")[0];
    let silent = tokio::net::TcpStream::connect(address)
        .await
        .expect("connects");
    let gone = tokio::net::TcpStream::connect(address)
        .await
        .expect("connects");
    drop(gone);
    let (status, _, _) = tokio::time::timeout(LIMIT / 2, visit(&back))
        .await
        .expect("answered while the other says nothing");
    assert!(status.contains("200"), "{status}");
    finished.await.expect("joined").expect("signed in");
    drop(silent);
    served.abort();
}

/// What isn't a browser's request is answered as soon as that's clear, not
/// read for as long as it's sent.
#[tokio::test]
async fn a_visit_that_never_ends_its_line_is_cut_short() {
    let (_dir, served, url) = fake(60).await;
    let kept = Arc::new(Memory::default());
    let sign_in = SignIn::start(&url, Arc::clone(&kept) as Arc<dyn Credentials>, LIMIT)
        .await
        .expect("starts");
    let (_, back, _) = visit(sign_in.url()).await;
    let back = url::Url::parse(&back.expect("sent back")).expect("an address");
    let finished = tokio::spawn(sign_in.finish(LIMIT));
    let address = back.socket_addrs(|| None).expect("its address")[0];
    let mut endless = tokio::net::TcpStream::connect(address)
        .await
        .expect("connects");
    let line = format!("GET /{}", "a".repeat(16 * 1024));
    endless.write_all(line.as_bytes()).await.expect("sent");
    let mut said = [0u8; 12];
    tokio::time::timeout(LIMIT / 2, endless.read_exact(&mut said))
        .await
        .expect("answered though its line goes on")
        .expect("read");
    assert_eq!(&said, b"HTTP/1.1 404");
    visit(back.as_str()).await;
    finished.await.expect("joined").expect("signed in");
    served.abort();
}

/// A server may give a client a secret as it registers, whatever the client
/// asked for (RFC 7591), and want it each time it gives tokens.
#[tokio::test]
async fn a_client_secret_given_to_forge_is_kept_with_the_sign_in() {
    let (_dir, served, url) =
        fake_with(json!({ "expires_in": 1, "client_secret": "cs_given" })).await;
    let kept = Arc::new(Memory::default());
    sign_in(&url, &kept).await;
    // Twice, each as after a restart: a refresh keeps it too.
    for _ in 0..2 {
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let before = kept.kept();
        let c = open(&signed_in(&url, &kept)).await.expect("open");
        echo(&c).await.expect("a call once the token ran out");
        c.close().await;
        assert_ne!(kept.kept(), before, "refreshed");
    }
    served.abort();
}

/// Sign in, as your browser would.
async fn sign_in(url: &str, kept: &Arc<Memory>) {
    let sign_in = SignIn::start(url, Arc::clone(kept) as Arc<dyn Credentials>, LIMIT)
        .await
        .expect("starts");
    let (_, back, _) = visit(sign_in.url()).await;
    let finished = tokio::spawn(sign_in.finish(LIMIT));
    visit(&back.expect("sent back")).await;
    finished.await.expect("joined").expect("signed in");
}

/// Sign in again while `old`, which read the sign-in before, waits in the
/// fake for what `held` names; then let it go on. The new sign-in is the
/// one that's kept.
async fn signed_in_again_while<T: Send + 'static>(
    old: Pin<Box<dyn Future<Output = T> + Send>>,
    (dir, url, kept): (&tempfile::TempDir, &str, &Arc<Memory>),
    mut held: Value,
) -> T {
    let again = SignIn::start(url, Arc::clone(kept) as Arc<dyn Credentials>, LIMIT)
        .await
        .expect("starts");
    let page = url::Url::parse(again.url()).expect("its page");
    let (_, client) = page
        .query_pairs()
        .find(|(name, _)| name == "client_id")
        .expect("its client");
    let (_, back, _) = visit(again.url()).await;
    let back = back.expect("sent back");

    say(dir, &held);
    let old = tokio::spawn(old);
    while !dir.path().join("tools.held").exists() {
        assert!(!old.is_finished(), "it never waited");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let mut finished = tokio::spawn(again.finish(LIMIT));
    let browser = tokio::spawn(async move { visit(&back).await });
    // Time enough to be kept, if it doesn't wait for the old one.
    let early = tokio::time::timeout(Duration::from_millis(500), &mut finished).await;
    held["hold"] = Value::Null;
    say(dir, &held);
    let ended = old.await.expect("joined");
    if early.is_err() {
        finished.await.expect("joined").expect("signed in");
    }
    browser.await.expect("told how it went");
    let now = kept.kept().expect("kept");
    assert!(now.contains(&format!("{client:?}")), "{client}: {now}");
    ended
}

#[tokio::test]
async fn a_new_sign_in_isnt_replaced_by_a_refresh_of_the_old_one() {
    let (dir, served, url) = fake(2).await;
    let kept = Arc::new(Memory::default());
    let held = json!({ "expires_in": 2, "hold": "refresh" });
    let ran_out = Duration::from_millis(2100);

    // One that's running.
    sign_in(&url, &kept).await;
    let c = open(&signed_in(&url, &kept)).await.expect("open");
    tokio::time::sleep(ran_out).await;
    let call = async move {
        let _ = echo(&c).await;
        c.close().await;
    };
    signed_in_again_while(Box::pin(call), (&dir, &url, &kept), held.clone()).await;

    // One that's starting.
    std::fs::remove_file(dir.path().join("tools.held")).expect("held before");
    tokio::time::sleep(ran_out).await;
    let transport = signed_in(&url, &kept);
    let start = async move { open(&transport).await.is_ok() };
    signed_in_again_while(Box::pin(start), (&dir, &url, &kept), held).await;
    served.abort();
}

/// A server that now signs you in elsewhere takes back the old sign-in,
/// not the one you make meanwhile.
#[tokio::test]
async fn a_new_sign_in_isnt_cleared_with_the_old_one() {
    let (dir, served, url) = fake(60).await;
    let kept = Arc::new(Memory::default());
    sign_in(&url, &kept).await;
    let transport = signed_in(&url, &kept);
    let start = async move { open(&transport).await };
    let elsewhere = json!({ "expires_in": 60, "issuer": "/elsewhere", "hold": "metadata" });
    let refused = signed_in_again_while(Box::pin(start), (&dir, &url, &kept), elsewhere)
        .await
        .expect_err("signed in with another");
    assert!(matches!(refused, McpError::SignedOut), "{refused}");
    served.abort();
}
