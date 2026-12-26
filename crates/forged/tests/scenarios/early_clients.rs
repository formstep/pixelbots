//! What connects while forged still starts, as the session of a run it took
//! up may: it waits until forged serves, or hears that it won't.

use crate::harness::WAIT;
use forge_proto::{HelloParams, PROTOCOL_VERSION, Request, encode, method};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

/// A forged held back before it opens a factory, and so before it takes up
/// a run: the list of them is a pipe, which it waits to read.
struct Held {
    home: tempfile::TempDir,
    stop: CancellationToken,
    forged: JoinHandle<anyhow::Result<()>>,
}

impl Held {
    fn start() -> Self {
        let home = tempfile::tempdir().expect("a home");
        nix::unistd::mkfifo(&list(home.path()), nix::sys::stat::Mode::S_IRWXU).expect("a pipe");
        let cfg = forged::DaemonConfig::in_dir(home.path().to_path_buf());
        let stop = CancellationToken::new();
        let forged = tokio::spawn(forged::serve_until(cfg, stop.clone().cancelled_owned()));
        Self { home, stop, forged }
    }

    fn socket(&self) -> PathBuf {
        self.home.path().join("forged.sock")
    }

    /// Say hello, then let forged go on with `factories` as its list: what
    /// it answers, or nothing if it let the client go.
    async fn hello_before(&self, factories: &'static str) -> Option<String> {
        let early = timeout(WAIT, said_hello(&self.socket())).await;
        // Whatever came of it: a thread of forged's waits for this.
        let list = list(self.home.path());
        let written = tokio::task::spawn_blocking(move || std::fs::write(list, factories)).await;
        written.expect("written").expect("the list");

        let client = early.expect("the socket is there before a factory is opened");
        let mut lines = BufReader::new(client).lines();
        let answer = timeout(WAIT, lines.next_line()).await;
        // Let go, it reads the end or that the connection was reset.
        answer.expect("it isn't left waiting").unwrap_or_default()
    }

    /// What forged ended with. Its home stays, to look at.
    async fn ended(&mut self) -> anyhow::Result<()> {
        let ended = timeout(WAIT, &mut self.forged).await.expect("forged ends");
        ended.expect("forged's task")
    }
}

/// Where forged keeps the list of its factories.
fn list(home: &Path) -> PathBuf {
    home.join("daemon.toml")
}

/// A client that has said hello, once there's a socket to say it on.
async fn said_hello(socket: &Path) -> UnixStream {
    let mut client = loop {
        match UnixStream::connect(socket).await {
            Ok(client) => break client,
            Err(_) => tokio::time::sleep(Duration::from_millis(10)).await,
        }
    };
    let hello = HelloParams {
        client: "early".into(),
        protocol: PROTOCOL_VERSION,
        session: None,
    };
    let hello = encode(&Request::new(1, method::HELLO, hello));
    client.write_all(hello.as_bytes()).await.expect("said");
    client
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_connects_as_forged_starts_is_answered_once_it_has() {
    let mut held = Held::start();
    let answer = held.hello_before("").await.expect("an answer");
    assert!(answer.contains("daemon_version"), "{answer}");
    held.stop.cancel();
    held.ended().await.expect("forged ran");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_fails_lets_its_clients_go_and_leaves_no_socket() {
    let mut held = Held::start();
    assert_eq!(held.hello_before("no list").await, None);
    let why = held.ended().await.expect_err("it can't read its list");
    assert!(why.to_string().contains("daemon.toml is invalid"), "{why}");
    assert!(list(held.home.path()).exists(), "its home is still there");
    assert!(!held.socket().exists(), "nothing is left to connect to");
}
