//! An in-process daemon on a temporary socket, driven through the real
//! client (spec §18). Its bots' sessions are the fake `claude`
//! (`forge-fake-claude`), served Forge's tools by the real `forged mcp`;
//! their model is the test's scripted [`FakeModel`], on a socket.

#[path = "harness/awaited.rs"]
mod awaited;
#[path = "harness/calls.rs"]
mod calls;
#[path = "harness/clock.rs"]
mod clock;
#[path = "harness/model.rs"]
mod model;
#[path = "harness/phone.rs"]
mod phone;

pub use awaited::{
    event, eventually, held, next_ask, next_ask_id, next_ask_of, next_event, run_answering,
    run_to_end,
};
pub use calls::{
    all_approvals, approval, approval_notices, approvals, asked_by_runs, assert_refused, budget,
    call, edit_proposal, events, history, incidents, link_folder, load_refused, make_project,
    not_done, permission, post, project_of, projects, refusal, reload, resolve, restore, rpc,
    run_detail, runs, snapshots, stored_asks, tainted, trust, works_in,
};
pub use clock::Ahead;
pub use model::{
    FORGES_WORDS, all_results, asked, asked_with, chat_seen, command, last_results, resume_note,
    saying, stored_results, tool_results, writes,
};
pub use phone::is_for_a_phone;

use forge::Client;
use forge_core::Clock;
use forge_llm::{FakeModel, FakeTurn};
use forge_proto::{Notification, PathParams, SubscribeParams, SubscribeResult, method};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

/// How long a test waits for one thing. A Mac that also builds takes a minute
/// for a merge with its checks; nothing passes by waiting this long.
pub const WAIT: Duration = Duration::from_secs(60);

pub struct Daemon {
    pub home: tempfile::TempDir,
    /// The folder holding the factory: the factory itself, or a project
    /// with the factory in `forge/` (see [`Daemon::start_nested`]).
    pub root: tempfile::TempDir,
    factory: PathBuf,
    pub fake: Arc<FakeModel>,
    socket: PathBuf,
    /// Settings for the fake `claude`, taken at the next (re)start.
    pub session_env: Vec<(String, String)>,
    /// How long a session may say nothing, from the next (re)start.
    pub starts_within: Duration,
    /// How long a session may take to say your limits, from the next
    /// (re)start.
    pub limits_within: Duration,
    /// The `claude` forged is started with, from the next (re)start: the fake
    /// one, or `None` to have it look on the login environment's `PATH`.
    pub claude: Option<PathBuf>,
    /// Run bots in the real Claude Code with your login environment, from
    /// the next (re)start: only for tests you opt in to.
    pub real_claude: bool,
    /// Folders of programs put first on the login environment's `PATH`,
    /// from the next (re)start.
    pub programs: Vec<PathBuf>,
    /// The Mac's name, for `[routines] host`, from the next (re)start.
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

/// The testkit factory's main project: registered without a folder, it's
/// named after the factory.
pub const MAIN: &str = "test-factory";

/// Switch the lead's own reports off in the testkit factory in `factory`.
fn without_reports(factory: &Path) {
    let off = forge_testkit::FORGE_TOML.replace("[chat]\n", "[chat]\nreports = false\n");
    forge_testkit::write(factory, "forge.toml", &off);
}

impl Daemon {
    /// A daemon serving the testkit factory, with `turns` scripted.
    pub async fn start(turns: impl IntoIterator<Item = FakeTurn>) -> Self {
        Self::start_with(turns, |_| {}).await
    }

    /// Like [`Daemon::start`], with the factory changed by `setup` first.
    ///
    /// The lead reports nothing by itself, unless `setup` writes a
    /// `forge.toml` of its own: a report
    /// comes 30 seconds after what it's about, so on a busy Mac it would be a
    /// run between a test's own, and take one of its turns.
    pub async fn start_with(
        turns: impl IntoIterator<Item = FakeTurn>,
        setup: impl FnOnce(&Path),
    ) -> Self {
        Self::reporting(turns, |factory| {
            without_reports(factory);
            setup(factory);
        })
        .await
    }

    /// Like [`Daemon::start_with`], where the lead reports by itself, as it
    /// does in a factory that says nothing of it.
    pub async fn reporting(
        turns: impl IntoIterator<Item = FakeTurn>,
        setup: impl FnOnce(&Path),
    ) -> Self {
        let root = forge_testkit::temp_factory();
        let factory = root.path().to_path_buf();
        setup(&factory);
        Self::serve(turns, root, factory).await
    }

    /// A daemon that serves no factory yet. One a test makes with the id
    /// [`MAIN`] in [`Daemon::factory_path`] is the one it serves then.
    pub async fn without_a_factory(turns: impl IntoIterator<Item = FakeTurn>) -> Self {
        let root = tempfile::tempdir().expect("a folder");
        let factory = root.path().join("factory");
        Self::up(turns, root, factory).await
    }

