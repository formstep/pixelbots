//! An in-process daemon on a temporary socket, driven through the real
//! client (spec §18), with a scripted fake provider.

use forge::Client;
use forge_llm::{FakeProvider, FakeTurn};
use forge_proto::{
    EventRecord, Notification, PathParams, PostParams, PostResult, RunDetail, RunParams,
    SubscribeParams, SubscribeResult, method, notify,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

pub const WAIT: Duration = Duration::from_secs(30);

pub struct Daemon {
    pub home: tempfile::TempDir,
    pub factory: tempfile::TempDir,
    pub fake: Arc<FakeProvider>,
    socket: PathBuf,
    stop: CancellationToken,
    task: Option<tokio::task::JoinHandle<anyhow::Result<()>>>,
}

impl Daemon {
    /// A daemon serving the testkit factory, with `turns` scripted.
    pub async fn start(turns: impl IntoIterator<Item = FakeTurn>) -> Self {
        let home = tempfile::tempdir().expect("temp home");
        let factory = forge_testkit::temp_factory();
        let fake = Arc::new(FakeProvider::scripted(turns, Duration::ZERO));
        let mut d = Self {
            socket: home.path().join("forged.sock"),
            home,
            factory,
            fake,
            stop: CancellationToken::new(),
            task: None,
        };
        d.boot().await;
        let client = d.client().await;
        let _: serde_json::Value = client
            .call(
                method::FACTORY_REGISTER,
                PathParams {
                    path: d.factory.path().display().to_string(),
                },
            )
            .await
            .expect("register");
        d
    }

    async fn boot(&mut self) {
        let cfg = forged::DaemonConfig {
            fake: Some(Arc::clone(&self.fake)),
            ..forged::DaemonConfig::in_dir(self.home.path().to_path_buf())
        };
        self.stop = CancellationToken::new();
        let stop = self.stop.clone();
        self.task = Some(tokio::spawn(forged::serve_until(
            cfg,
            stop.cancelled_owned(),
        )));
        timeout(WAIT, async {
            while Client::connect(&self.socket).await.is_err() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("forged comes up");
    }

    pub fn factory_path(&self) -> &Path {
        self.factory.path()
    }

    pub async fn client(&self) -> Client {
        Client::connect(&self.socket).await.expect("connect")
    }

    /// A client subscribed to every event from the start of the log.
    pub async fn watcher(&self) -> (Client, UnboundedReceiver<Notification>) {
        let mut client = self.client().await;
        let notes = client.notifications();
        let _: SubscribeResult = client
            .call(
                method::SUBSCRIBE,
                SubscribeParams {
                    factory: None,
                    since_seq: Some(0),
                    deltas: false,
                },
            )
            .await
            .expect("subscribe");
        (client, notes)
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

pub async fn post(client: &Client, channel: &str, text: &str) -> PostResult {
    client
        .call(
            method::CHANNEL_POST,
            PostParams {
                factory: None,
                channel: channel.into(),
                text: text.into(),
            },
        )
        .await
        .expect("post")
}

pub async fn run_detail(client: &Client, run: u64) -> RunDetail {
    client
        .call(method::RUN_GET, RunParams { factory: None, run })
        .await
        .expect("run.get")
}

/// Wait for the next event of `kind` whose subject is `subject`.
pub async fn event(
    notes: &mut UnboundedReceiver<Notification>,
    kind: &str,
    subject: &str,
) -> EventRecord {
    timeout(WAIT, async {
        loop {
            let n = notes.recv().await.expect("notification");
            if n.method == notify::EVENT {
                let e: EventRecord = serde_json::from_value(n.params).expect("an event");
                if e.kind == kind && e.subject == subject {
                    return e;
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {kind} event for {subject}"))
}
