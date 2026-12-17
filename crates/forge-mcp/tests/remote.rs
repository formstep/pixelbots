//! Remote servers that don't behave, each answering as its test says: one
//! that holds a request, sends it on late, never answers, or names where
//! your sign-in goes.

use forge_mcp::{
    Credentials, Instance, Limits, McpError, Remote, RemoteAuth, SignIn, Supervisor, Transport,
};
use serde_json::{Map, Value, json};
use std::pin::Pin;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Notify;

const LIMIT: Duration = Duration::from_secs(10);

/// A request a server got.
#[derive(Clone, Debug)]
struct Got {
    method: String,
    /// What was asked for, without its query: a path, or through a proxy a
    /// whole address.
    target: String,
    token: Option<String>,
    body: String,
}

type Answer = Pin<Box<dyn Future<Output = String> + Send>>;

/// A server on this Mac.
#[derive(Clone)]
struct Server {
    base: String,
    got: Arc<Mutex<Vec<Got>>>,
}

impl Server {
    /// One that answers each request as `answer` does, given its own
    /// address.
    async fn start(answer: impl Fn(String, Got) -> Answer + Send + Sync + 'static) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
        Self::on(listener.expect("a port"), answer)
    }

    fn on(
        listener: tokio::net::TcpListener,
        answer: impl Fn(String, Got) -> Answer + Send + Sync + 'static,
    ) -> Self {
        let server = Self {
            base: format!("http://{}", listener.local_addr().expect("its address")),
            got: Arc::default(),
        };
        let (serving, answer) = (server.clone(), Arc::new(answer));
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (server, answer) = (serving.clone(), Arc::clone(&answer));
                tokio::spawn(async move {
                    let mut stream = BufReader::new(stream);
                    let Some(got) = read(&mut stream).await else {
                        return;
                    };
                    server.got.lock().expect("what it got").push(got.clone());
                    let answer = answer(server.base, got).await;
                    let _ = stream.get_mut().write_all(answer.as_bytes()).await;
                });
            }
        });
        server
    }

    fn url(&self) -> String {
        format!("{}/mcp", self.base)
    }

    fn got(&self) -> Vec<Got> {
        self.got.lock().expect("what it got").clone()
    }

    /// How many requests it got at `path`.
    fn asked(&self, path: &str) -> usize {
        self.got().iter().filter(|got| got.target == path).count()
    }

    fn transport(&self, auth: RemoteAuth) -> Transport {
        Transport::Http(Remote {
            url: self.url(),
            auth,
        })
    }
}

