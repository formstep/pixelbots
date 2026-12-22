//! An in-process daemon on a temporary socket, driven through the real
//! client (spec §18). Its bots' sessions are the fake `claude`
//! (`forge-fake-claude`), served Forge's tools by the real `forged mcp`;
//! their model is the test's scripted [`FakeProvider`], on a socket.

use forge::Client;
use forge_core::{Clock, SystemClock};
use forge_llm::{ChatMessage, FakeProvider, FakeTurn, Role};
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalListParams, ApprovalNotice, ApprovalParams,
    ApprovalResolveParams, EventQueryParams, EventRecord, GitRestoreParams, GitSnapshotsParams,
    GrantScope, HistoryParams, MessageInfo, Notification, PathParams, PostParams, PostResult,
    ProjectInfo, ProjectLinkParams, RestoreResult, RpcError, RunDetail, RunListParams, RunParams,
    RunSummary, SnapshotInfo, SubscribeParams, SubscribeResult, method, notify,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

pub const WAIT: Duration = Duration::from_secs(30);

pub struct Daemon {
    pub home: tempfile::TempDir,
    /// The folder holding the factory: the factory itself, or a project
    /// with the factory in `forge-dev/` (see [`Daemon::start_nested`]).
    pub root: tempfile::TempDir,
    factory: PathBuf,
    pub fake: Arc<FakeProvider>,
    socket: PathBuf,
    /// Settings for the fake `claude`, taken at the next (re)start.
    pub session_env: Vec<(String, String)>,
    /// How long a session may say nothing, from the next (re)start.
    pub starts_within: Duration,
    /// Run bots in the real Claude Code with your login environment, from
    /// the next (re)start: only for tests you opt in to.
    pub real_claude: bool,
    /// The Mac's name, for `[automations] host`, from the next (re)start.
    pub mac: String,
    /// The Mac's clock.
    pub clock: Arc<Ahead>,
    /// Where GitHub is, from the next (re)start.
    pub github: Option<String>,
    /// The notifications you'd have seen, across restarts.
    pub noticed: UnboundedReceiver<forged::Notice>,
    notices: forged::Notices,
    stop: CancellationToken,
    task: Option<tokio::task::JoinHandle<anyhow::Result<()>>>,
}

/// The test Mac's name.
pub const MAC: &str = "test-mac";

/// The real clock, moved ahead as a Mac's is when it wakes: timers didn't
/// go on meanwhile.
#[derive(Debug, Default)]
pub struct Ahead(AtomicI64);

