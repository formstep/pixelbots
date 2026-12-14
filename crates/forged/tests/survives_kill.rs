//! M0's "usable when" (spec §19), with the real binary and the real client:
//! two clients stream the same reply; `kill -9` mid-reply leaves the run
//! interrupted with its step unknown; resuming completes it.

use forge::Client;
use forge_proto::{
    EventRecord, MessageInfo, Notification, PathParams, PostParams, PostResult, RunDelta,
    RunDetail, RunParams, RunStatus, RunSummary, StepStatus, SubscribeParams, SubscribeResult,
    method, notify,
};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(20);

struct Forged {
    child: Child,
    socket: PathBuf,
}

impl Forged {
    async fn start(home: &Path) -> Self {
        let child = Command::new(env!("CARGO_BIN_EXE_forged"))
            .env("FORGE_HOME", home)
            .env("FORGE_FAKE_DELAY_MS", "60")
            .env("FORGE_LOG", "warn")
            .stdout(Stdio::null())
            .spawn()
            .expect("start forged");
        let socket = home.join("forged.sock");
        timeout(WAIT, async {
            while Client::connect(&socket).await.is_err() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("forged comes up");
        Self { child, socket }
    }

    async fn client(&self) -> Client {
        Client::connect(&self.socket).await.expect("connect")
    }

    /// SIGKILL: no chance to clean up, like a crash or `kill -9`.
    fn kill(mut self) {
        self.child.kill().expect("kill forged");
        self.child.wait().expect("reap forged");
    }
}

impl Drop for Forged {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

async fn subscribe(client: &mut Client) -> UnboundedReceiver<Notification> {
    let notes = client.notifications();
    let _: SubscribeResult = client
        .call(
            method::SUBSCRIBE,
            SubscribeParams {
                factory: None,
                since_seq: None,
                deltas: true,
            },
        )
        .await
        .expect("subscribe");
    notes
}

/// Collect streamed text for `run` until at least `words` deltas arrived.
async fn deltas(notes: &mut UnboundedReceiver<Notification>, run: u64, words: usize) -> String {
    let mut text = String::new();
    let mut count = 0;
    timeout(WAIT, async {
        while count < words {
            let n = notes.recv().await.expect("notification");
            if n.method == notify::RUN_DELTA {
                let d: RunDelta = serde_json::from_value(n.params).expect("a run.delta");
                if d.run == run {
                    text.push_str(&d.text);
                    count += 1;
                }
            }
        }
    })
    .await
    .expect("deltas arrive");
    text
}

async fn event(notes: &mut UnboundedReceiver<Notification>, kind: &str) -> EventRecord {
    timeout(WAIT, async {
        loop {
            let n = notes.recv().await.expect("notification");
            if n.method == notify::EVENT {
                let e: EventRecord = serde_json::from_value(n.params).expect("an event");
                if e.kind == kind {
                    return e;
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {kind} event"))
}

async fn run_detail(client: &Client, run: u64) -> RunDetail {
    client
        .call(method::RUN_GET, RunParams { factory: None, run })
        .await
        .expect("run.get")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_killed_daemon_leaves_an_interrupted_run_that_resumes() {
    let home = tempfile::tempdir().unwrap();
    let factory = forge_testkit::temp_factory();

    // Two clients watch one reply stream.
    let forged = Forged::start(home.path()).await;
    let mut alice = forged.client().await;
    let mut bob = forged.client().await;
    let _: serde_json::Value = alice
        .call(
            method::FACTORY_REGISTER,
            PathParams {
                path: factory.path().display().to_string(),
            },
        )
        .await
        .expect("register");
    let mut alice_notes = subscribe(&mut alice).await;
    let mut bob_notes = subscribe(&mut bob).await;

    let posted: PostResult = alice
        .call(
            method::CHANNEL_POST,
            PostParams {
                factory: None,
                channel: "all".into(),
                text: "@developer please explain the build".into(),
            },
        )
        .await
        .expect("post");
    assert_eq!(posted.runs.len(), 1);
    let run = posted.runs[0].number;

    let seen_by_alice = deltas(&mut alice_notes, run, 4).await;
    let seen_by_bob = deltas(&mut bob_notes, run, 4).await;
    assert_eq!(
        seen_by_alice, seen_by_bob,
        "both clients see the same reply"
    );
    assert!(
        seen_by_alice.starts_with("Hi, I'm Developer"),
        "{seen_by_alice}"
    );

    // Kill it mid-reply.
    forged.kill();

    // It comes back with the run interrupted and its step unknown.
    let forged = Forged::start(home.path()).await;
    let mut carol = forged.client().await;
    let detail = run_detail(&carol, run).await;
    assert_eq!(detail.run.status, RunStatus::Interrupted);
    assert_eq!(detail.steps.len(), 1);
    assert_eq!(detail.steps[0].status, StepStatus::Unknown);

    // Resuming finishes the reply.
    let mut carol_notes = subscribe(&mut carol).await;
    let resumed: RunSummary = carol
        .call(method::RUN_RESUME, RunParams { factory: None, run })
        .await
        .expect("resume");
    assert_eq!(resumed.status, RunStatus::Queued);
    event(&mut carol_notes, "run.completed").await;

    let detail = run_detail(&carol, run).await;
    assert_eq!(detail.run.status, RunStatus::Completed);
    let statuses: Vec<_> = detail.steps.iter().map(|s| s.status).collect();
    assert_eq!(statuses, [StepStatus::Unknown, StepStatus::Finished]);

    let history: Vec<MessageInfo> = carol
        .call(
            method::CHANNEL_HISTORY,
            serde_json::json!({ "channel": "all", "limit": 10 }),
        )
        .await
        .unwrap();
    let authors: Vec<_> = history.iter().map(|m| m.author.as_str()).collect();
    assert_eq!(authors, ["you", "forge", "developer"]);
    assert!(history[1].text.contains("was interrupted"));
}

#[tokio::test(flavor = "multi_thread")]
async fn clients_must_say_hello_and_speak_a_known_protocol() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let home = tempfile::tempdir().unwrap();
    let forged = Forged::start(home.path()).await;

    let stream = tokio::net::UnixStream::connect(&forged.socket)
        .await
        .unwrap();
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let mut ask = async |line: &str| {
        write.write_all(line.as_bytes()).await.unwrap();
        let reply = lines.next_line().await.unwrap().unwrap();
        serde_json::from_str::<serde_json::Value>(&reply).unwrap()
    };

    let early = ask("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"daemon.status\"}\n").await;
    assert_eq!(early["error"]["code"], forge_proto::code::HELLO_REQUIRED);

    let future = ask(
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"session.hello\",\"params\":{\"client\":\"t\",\"protocol\":99}}\n",
    )
    .await;
    assert_eq!(future["error"]["code"], forge_proto::code::VERSION_MISMATCH);

    let garbage = ask("not json\n").await;
    assert_eq!(garbage["error"]["code"], forge_proto::code::PARSE_ERROR);
}