async fn read(stream: &mut BufReader<tokio::net::TcpStream>) -> Option<Got> {
    let mut first = String::new();
    stream.read_line(&mut first).await.ok()?;
    let mut words = first.split(' ');
    let method = words.next()?.to_string();
    let target = words.next()?.split('?').next()?.to_string();
    let (mut token, mut length) = (None, 0);
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line).await.ok()? == 0 || line == "\r\n" {
            break;
        }
        let (name, value) = line.trim_end().split_once(": ").unwrap_or_default();
        match name.to_ascii_lowercase().as_str() {
            "authorization" => token = value.strip_prefix("Bearer ").map(str::to_string),
            "content-length" => length = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.ok()?;
    Some(Got {
        method,
        target,
        token,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

fn answer(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn said(body: &Value) -> String {
    answer(
        "200 OK",
        "Content-Type: application/json\r\n",
        &body.to_string(),
    )
}

/// What a server that works answers, with a session to end.
fn works(got: &Got) -> String {
    let message: Value = serde_json::from_str(&got.body).unwrap_or_default();
    let result = match message["method"].as_str() {
        Some("initialize") => json!({
            "protocolVersion": message["params"]["protocolVersion"],
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "docs", "version": "1" },
        }),
        Some("tools/call") => json!({ "content": [{ "type": "text", "text": "done" }] }),
        Some(_) => return answer("202 Accepted", "", ""),
        None if got.method == "DELETE" => return answer("200 OK", "", ""),
        None => return answer("405 Method Not Allowed", "", ""),
    };
    let body = json!({ "jsonrpc": "2.0", "id": message["id"], "result": result }).to_string();
    let headers = "Content-Type: application/json\r\nMcp-Session-Id: s1\r\n";
    answer("200 OK", headers, &body)
}

/// Where the server at `base` has you sign in.
struct SignsIn {
    token: String,
    register: String,
}

impl SignsIn {
    fn at(base: &str) -> Self {
        Self {
            token: format!("{base}/token"),
            register: format!("{base}/register"),
        }
    }

    /// The answer to a request about signing in, if `got` is one; the
    /// tokens are the test's to give.
    fn answer(&self, base: &str, got: &Got) -> Option<String> {
        let target = got.target.as_str();
        let path = target.strip_prefix(base).unwrap_or(target);
        Some(
            if path.starts_with("/.well-known/oauth-protected-resource") {
                said(&json!({ "resource": format!("{base}/mcp"), "authorization_servers": [base] }))
            } else if path.starts_with("/.well-known/oauth-authorization-server") {
                said(&json!({
                    "issuer": base,
                    "authorization_endpoint": format!("{base}/authorize"),
                    "token_endpoint": self.token,
                    "registration_endpoint": self.register,
                    "response_types_supported": ["code"],
                    "code_challenge_methods_supported": ["S256"],
                    "token_endpoint_auth_methods_supported": ["none"],
                }))
            } else if path == "/register" {
                let client = json!({ "client_id": "c1", "redirect_uris": [] });
                let json = "Content-Type: application/json\r\n";
                answer("201 Created", json, &client.to_string())
            } else if path.starts_with("/.well-known/") {
                answer("404 Not Found", "", "")
            } else {
                return None;
            },
        )
    }
}

/// The tokens a refresh gives.
fn refreshed() -> String {
    said(&json!({
        "access_token": "at_new", "token_type": "bearer", "expires_in": 3600,
        "refresh_token": "rt_new",
    }))
}

/// A sign-in kept in memory, as forged keeps one in the Keychain.
#[derive(Debug)]
struct Memory {
    key: String,
    kept: Mutex<Option<String>>,
}

impl Memory {
    /// The sign-in to `server`, made at `issuer`, whose access token has
    /// run out.
    fn run_out(server: &Server, issuer: Option<&str>) -> Arc<Self> {
        let memory = Self {
            key: server.base.clone(),
            kept: Mutex::default(),
        };
        memory.keep(issuer, 1000);
        Arc::new(memory)
    }

    /// Keep a sign-in whose access token was given then (in seconds since
    /// 1970), for an hour.
    fn keep(&self, issuer: Option<&str>, given: u64) {
        let kept = json!({
            "client_id": "c1",
            "token_response": {
                "access_token": "at_old", "token_type": "bearer", "expires_in": 3600,
                "refresh_token": "rt_once",
            },
            "granted_scopes": [],
            "token_received_at": given,
            "issuer": issuer,
        });
        *self.kept.lock().expect("kept") = Some(kept.to_string());
    }

    fn kept(&self) -> Option<String> {
        self.kept.lock().expect("kept").clone()
    }

    fn auth(self: &Arc<Self>) -> RemoteAuth {
        RemoteAuth::OAuth(Arc::clone(self) as Arc<dyn Credentials>)
    }
}

impl Credentials for Memory {
    fn key(&self) -> &str {
        &self.key
    }

    fn load(&self) -> Result<Option<String>, String> {
        Ok(self.kept())
    }

    fn save(&self, value: &str) -> Result<(), String> {
        *self.kept.lock().expect("kept") = Some(value.to_string());
        Ok(())
    }

    fn clear(&self) -> Result<(), String> {
        *self.kept.lock().expect("kept") = None;
        Ok(())
    }
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.expect("after 1970").as_secs()
}

fn docs(run: Option<&str>) -> Instance {
    Instance {
        server: "docs".into(),
        factory: "acme".into(),
        run: run.map(str::to_string),
    }
}

/// Servers that have `start` to start.
fn supervisor(start: Duration) -> Arc<Supervisor> {
    Arc::new(Supervisor::new(Limits {
        start,
        ..Limits::default()
    }))
}

async fn call(
    supervisor: &Supervisor,
    instance: &Instance,
    transport: &Transport,
    limit: Duration,
) -> Result<(), McpError> {
    let fence = supervisor.fence(instance);
    let called = supervisor.call(instance, transport, fence, "x", Map::new(), limit);
    called.await.map(|_| ())
}

fn bearer() -> RemoteAuth {
    RemoteAuth::Bearer("tok_taken_back".into())
}

/// Whether a server got nothing more, once it was stopped.
async fn assert_quiet(server: &Server, before: usize) {
    tokio::time::sleep(Duration::from_millis(500)).await;
    let after = server.got().split_off(before);
    assert!(after.is_empty(), "sent after the stop: {after:#?}");
}

/// The request a server holds until it's been stopped.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Late {
    /// A start's second: it agreed on the protocol.
    Told,
    /// A start's first, which it then sends on to another path.
    SentOn,
    /// A call once it runs, which it then sends on.
    Called,
}

/// A start that runs out of time is at a request, with your token, and so
/// may a call be that's given up; the next isn't sent once the server's
/// answer to it comes.
#[tokio::test]
async fn what_a_stopped_server_held_is_never_followed_by_more() {
    for late in [Late::Told, Late::SentOn, Late::Called] {
        let go = Arc::new(Notify::new());
        let held = Arc::clone(&go);
        let server = Server::start(move |_, got| {
            let held = Arc::clone(&held);
            Box::pin(async move {
                let is = |method: &str| got.body.contains(&format!("\"{method}\""));
                let held_at = match late {
                    Late::Told => is("notifications/initialized"),
                    Late::SentOn => is("initialize"),
                    Late::Called => is("tools/call"),
                };
                if held_at && got.target == "/mcp" {
                    held.notified().await;
                    if late != Late::Told {
                        return answer("307 Temporary Redirect", "Location: /moved\r\n", "");
                    }
                }
                works(&got)
            })
        })
        .await;
        let supervisor = supervisor(Duration::from_millis(300));
        let transport = server.transport(bearer());
        let limit = Duration::from_millis(300);
        let failed = call(&supervisor, &docs(None), &transport, limit).await;
        failed.expect_err("it's held");
        supervisor.stop_server("acme", "docs").await;
        let before = server.got().len();
        assert!(before > 0, "{late:?}: it was at a request");
        go.notify_waiters();
        assert_quiet(&server, before).await;
    }
}

/// How a server keeps a start waiting.
#[derive(Debug, Clone, Copy)]
enum Silent {
    /// It answers nothing.
    Unanswered,
    /// It answers with events that never come.
    NoEvents,
}

/// Each start of a server that never answers would otherwise leave a
/// connection open, and its request on it.
#[tokio::test]
async fn a_start_that_hangs_is_let_go_of() {
    for silent in [Silent::Unanswered, Silent::NoEvents] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
        let listener = listener.expect("a port");
        let url = format!("http://{}/mcp", listener.local_addr().expect("its address"));
        let open = Arc::new(AtomicIsize::new(0));
        let counted = Arc::clone(&open);
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let open = Arc::clone(&counted);
                tokio::spawn(async move {
                    open.fetch_add(1, Ordering::SeqCst);
                    let mut stream = BufReader::new(stream);
                    let _ = read(&mut stream).await;
                    if matches!(silent, Silent::NoEvents) {
                        let events =
                            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n: hi\n\n";
                        let _ = stream.get_mut().write_all(events.as_bytes()).await;
                    }
                    let _ = stream.read_to_end(&mut Vec::new()).await;
                    open.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        let supervisor = supervisor(Duration::from_millis(100));
        let transport = Transport::Http(Remote {
            url,
            auth: bearer(),
        });
        for _ in 0..5 {
            let failed = call(&supervisor, &docs(None), &transport, LIMIT).await;
            failed.expect_err("it says nothing");
            supervisor.stop_server("acme", "docs").await;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        let left = open.load(Ordering::SeqCst);
        assert_eq!(left, 0, "{silent:?}: connections left open");
    }
}

/// A start has one limit, its sign-in included.
#[tokio::test]
async fn a_start_keeps_to_its_limit() {
    let server = Server::start(|base, got| {
        Box::pin(async move {
            if got.target.contains("oauth-authorization-server") {
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
            match SignsIn::at(&base).answer(&base, &got) {
                Some(answer) => answer,
                None if got.method == "POST" => std::future::pending().await,
                None => works(&got),
            }
        })
    })
    .await;
    let kept = Memory::run_out(&server, None);
    kept.keep(Some(&server.base), now());
    let supervisor = supervisor(Duration::from_secs(1));
    let began = Instant::now();
    let transport = server.transport(kept.auth());
    let failed = call(&supervisor, &docs(None), &transport, LIMIT).await;
    failed.expect_err("it says nothing once signed in");
    let took = began.elapsed();
    assert!(took >= Duration::from_secs(1), "gave up early: {took:?}");
    assert!(took < Duration::from_millis(1500), "{took:?}");
    assert!(
        server.got().iter().any(|got| got.method == "POST"),
        "it had signed in by then"
    );
}

/// A server that signs you in, and holds the first refresh until told.
async fn holds_a_refresh() -> (Server, Arc<Notify>) {
    let go = Arc::new(Notify::new());
    let held = Arc::clone(&go);
    let server = Server::start(move |base, got| {
        let held = Arc::clone(&held);
        Box::pin(async move {
            if got.target == "/token" {
                held.notified().await;
                return answer("503 Service Unavailable", "", "");
            }
            SignsIn::at(&base)
                .answer(&base, &got)
                .unwrap_or_else(|| works(&got))
        })
    })
    .await;
    (server, go)
}

/// The refresh under way fails a while after the stop began, once the
/// connection is closed: what waited for it would then try in its place,
/// and a server may take a sign-in's refresh token once.
async fn stopped_with_one_refresh(server: &Server, go: &Notify, supervisor: &Supervisor) {
    while server.asked("/token") == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let answered = async {
        // The SDK lets what's being sent go out for 2 s, then ends the
        // session for up to 5.
        tokio::time::sleep(Duration::from_secs(8)).await;
        go.notify_one();
    };
    let began = Instant::now();
    let stopped = async {
        supervisor.stop_all().await;
        began.elapsed()
    };
    let (took, ()) = tokio::join!(stopped, answered);
    assert!(took >= Duration::from_secs(8), "it waited for it: {took:?}");
    let before = server.got().len();
    go.notify_one();
    assert_quiet(server, before).await;
    assert_eq!(server.asked("/token"), 1, "{:#?}", server.got());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_that_waits_for_another_isnt_begun_after_the_stop() {
    let (server, go) = holds_a_refresh().await;
    let kept = Memory::run_out(&server, None);
    kept.keep(Some(&server.base), now());
    let supervisor = supervisor(LIMIT);
    let transport = server.transport(kept.auth());
    let runs = call(&supervisor, &docs(None), &transport, LIMIT).await;
    runs.expect("it runs");
    kept.keep(Some(&server.base), 1000);
    for _ in 0..3 {
        let (supervisor, transport) = (Arc::clone(&supervisor), transport.clone());
        tokio::spawn(async move {
            call(
                &supervisor,
                &docs(None),
                &transport,
                Duration::from_millis(100),
            )
            .await
        });
    }
    stopped_with_one_refresh(&server, &go, &supervisor).await;
}

/// Two runs' servers share one sign-in, which they refresh in turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_that_waits_for_another_servers_isnt_begun_after_the_stop() {
    let (server, go) = holds_a_refresh().await;
    let kept = Memory::run_out(&server, None);
    kept.keep(Some(&server.base), now());
    let supervisor = supervisor(LIMIT);
    let transport = server.transport(kept.auth());
    let runs = [docs(Some("r1")), docs(Some("r2"))];
    for run in &runs {
        let runs = call(&supervisor, run, &transport, LIMIT).await;
        runs.expect("it runs");
    }
    kept.keep(Some(&server.base), 1000);
    for run in runs {
        let (supervisor, transport) = (Arc::clone(&supervisor), transport.clone());
        tokio::spawn(async move {
            let limit = Duration::from_millis(100);
            call(&supervisor, &run, &transport, limit).await
        });
    }
    stopped_with_one_refresh(&server, &go, &supervisor).await;
}

/// A run's servers are forgotten with it, but not one asked for since: the
/// run went on, and whoever stops everything must still find it.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_started_as_its_run_was_stopped_is_still_stopped() {
    let server = Server::start(|_, got| {
        Box::pin(async move {
            if got.method == "DELETE" {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            if got.body.contains("tools/call") {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            works(&got)
        })
    })
    .await;
    let supervisor = supervisor(LIMIT);
    let transport = server.transport(RemoteAuth::None);
    let run = docs(Some("r1"));
    let runs = call(&supervisor, &run, &transport, LIMIT).await;
    runs.expect("it runs");
    let stopping = Arc::clone(&supervisor);
    let stopping = tokio::spawn(async move { stopping.stop_run("r1").await });
    while !server.got().iter().any(|got| got.method == "DELETE") {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // Read under a fence taken since.
    let going = {
        let (supervisor, transport, run) = (Arc::clone(&supervisor), transport, run.clone());
        tokio::spawn(async move { call(&supervisor, &run, &transport, LIMIT).await })
    };
    stopping.await.expect("stopped");
    while server
        .got()
        .iter()
        .filter(|got| got.body.contains("tools/call"))
        .count()
        < 2
    {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(supervisor.status(&run).await.running, "it's still known");
    supervisor.stop_all().await;
    let before = server.got().len();
    let _ = going.await.expect("joined");
    assert_quiet(&server, before).await;
    let ended = server
        .got()
        .iter()
        .filter(|got| got.method == "DELETE")
        .count();
    assert_eq!(ended, 2, "both of the run's were ended");
}

/// A server names where your sign-in's code and tokens go: no address they
/// could be read on the way to is taken, for a new sign-in or a kept one.
#[tokio::test]
async fn a_sign_in_goes_nowhere_it_could_be_read_on_the_way() {
    for open in ["token", "register"] {
        let server = Server::start(move |base, got| {
            let mut signs_in = SignsIn::at(&base);
            match open {
                "token" => signs_in.token = "http://login.example/token".into(),
                _ => signs_in.register = "http://login.example/register".into(),
            }
            let answer = signs_in.answer(&base, &got);
            Box::pin(async move { answer.unwrap_or_else(|| works(&got)) })
        })
        .await;
        let wanted = format!("`http://login.example/{open}`, which isn't an https address");
        let kept = Memory::run_out(&server, Some(&server.base));
        let new = Arc::clone(&kept) as Arc<dyn Credentials>;
        let refused = SignIn::start(&server.url(), new, LIMIT).await;
        let refused = refused.expect_err("not signed in there").to_string();
        assert!(refused.contains(&wanted), "{refused}");
        assert_eq!(server.asked("/register"), 0, "it wasn't registered with");
        let supervisor = supervisor(LIMIT);
        let transport = server.transport(kept.auth());
        let refused = call(&supervisor, &docs(None), &transport, LIMIT).await;
        let refused = refused.expect_err("not refreshed there").to_string();
        assert!(refused.contains(&wanted), "{refused}");
    }
}

/// A server that says no more who signs you in would be taken to do it
/// itself, and one that starts to say so names who never gave the sign-in:
/// neither is sent it.
#[tokio::test]
async fn a_sign_in_is_sent_only_to_who_gave_it() {
    let silent = Server::start(|_, got| {
        Box::pin(async move {
            if got.target.starts_with("/.well-known/") {
                return answer("404 Not Found", "", "");
            }
            works(&got)
        })
    })
    .await;
    let named = Server::start(|base, got| {
        Box::pin(async move {
            SignsIn::at(&base)
                .answer(&base, &got)
                .unwrap_or_else(|| works(&got))
        })
    })
    .await;
    for (server, made_at) in [(silent, Some("https://login.example")), (named, None)] {
        let kept = Memory::run_out(&server, made_at);
        let before = kept.kept();
        let transport = server.transport(kept.auth());
        let refused = call(&supervisor(LIMIT), &docs(None), &transport, LIMIT).await;
        match (refused, made_at) {
            (Err(McpError::Start(why)), Some(made_at)) => assert!(why.contains(made_at), "{why}"),
            (Err(McpError::SignedOut), None) => {}
            (other, _) => panic!("made at {made_at:?}: {other:?}"),
        }
        assert_eq!(kept.kept(), before, "it's kept for when it can be used");
        let got = server.got();
        assert!(
            !got.iter().any(|got| got.body.contains("rt_once")),
            "{got:#?}"
        );
    }
}

/// What a server says of where you sign in is read only so far.
#[tokio::test]
async fn an_endless_answer_about_signing_in_is_cut_short() {
    let server = Server::start(|base, got| {
        Box::pin(async move {
            if got.target.contains("oauth-authorization-server") {
                let found = SignsIn::at(&base).answer(&base, &got).expect("its answer");
                let (_, found) = found.split_once("\r\n\r\n").expect("a body");
                let mut found: Value = serde_json::from_str(found).expect("json");
                found["padding"] = json!("x".repeat(1024 * 1024));
                return said(&found);
            }
            SignsIn::at(&base)
                .answer(&base, &got)
                .unwrap_or_else(|| works(&got))
        })
    })
    .await;
    let kept = Memory::run_out(&server, None) as Arc<dyn Credentials>;
    let refused = SignIn::start(&server.url(), kept, LIMIT).await;
    let why = refused.expect_err("too much to read").to_string();
    assert!(why.contains("discovery failed"), "{why}");
}

#[tokio::test]
async fn a_server_that_doesnt_say_where_to_sign_in_is_given_up() {
    let server = Server::start(|_, _| Box::pin(std::future::pending())).await;
    let kept = Memory::run_out(&server, None) as Arc<dyn Credentials>;
    let limit = Duration::from_millis(300);
    let url = server.url();
    let starting = SignIn::start(&url, kept, limit);
    let given_up = tokio::time::timeout(LIMIT, starting).await;
    let why = given_up.expect("it ended by itself").expect_err("no page");
    assert!(why.to_string().contains("where to sign in within"), "{why}");
}

/// Set for a process whose environment names a proxy, at this port.
const PROXY_PORT: &str = "FORGE_TEST_PROXY_PORT";

/// Everything a server on this Mac is sent, its token and its sign-in too,
/// would be read by a proxy on the way. Which proxy there is is read from
/// the environment, so it's tested in a process of its own.
#[tokio::test]
async fn a_server_on_this_mac_is_reached_through_no_proxy() {
    let Ok(port) = std::env::var(PROXY_PORT) else {
        let free = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = free.local_addr().expect("its address").port().to_string();
        drop(free);
        let proxy = format!("http://127.0.0.1:{port}");
        let mut again = tokio::process::Command::new(std::env::current_exe().expect("this test"));
        again
            .args([
                "a_server_on_this_mac_is_reached_through_no_proxy",
                "--exact",
            ])
            .env(PROXY_PORT, port);
        for name in ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
            again.env(name, &proxy);
        }
        for name in ["NO_PROXY", "no_proxy"] {
            again.env_remove(name);
        }
        let ran = again.output().await.expect("ran");
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(ran.status.success(), "{said}");
        assert!(said.contains("1 passed"), "{said}");
        return;
    };
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await;
    let proxy = Server::on(listener.expect("the proxy's port"), |_, _| {
        Box::pin(async { answer("502 Bad Gateway", "", "") })
    });
    let outside = reqwest::get("http://docs.example/").await;
    outside.expect("the environment's proxy answers");
    assert_eq!(proxy.got().len(), 1, "the proxy is in use");

    let server = Server::start(|base, got| {
        Box::pin(async move {
            if got.target == "/token" {
                return refreshed();
            }
            SignsIn::at(&base)
                .answer(&base, &got)
                .unwrap_or_else(|| works(&got))
        })
    })
    .await;
    let supervisor = supervisor(LIMIT);
    let with_token = server.transport(bearer());
    let called = call(&supervisor, &docs(None), &with_token, LIMIT).await;
    called.expect("a call with a token");
    let kept = Memory::run_out(&server, Some(&server.base));
    let signed_in = server.transport(kept.auth());
    let called = call(&supervisor, &docs(None), &signed_in, LIMIT).await;
    called.expect("a call with a sign-in refreshed first");
    let tokens: Vec<_> = server
        .got()
        .into_iter()
        .filter_map(|got| got.token)
        .collect();
    assert!(tokens.contains(&"tok_taken_back".to_string()), "{tokens:?}");
    assert!(tokens.contains(&"at_new".to_string()), "{tokens:?}");
    let new = kept as Arc<dyn Credentials>;
    let page = SignIn::start(&server.url(), new, LIMIT).await;
    page.expect("a page to sign in on");
    let proxied = proxy.got();
    assert_eq!(proxied.len(), 1, "the proxy got: {proxied:#?}");
    supervisor.stop_all().await;
}

/// Tools are listed before each call: one run's listing isn't in the way of
/// another's call.
#[tokio::test(flavor = "multi_thread")]
async fn a_listing_never_answered_holds_up_no_call() {
    let server = Server::start(|_, got| {
        Box::pin(async move {
            if got.body.contains("tools/list") {
                std::future::pending::<()>().await;
            }
            works(&got)
        })
    })
    .await;
    let supervisor = supervisor(LIMIT);
    let transport = server.transport(RemoteAuth::None);
    let listing = {
        let (supervisor, transport) = (Arc::clone(&supervisor), transport.clone());
        tokio::spawn(async move {
            let fence = supervisor.fence(&docs(None));
            supervisor.tools(&docs(None), &transport, fence).await
        })
    };
    while !server
        .got()
        .iter()
        .any(|got| got.body.contains("tools/list"))
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let shared = docs(None);
    let called = call(&supervisor, &shared, &transport, LIMIT);
    let called = tokio::time::timeout(LIMIT, called).await;
    called.expect("not held up").expect("a call");
    assert!(!listing.is_finished());
    supervisor.stop_all().await;
    listing.await.expect("joined").expect_err("given up");
}

/// A server that answers a call never, and whose event stream never rests:
/// it's stopped all the same, and the call with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_keeps_talking_doesnt_hold_up_a_stop() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
    let listener = listener.expect("a port");
    let url = format!("http://{}/mcp", listener.local_addr().expect("its address"));
    let called = Arc::new(Notify::new());
    let told = Arc::clone(&called);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(talk(BufReader::new(stream), Arc::clone(&told)));
        }
    });
    let supervisor = supervisor(LIMIT);
    let transport = Transport::Http(Remote {
        url,
        auth: RemoteAuth::None,
    });
    let calling = {
        let supervisor = Arc::clone(&supervisor);
        tokio::spawn(async move { call(&supervisor, &docs(None), &transport, LIMIT * 60).await })
    };
    called.notified().await;
    let stopping = supervisor.stop_server("acme", "docs");
    let stopped = tokio::time::timeout(LIMIT * 2, stopping).await;
    stopped.expect("the stop returns");
    let ended = tokio::time::timeout(LIMIT, calling).await;
    let ended = ended.expect("the call ends").expect("joined");
    ended.expect_err("the call was dropped");
}

/// Answer one request of a client: an event stream with an event every few
/// milliseconds; nothing for a call, which `called` is told of; and the rest
/// as a server does.
async fn talk(mut stream: BufReader<tokio::net::TcpStream>, called: Arc<Notify>) {
    let Some(mut got) = read(&mut stream).await else {
        return;
    };
    let stream = stream.get_mut();
    if got.method == "GET" {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n";
        let _ = stream.write_all(head.as_bytes()).await;
        let changed = r#"{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}"#;
        let event = format!("data: {changed}\n\n");
        while stream.write_all(event.as_bytes()).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        return;
    }
    let mut message: Value = serde_json::from_str(&got.body).unwrap_or_default();
    if message["method"] == "tools/call" {
        called.notify_one();
        std::future::pending::<()>().await;
    }
    if message["method"] == "initialize" {
        // The last version with an event stream of its own.
        message["params"]["protocolVersion"] = json!("2025-06-18");
        got.body = message.to_string();
    }
    let _ = stream.write_all(works(&got).as_bytes()).await;
}