impl Ahead {
    pub fn sleep(&self, time: Duration) {
        let ms = i64::try_from(time.as_millis()).expect("a short sleep");
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for Ahead {
    fn now_ms(&self) -> i64 {
        SystemClock.now_ms() + self.0.load(Ordering::SeqCst)
    }
}

impl Daemon {
    /// A daemon serving the testkit factory, with `turns` scripted.
    pub async fn start(turns: impl IntoIterator<Item = FakeTurn>) -> Self {
        Self::start_with(turns, |_| {}).await
    }

    /// Like [`Daemon::start`], with the factory changed by `setup` first.
    pub async fn start_with(
        turns: impl IntoIterator<Item = FakeTurn>,
        setup: impl FnOnce(&Path),
    ) -> Self {
        let root = forge_testkit::temp_factory();
        let factory = root.path().to_path_buf();
        setup(&factory);
        Self::serve(turns, root, factory).await
    }

    /// A daemon serving the testkit factory in the `forge-dev/` folder of a
    /// project, as Forge's own repository holds its factory; `setup` gets
    /// the project's folder.
    pub async fn start_nested(
        turns: impl IntoIterator<Item = FakeTurn>,
        setup: impl FnOnce(&Path),
    ) -> Self {
        let root = tempfile::tempdir().expect("a project");
        let factory = root.path().join("forge-dev");
        forge_testkit::write_factory(&factory);
        setup(root.path());
        Self::serve(turns, root, factory).await
    }

    /// A daemon serving the factory the test made in `root`, such as a
    /// clone of another's.
    pub async fn start_in(
        turns: impl IntoIterator<Item = FakeTurn>,
        root: tempfile::TempDir,
    ) -> Self {
        let factory = root.path().to_path_buf();
        Self::serve(turns, root, factory).await
    }

    async fn serve(
        turns: impl IntoIterator<Item = FakeTurn>,
        root: tempfile::TempDir,
        factory: PathBuf,
    ) -> Self {
        let home = tempfile::tempdir().expect("temp home");
        let fake = Arc::new(FakeProvider::scripted(turns, Duration::ZERO));
        let model = tokio::net::UnixListener::bind(home.path().join("model.sock"))
            .expect("the fake model's socket");
        // Lives as long as the test's runtime, across restarts.
        tokio::spawn(forge_llm::serve(Arc::clone(&fake), model));
        let (told, noticed) = tokio::sync::mpsc::unbounded_channel();
        let mut d = Self {
            socket: home.path().join("forged.sock"),
            home,
            root,
            factory,
            fake,
            session_env: Vec::new(),
            starts_within: WAIT,
            real_claude: false,
            mac: MAC.into(),
            clock: Arc::default(),
            github: None,
            noticed,
            notices: forged::Notices::Told(told),
            stop: CancellationToken::new(),
            task: None,
        };
        d.boot().await;
        let client = d.client().await;
        let _: serde_json::Value = client
            .call(
                method::FACTORY_REGISTER,
                PathParams {
                    path: d.factory.display().to_string(),
                },
            )
            .await
            .expect("register");
        d
    }

    pub async fn boot(&mut self) {
        let model = self.home.path().join("model.sock");
        let cfg = if self.real_claude {
            forged::DaemonConfig {
                bridge: env!("CARGO_BIN_EXE_forged").into(),
                ..forged::DaemonConfig::in_dir(self.home.path().to_path_buf())
            }
        } else {
            forged::DaemonConfig {
                claude: Some(env!("CARGO_BIN_EXE_forge-fake-claude").into()),
                bridge: env!("CARGO_BIN_EXE_forged").into(),
                session_env: [("FORGE_FAKE_MODEL".into(), model.display().to_string())]
                    .into_iter()
                    .chain(self.session_env.iter().cloned())
                    .collect(),
                starts_within: self.starts_within,
                login_env: Some(login_env(self.home.path())),
                // Pages "from outside" are served here.
                browser: forged::BrowserConfig {
                    chrome: None,
                    resolve: vec![("outside.test".into(), std::net::Ipv4Addr::LOCALHOST.into())],
                },
                here: forged::Here {
                    name: Some(self.mac.clone()),
                    clock: Arc::clone(&self.clock) as Arc<dyn Clock>,
                    zone: jiff::tz::TimeZone::UTC,
                    looks_every: Duration::from_millis(50),
                },
                notices: self.notices.clone(),
                github: forged::github::GithubConfig {
                    api: self.github.clone(),
                    looks_every: Duration::from_millis(50),
                    reviews_a_look: 2,
                },
                ..forged::DaemonConfig::in_dir(self.home.path().to_path_buf())
            }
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
        &self.factory
    }

    /// forged's socket.
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// Where forged keeps the factory's own data.
    pub fn factory_data(&self) -> PathBuf {
        self.home.path().join("factories/test-factory")
    }

    /// The folder a run's session runs in.
    pub fn session_dir(&self, run_id: &str) -> PathBuf {
        self.home.path().join("sessions").join(run_id)
    }

    /// Stop the daemon cleanly and wait until it has.
    pub async fn stop(&mut self) {
        self.stop.cancel();
        if let Some(task) = self.task.take() {
            timeout(WAIT, task)
                .await
                .expect("forged stops")
                .expect("forged's task")
                .expect("forged ran");
        }
    }

    /// Start the daemon again on the same home, with the same fake model.
    pub async fn restart(&mut self) {
        self.stop().await;
        self.boot().await;
    }

    /// What the factory's database holds, its write-ahead log included
    /// (the daemon's latest writes are there until a checkpoint), as text
    /// to look in.
    pub fn stored(&self) -> String {
        ["forge.db", "forge.db-wal"]
            .iter()
            .filter_map(|f| {
                std::fs::read(self.home.path().join("factories/test-factory").join(f)).ok()
            })
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .collect()
    }

    /// The factory's database, for setting up what a crash leaves behind.
    /// Only while the daemon is stopped.
    pub fn store(&self) -> forge_store::Store {
        let db = self.home.path().join("factories/test-factory/forge.db");
        forge_store::Store::open(&db).expect("open the store")
    }

    /// Make run `number` one from before budgets were kept: it has none.
    pub async fn forget_budget(&self, number: u64) {
        let number = i64::try_from(number).expect("a run number");
        self.store()
            .write(0, move |tx| {
                tx.conn()
                    .execute("UPDATE runs SET budget = NULL WHERE number = ?1", [number])?;
                Ok(())
            })
            .await
            .expect("forget the budget");
    }

    /// Take run `number` out of waiting (suspended), as if something other
    /// than your answer had moved it on.
    pub async fn stop_waiting(&self, number: u64) {
        let number = i64::try_from(number).expect("a run number");
        self.store()
            .write(0, move |tx| {
                let run = forge_store::runs::by_number(tx.conn(), number)?.expect("the run");
                forge_store::runs::set_status(
                    tx,
                    &run.id,
                    forge_core::run::RunStatus::Suspended,
                    None,
                    None,
                )
            })
            .await
            .expect("suspend the run");
    }

    /// Link `dir` as the project `app`; returns its real path.
    pub async fn link(&self, dir: &Path) -> PathBuf {
        let linked: ProjectInfo = self
            .client()
            .await
            .call(
                method::PROJECT_LINK,
                ProjectLinkParams {
                    factory: None,
                    project: "app".into(),
                    path: dir.display().to_string(),
                },
            )
            .await
            .expect("link the project");
        PathBuf::from(linked.path)
    }

    /// Link `dir` as project `app` the way a hand-edited or older
    /// `local.toml` does, past the checks `project.link` makes: forged
    /// restarts to read it.
    pub async fn link_in_local_toml(&mut self, dir: &Path) {
        self.stop().await;
        let local = self.home.path().join("factories/test-factory/local.toml");
        let text = format!(
            "{}\n[projects.app]\npath = {:?}\n",
            std::fs::read_to_string(&local).unwrap_or_default(),
            dir.display().to_string()
        );
        std::fs::write(&local, text).expect("write local.toml");
        self.boot().await;
    }

    pub async fn client(&self) -> Client {
        Client::connect(&self.socket).await.expect("connect")
    }

    /// A client subscribed to every event from the start of the log.
    pub async fn watcher(&self) -> (Client, UnboundedReceiver<Notification>) {
        self.watcher_after(0).await
    }

    /// A client subscribed to the events after `seq`.
    pub async fn watcher_after(&self, seq: i64) -> (Client, UnboundedReceiver<Notification>) {
        self.subscribed(SubscribeParams {
            factory: None,
            since_seq: Some(seq),
            deltas: false,
        })
        .await
    }

    /// A client subscribed to every event, and to bots' replies as they're
    /// written (`run.delta`).
    pub async fn streams(&self) -> (Client, UnboundedReceiver<Notification>) {
        self.subscribed(SubscribeParams {
            factory: None,
            since_seq: Some(0),
            deltas: true,
        })
        .await
    }

    async fn subscribed(
        &self,
        params: SubscribeParams,
    ) -> (Client, UnboundedReceiver<Notification>) {
        let mut client = self.client().await;
        let notes = client.notifications();
        let _: SubscribeResult = client
            .call(method::SUBSCRIBE, params)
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

/// The messages in `channel`, oldest first.
pub async fn history(client: &Client, channel: &str) -> Vec<MessageInfo> {
    client
        .call(
            method::CHANNEL_HISTORY,
            HistoryParams {
                factory: None,
                channel: channel.into(),
                before: None,
                limit: 200,
            },
        )
        .await
        .expect("channel.history")
}

/// The asks that wait for your answer, newest first.
pub async fn approvals(client: &Client) -> Vec<ApprovalInfo> {
    let params = ApprovalListParams {
        factory: None,
        all: false,
        limit: 100,
    };
    let listed = client.call(method::APPROVAL_LIST, params).await;
    listed.expect("approval.list")
}

/// Every ask, answered or waiting, newest first.
pub async fn all_approvals(client: &Client) -> Vec<ApprovalInfo> {
    let params = ApprovalListParams {
        factory: None,
        all: true,
        limit: 100,
    };
    let listed = client.call(method::APPROVAL_LIST, params).await;
    listed.expect("approval.list")
}

/// The runs, newest first.
pub async fn runs(client: &Client) -> Vec<RunSummary> {
    let params = RunListParams {
        factory: None,
        limit: 100,
    };
    client
        .call(method::RUN_LIST, params)
        .await
        .expect("run.list")
}

/// Why forged refused a call: any other failure isn't one a scenario
/// expects.
pub fn rpc(e: forge::ClientError) -> RpcError {
    match e {
        forge::ClientError::Rpc(refused) => refused,
        other => panic!("forged didn't answer the call: {other}"),
    }
}

/// What Forge's notices in `channel` say about approvals, oldest first, as
/// its history has them. The `message.posted` events that brought them
/// live say the same: that's checked here.
pub async fn approval_notices(client: &Client, channel: &str) -> Vec<ApprovalNotice> {
    let history = history(client, channel).await;
    let posted: Vec<MessageInfo> = events(client)
        .await
        .into_iter()
        .filter(|e| e.kind == "message.posted")
        .map(|e| serde_json::from_value(e.data).expect("a message"))
        .filter(|m: &MessageInfo| m.channel == channel)
        .collect();
    let about = |messages: Vec<MessageInfo>| -> Vec<ApprovalNotice> {
        messages.into_iter().filter_map(|m| m.approval).collect()
    };
    let (history, posted) = (about(history), about(posted));
    assert_eq!(history, posted, "history and the events say the same");
    history
}

pub async fn run_detail(client: &Client, run: u64) -> RunDetail {
    client
        .call(method::RUN_GET, RunParams { factory: None, run })
        .await
        .expect("run.get")
}

/// The login environment commands see in tests: a known `PATH` (led by
/// `home/bin` when a test made one), a home, a variable a bot may list,
/// and a key no command may see.
pub fn login_env(home: &Path) -> BTreeMap<String, String> {
    let bin = home.join("bin");
    let path = if bin.is_dir() {
        format!("{}:/usr/bin:/bin", bin.display())
    } else {
        "/usr/bin:/bin".into()
    };
    BTreeMap::from([
        ("PATH".into(), path),
        ("HOME".into(), home.display().to_string()),
        ("EXTRA".into(), "listed".into()),
        ("XAI_API_KEY".into(), "xai-not-for-commands".into()),
    ])
}

/// What the model was sent from the chat, in the last request.
pub fn chat_seen(d: &Daemon) -> String {
    let last = d.fake.requests().pop().expect("a request");
    last.messages
        .into_iter()
        .filter(|m| m.role == Role::User)
        .map(|m| m.content)
        .collect::<Vec<_>>()
        .join("\n---\n")
}

/// Load the factory again, as after an edit outside Forge.
pub async fn reload(client: &Client) -> forge_proto::FactorySummary {
    client
        .call(
            method::FACTORY_RELOAD,
            forge_proto::FactoryParams { factory: None },
        )
        .await
        .expect("factory.reload")
}

/// A third bot in the factory, `qa`, on another model than the testkit's
/// two, with no permissions of its own.
pub fn qa_bot(factory: &Path) {
    forge_testkit::write(
        factory,
        "bots/qa/bot.toml",
        "[bot]\nid = \"qa\"\nname = \"QA\"\n\n[model]\nmodel = \"opus\"\n",
    );
    forge_testkit::write(factory, "bots/qa/system.md", "Test it.");
}

/// Append TOML to a testkit bot's `bot.toml`.
pub fn bot_toml(factory: &Path, bot: &str, toml: &str) {
    let path = factory.join(format!("bots/{bot}/bot.toml"));
    let mut text = std::fs::read_to_string(&path).expect("bot.toml");
    text.push('\n');
    text.push_str(toml);
    text.push('\n');
    std::fs::write(path, text).expect("write bot.toml");
}

/// Give a testkit bot these `[permissions.files]` modes, e.g. `read = "always"`.
pub fn file_permissions(factory: &Path, bot: &str, modes: &str) {
    bot_toml(factory, bot, &format!("[permissions.files]\n{modes}"));
}

/// The model asks to run `line`.
pub fn command(line: &str) -> FakeTurn {
    FakeTurn::call("", "run_command", &serde_json::json!({ "command": line }))
}

/// The tool results in a model request, in order.
pub fn tool_results(messages: &[ChatMessage]) -> Vec<String> {
    messages
        .iter()
        .filter(|m| m.role == Role::Tool)
        .map(|m| m.content.clone())
        .collect()
}

/// Forge's note to the model when its session went on after a stop: what
/// became of the calls it was stopped at. Claude Code's own result for such
/// a call only says it was cut off.
pub fn resume_note(d: &Daemon) -> String {
    d.fake
        .requests()
        .pop()
        .expect("a request")
        .messages
        .into_iter()
        .rev()
        .find(|m| m.role == Role::User && m.content.starts_with("Forge paused this session"))
        .expect("a resume note")
        .content
}

/// The tool results the model was sent last, in order.
pub fn last_results(d: &Daemon) -> Vec<String> {
    tool_results(&d.fake.requests().pop().expect("a request").messages)
}

/// Run git as the test, not as a bot: with none of your git
/// configuration (signing, hooks, templates), as a fixed author.
pub use forge_testkit::git::run as git;

/// The snapshots Forge saved, newest first.
pub async fn snapshots(client: &Client) -> Vec<SnapshotInfo> {
    let params = GitSnapshotsParams {
        factory: None,
        limit: 50,
    };
    client
        .call(method::GIT_SNAPSHOTS, params)
        .await
        .expect("the snapshots")
}

/// Put snapshot `id` back, as `/git restore` does.
pub async fn restore(client: &Client, id: u64) -> Result<RestoreResult, forge::ClientError> {
    let params = GitRestoreParams { factory: None, id };
    client.call(method::GIT_RESTORE, params).await
}

/// Post `text` in `#all` and wait for the run it starts to end as `status`.
pub async fn run_to_end(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    text: &str,
    status: &str,
) -> RunDetail {
    let posted = post(client, "all", text).await;
    let number = posted.runs[0].number;
    event(notes, &format!("run.{status}"), &format!("run:{number}")).await;
    run_detail(client, number).await
}

/// Post `text` in `#all`, answer each permission ask it raises in turn,
/// and wait for its run to end as `status`.
pub async fn run_answering(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    text: &str,
    answers: &[(GrantScope, Option<&str>)],
    status: &str,
) -> RunDetail {
    let posted = post(client, "all", text).await;
    let number = posted.runs[0].number;
    for (answer, command) in answers {
        let asked = next_ask(notes).await;
        resolve(client, asked, *answer, *command)
            .await
            .expect("the answer is taken");
    }
    event(notes, &format!("run.{status}"), &format!("run:{number}")).await;
    run_detail(client, number).await
}

/// Wait for the next event `wanted` picks; `what` names it if none comes,
/// with the events that came instead.
pub async fn next_event(
    notes: &mut UnboundedReceiver<Notification>,
    what: &str,
    wanted: impl Fn(&EventRecord) -> bool,
) -> EventRecord {
    let mut others = Vec::new();
    timeout(WAIT, async {
        loop {
            let n = notes.recv().await.expect("notification");
            if n.method == notify::EVENT {
                let e: EventRecord = serde_json::from_value(n.params).expect("an event");
                if wanted(&e) {
                    return e;
                }
                others.push(format!("{} {} {}", e.kind, e.subject, e.data));
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {what}; what came instead:\n{}", others.join("\n")))
}

/// Wait for the next ask of `kind`; returns its approval id.
pub async fn next_ask_id(notes: &mut UnboundedReceiver<Notification>, kind: ApprovalKind) -> u64 {
    let what = format!("{} ask", kind.as_str());
    let e = next_event(notes, &what, |e| {
        e.kind == "approval.requested" && e.data["kind"] == kind.as_str()
    })
    .await;
    e.data["id"].as_u64().expect("an approval id")
}

/// Wait for the next permission ask; returns its approval id.
pub async fn next_ask(notes: &mut UnboundedReceiver<Notification>) -> u64 {
    next_ask_id(notes, ApprovalKind::Permission).await
}

/// Wait for the next ask of `kind` and read it.
pub async fn next_ask_of(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    kind: ApprovalKind,
) -> ApprovalInfo {
    let id = next_ask_id(notes, kind).await;
    client
        .call(method::APPROVAL_GET, ApprovalParams { factory: None, id })
        .await
        .expect("approval.get")
}

/// What a permission ask is about; it must be one.
pub fn permission(a: &ApprovalInfo) -> &forge_proto::PermissionAsk {
    match &a.ask {
        forge_proto::Ask::Permission(p) => p,
        other => panic!("not a permission ask: {other:?}"),
    }
}

/// What a budget ask is about; it must be one.
pub fn budget(a: &ApprovalInfo) -> &forge_proto::BudgetAsk {
    match &a.ask {
        forge_proto::Ask::Budget(b) => b,
        other => panic!("not a budget ask: {other:?}"),
    }
}

/// What a trust ask is about; it must be one.
pub fn trust(a: &ApprovalInfo) -> &forge_proto::TrustAsk {
    match &a.ask {
        forge_proto::Ask::Trust(t) => t,
        other => panic!("not a trust ask: {other:?}"),
    }
}

/// Answer an approval.
pub async fn resolve(
    client: &Client,
    id: u64,
    answer: GrantScope,
    command: Option<&str>,
) -> Result<ApprovalInfo, forge_proto::RpcError> {
    client
        .call(
            method::APPROVAL_RESOLVE,
            ApprovalResolveParams {
                factory: None,
                id,
                answer,
                command: command.map(String::from),
            },
        )
        .await
        .map_err(|e| match e {
            forge::ClientError::Rpc(rpc) => rpc,
            other => panic!("the call failed: {other}"),
        })
}

/// Every ask stored, as the store reads it back; stops the daemon.
pub async fn stored_asks(d: &mut Daemon) -> Vec<String> {
    d.stop().await;
    d.store()
        .read(|c| forge_store::approvals::recent(c, 50))
        .await
        .expect("the asks")
        .into_iter()
        .map(|a| format!("{:?}", a.ask))
        .collect()
}

/// Every event in the log so far, oldest first.
pub async fn events(client: &Client) -> Vec<EventRecord> {
    client
        .call(
            method::EVENT_QUERY,
            EventQueryParams {
                factory: None,
                after_seq: Some(0),
                before_seq: None,
                kind: None,
                text: None,
                limit: 1000,
            },
        )
        .await
        .expect("event.query")
}

/// Wait for the next event of `kind` whose subject is `subject`.
pub async fn event(
    notes: &mut UnboundedReceiver<Notification>,
    kind: &str,
    subject: &str,
) -> EventRecord {
    let what = format!("{kind} event for {subject}");
    next_event(notes, &what, |e| e.kind == kind && e.subject == subject).await
}