    /// Like [`Daemon::start_with`], with its main project working in a new
    /// folder, `app`.
    pub async fn start_in_app(
        turns: impl IntoIterator<Item = FakeTurn>,
        setup: impl FnOnce(&Path),
    ) -> (Self, tempfile::TempDir) {
        let d = Self::start_with(turns, setup).await;
        let dir = d.new_project(&[]).await;
        (d, dir)
    }

    /// A daemon serving the testkit factory in the `forge/` folder of a
    /// project, as Forge's own repository holds its factory; `setup` gets
    /// the project's folder.
    pub async fn start_nested(
        turns: impl IntoIterator<Item = FakeTurn>,
        setup: impl FnOnce(&Path),
    ) -> Self {
        let root = tempfile::tempdir().expect("a project");
        let factory = root.path().join("forge");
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
        let d = Self::up(turns, root, factory).await;
        forge_store::seed_empty_store(&d.factory_data()).expect("empty store");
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

    async fn up(
        turns: impl IntoIterator<Item = FakeTurn>,
        root: tempfile::TempDir,
        factory: PathBuf,
    ) -> Self {
        let home = tempfile::tempdir().expect("temp home");
        let fake = Arc::new(FakeModel::scripted(turns, Duration::ZERO));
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
            limits_within: WAIT,
            claude: Some(env!("CARGO_BIN_EXE_forge-fake-claude").into()),
            real_claude: false,
            programs: Vec::new(),
            mac: MAC.into(),
            clock: Arc::default(),
            github: None,
            noticed,
            notices: forged::Notices::Told(told),
            stop: CancellationToken::new(),
            task: None,
        };
        d.boot().await;
        d
    }

    pub async fn boot(&mut self) {
        let model = self.home.path().join("model.sock");
        let mut login_env = login_env(self.home.path());
        for folder in &self.programs {
            let path = format!("{}:{}", folder.display(), login_env["PATH"]);
            login_env.insert("PATH".into(), path);
        }
        let cfg = if self.real_claude {
            forged::DaemonConfig {
                bridge: env!("CARGO_BIN_EXE_forged").into(),
                ..forged::DaemonConfig::in_dir(self.home.path().to_path_buf())
            }
        } else {
            forged::DaemonConfig {
                claude: self.claude.clone(),
                bridge: env!("CARGO_BIN_EXE_forged").into(),
                session_env: [
                    ("FORGE_FAKE_MODEL".into(), model.display().to_string()),
                    (
                        "FORGE_FAKE_CLOCK".into(),
                        self.clock.for_sessions().display().to_string(),
                    ),
                ]
                .into_iter()
                .chain(self.session_env.iter().cloned())
                .collect(),
                starts_within: self.starts_within,
                limits_within: self.limits_within,
                login_env: Some(login_env),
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
        self.answers().await;
    }

    /// Wait until forged takes a client.
    pub async fn answers(&self) {
        eventually("forged comes up", async || {
            Client::connect(&self.socket).await.ok()
        })
        .await;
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

    /// A seed fixture that enforces the stopped-daemon requirement.
    pub fn stopped_store(&self) -> forge_store::Store {
        assert!(
            self.task.is_none(),
            "stop the daemon before seeding its store"
        );
        self.store()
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

    /// Link `dir` as the folder `app`, which the main project works in from
    /// now on; returns its real path.
    pub async fn link(&self, dir: &Path) -> PathBuf {
        let client = self.client().await;
        let linked = link_folder(&client, "app", dir).await;
        works_in(&client, MAIN, "app").await;
        PathBuf::from(linked.path)
    }

    /// Another factory on this Mac, `zeta`, which `setup` may change first,
    /// with `project` linked in it as the folder `app`, where its main
    /// project works. Its folder must outlive the daemon.
    pub async fn another_factory(
        &self,
        project: &Path,
        setup: impl FnOnce(&Path),
    ) -> tempfile::TempDir {
        let other = tempfile::tempdir().expect("a folder");
        forge_testkit::write_factory(other.path());
        let toml = forge_testkit::FORGE_TOML.replace("test-factory", "zeta");
        forge_testkit::write(other.path(), "forge.toml", &toml);
        setup(other.path());
        let client = self.client().await;
        let path = |at: &Path| at.display().to_string();
        let folder = json!({ "name": "app", "path": path(project) });
        for (method, params) in [
            (
                method::FACTORY_REGISTER,
                json!({ "path": path(other.path()) }),
            ),
            (
                method::FOLDER_LINK,
                json!({ "factory": "zeta", "folder": folder }),
            ),
            (
                method::PROJECT_CHANGE,
                json!({ "factory": "zeta", "name": "zeta", "folder": { "to": "app" } }),
            ),
        ] {
            let _: serde_json::Value = call(&client, method, params).await;
        }
        other
    }

    /// A new project folder with these files, linked as `app`, where the main
    /// project works; it's there as long as what's returned.
    pub async fn new_project(&self, files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a folder");
        for (path, text) in files {
            forge_testkit::write(dir.path(), path, text);
        }
        self.link(dir.path()).await;
        dir
    }

    /// Make the project `name`, which works in a folder of that name that
    /// isn't linked on this Mac: forged restarts to read it.
    pub async fn project_elsewhere(&mut self, name: &str) {
        self.stop().await;
        let slug = forge_core::Slug::new(name).expect("a slug");
        let new = forge_store::projects::NewProject {
            folder: Some(slug.clone()),
            name: slug,
            about: String::new(),
            columns: None,
            bots: Vec::new(),
        };
        let now = self.clock.now_ms();
        let make = move |tx: &mut forge_store::Tx<'_>| forge_store::projects::make(tx, &new);
        self.store().write(now, make).await.expect("the project");
        self.boot().await;
    }

    /// Link `dir` as [`Daemon::link`] does, but the way a hand-edited
    /// `local.toml` does, past the checks `folder.link` makes: forged
    /// restarts to read it.
    pub async fn link_in_local_toml(&mut self, dir: &Path) {
        self.stop().await;
        let local = self.home.path().join("factories/test-factory/local.toml");
        let text = format!(
            "{}\n[folders.app]\npath = {:?}\n",
            std::fs::read_to_string(&local).unwrap_or_default(),
            dir.display().to_string()
        );
        std::fs::write(&local, text).expect("write local.toml");
        let slug = |s| forge_core::Slug::new(s).expect("a slug");
        let there = forge_store::projects::Change {
            folder: Some(forge_store::cards::Set::To(slug("app"))),
            ..forge_store::projects::Change::default()
        };
        let named = move |tx: &mut forge_store::Tx<'_>| {
            forge_store::projects::change(tx, &slug(MAIN), &there)
        };
        self.store().write(0, named).await.expect("it works there");
        self.boot().await;
    }

    pub async fn client(&self) -> Client {
        Client::connect(&self.socket).await.expect("connect")
    }

    /// A client subscribed to every event from the start of the log.
    pub async fn watcher(&self) -> (Client, UnboundedReceiver<Notification>) {
        self.watcher_after(0).await
    }

    /// A client subscribed to the events of the factory `factory`, where
    /// there's more than one.
    pub async fn watcher_of(&self, factory: &str) -> (Client, UnboundedReceiver<Notification>) {
        self.subscribed(SubscribeParams {
            factory: Some(factory.into()),
            since_seq: Some(0),
            deltas: false,
        })
        .await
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

/// Make developer the lead, so that [`incidents`] has no other bot: the lead
/// is in every project (spec §6.1).
pub fn developer_leads(factory: &Path) {
    let path = factory.join("forge.toml");
    let text = std::fs::read_to_string(&path).expect("forge.toml");
    let led = text.replace("default_bot = \"lead\"", "default_bot = \"developer\"");
    assert_ne!(led, text, "it names its lead");
    std::fs::write(path, led).expect("write forge.toml");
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

/// Run git as the test, not as a bot: with none of your git
/// configuration (signing, hooks, templates), as a fixed author.
pub use forge_testkit::git::run as git;

/// The developer may read and write files without asking.
pub fn may_write(factory: &Path) {
    let modes = "read = \"always\"\nwrite = \"always\"";
    file_permissions(factory, "developer", modes);
}

/// Give a testkit bot these `[permissions.board]` modes.
pub fn board_rules(factory: &Path, bot: &str, rules: &str) {
    bot_toml(factory, bot, &format!("[permissions.board]\n{rules}"));
}

/// Whether the process `pid` is there.
pub fn alive(pid: &str) -> bool {
    std::process::Command::new("kill")
        .args(["-0", pid.trim()])
        .stderr(std::process::Stdio::null())
        .status()
        .expect("kill -0")
        .success()
}

/// The worktree of `project`'s only workflow run, once it's made.
pub fn worktree_made(project: &Path) -> Option<PathBuf> {
    let listed = forge_testkit::git::worktrees(project)?;
    let mut at = listed.lines().filter_map(|l| l.strip_prefix("worktree "));
    at.find(|p| p.contains("/worktrees/")).map(Into::into)
}

/// The worktree of `project`'s only workflow run.
pub fn worktree(project: &Path) -> PathBuf {
    worktree_made(project).expect("its worktree")
}
