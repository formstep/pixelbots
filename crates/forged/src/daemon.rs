//! The daemon: registered factories, global limits, shutdown.

use crate::host::FactoryHost;
use crate::local::{Folder, Local};
use crate::platform::login_env::{self, Env};
use crate::platform::secrets::Store;
use anyhow::Context;
use forge_core::{Clock, IdGen, UuidV7};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

/// Runs at once across every factory (spec §14.1).
pub const GLOBAL_RUN_LIMIT: usize = 6;

#[derive(Debug, Clone)]
pub struct DaemonConfig {
    pub data_dir: PathBuf,
    pub socket: PathBuf,
    /// `claude`, or a stand-in for it; `None` finds `claude` on your
    /// `PATH`.
    pub claude: Option<PathBuf>,
    /// forged's own binary, which serves Forge's tools to a session as
    /// `forged mcp`.
    pub bridge: PathBuf,
    /// How long a session may say nothing after it's started before you're
    /// told, and its run waits for it.
    pub starts_within: Duration,
    /// How long the session that reads your subscription's limits may take.
    pub limits_within: Duration,
    /// Variables every session gets on top of your login environment (the
    /// fake `claude`'s settings in tests).
    pub session_env: Vec<(String, String)>,
    /// The login environment commands take their variables from. `None`
    /// captures it from your login shell the first time a command runs.
    pub login_env: Option<Env>,
    /// Where secret values are kept: files in `data_dir` unless this is
    /// your installed Forge.
    pub secrets: Store,
    /// Which Chrome runs' browsers use, and (tests only) names their
    /// proxies look up themselves.
    pub browser: crate::browser::BrowserConfig,
    /// This Mac's name, clock and time zone, by which routines start.
    pub here: crate::routines::Here,
    /// Where notifications go: macOS for your installed Forge only.
    pub notices: crate::platform::notify::Notices,
    /// Where GitHub is: none unless this is your installed Forge, or a
    /// test gives one.
    pub github: crate::github::GithubConfig,
    /// The file its log goes to, which forged keeps small; none in tests.
    pub log: Option<PathBuf>,
}

/// Claude Code takes about three seconds to its first tool call.
const STARTS_WITHIN: Duration = Duration::from_secs(60);

/// Claude Code takes about five seconds to say your limits.
const LIMITS_WITHIN: Duration = Duration::from_secs(30);

impl DaemonConfig {
    /// A daemon keeping its files in `data_dir`, with its socket there.
    pub fn in_dir(data_dir: PathBuf) -> Self {
        Self {
            socket: data_dir.join(forge_proto::paths::SOCKET_FILE),
            secrets: Store::files(&data_dir),
            data_dir,
            claude: None,
            bridge: std::env::current_exe().unwrap_or_else(|_| "forged".into()),
            starts_within: STARTS_WITHIN,
            limits_within: LIMITS_WITHIN,
            session_env: Vec::new(),
            login_env: None,
            browser: crate::browser::BrowserConfig::default(),
            here: crate::routines::Here::default(),
            notices: crate::platform::notify::Notices::default(),
            github: crate::github::GithubConfig::default(),
            log: None,
        }
    }
}

/// `daemon.toml`: the factories this daemon serves.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DaemonToml {
    #[serde(default, rename = "factory")]
    factories: Vec<Registered>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Registered {
    id: String,
    path: String,
}

#[derive(Debug)]
pub struct Daemon {
    pub cfg: DaemonConfig,
    pub clock: Arc<dyn Clock>,
    pub ids: Arc<dyn IdGen>,
    pub started_at_ms: i64,
    /// The file it was started from, as it was then: a build put in its
    /// place since runs only once forged is restarted.
    pub program: Option<forge_proto::ProgramFile>,
    pub run_slots: Arc<Semaphore>,
    factories: RwLock<BTreeMap<String, Arc<FactoryHost>>>,
    /// Held while a factory is registered: opening one takes a while, and
    /// two at once for the same folder would each open its store.
    registering: tokio::sync::Mutex<()>,
    draining: AtomicBool,
    stop: CancellationToken,
    login_env: tokio::sync::Mutex<Option<Arc<Env>>>,
    /// Bots' sessions running now, by token.
    pub sessions: Arc<crate::sessions::Sessions>,
    /// Runs' browsers (`forge browser`).
    pub browsers: crate::browser::Browsers,
    /// Your Chrome with Forge's extension in it (`forge browser read`).
    pub reader: crate::reader::Reader,
    /// The runs with a command under way (ADR 13).
    pub moving: Arc<crate::moving::Moving>,
    /// A repository's worktrees are made one at a time.
    pub worktree_turns: crate::worktrees::Turns,
    /// The factories' MCP servers that are running (spec §11).
    pub mcp: forge_mcp::Supervisor,
    /// MCP sign-ins under way (`/connect`).
    pub sign_ins: crate::mcp::SignIns,
    /// The phones paired with this Mac, and pairing one.
    pub phones: crate::phone::Phones,
    /// Your handle on this Mac.
    pub me: crate::me::Me,
    /// Whether work goes on by itself once your Claude limit resets.
    pub after_limit: crate::after_limit::AfterLimit,
    /// How much of your subscription's limits is used, as last read.
    pub limits: crate::limits::Limits,
    /// Woken when a workflow run may go on: one started, or a run ended.
    pub workflows: tokio::sync::Notify,
    /// Woken when a card may have become quiet: a run ended, or you refused
    /// one ([`crate::board::done::keep_looking`]).
    pub quieter: tokio::sync::Notify,
    /// Woken when a project is deleted, for what it leaves on disk
    /// ([`crate::erasing`]).
    pub deleted: tokio::sync::Notify,
    /// The workflow runs with a check under way, by id, and what stops
    /// its commands: a check is no run, so this is how a look knows one
    /// from a check a stopped forged cut off.
    pub checks: std::sync::Mutex<std::collections::HashMap<String, CancellationToken>>,
    /// The cards' work that comes in now ([`crate::copies::arriving`]).
    pub arriving: crate::copies::arriving::UnderWay,
    /// Work forged does on its own, that no request waits for (listing an
    /// OK'd server's tools): given up as forged stops, before the servers
    /// it may start are stopped.
    background: Mutex<JoinSet<()>>,
}

impl Daemon {
    pub async fn start(mut cfg: DaemonConfig) -> anyhow::Result<Arc<Self>> {
        // Its real path, found before any bot runs: what Forge removes in
        // it later is reached by this, a folder at a time, none of them a
        // link (`platform::beneath`), whatever a bot does to the folders
        // above.
        std::fs::create_dir_all(&cfg.data_dir)?;
        cfg.data_dir = cfg.data_dir.canonicalize()?;
        let clock = Arc::clone(&cfg.here.clock);
        // Browsers' profiles a forged that stopped without closing them
        // left behind: no browser outlives the forged that started it.
        let _ = std::fs::remove_dir_all(cfg.data_dir.join("browsers"));
        // What reading a template left (ADR 21): each is dropped once read,
        // so one here is a forged's that stopped while it read.
        for left in [crate::rpc::TEMPLATE_FETCHES, crate::rpc::TEMPLATE_TRIES] {
            let _ = std::fs::remove_dir_all(cfg.data_dir.join(left));
        }
        // Local MCP servers start in a folder of Forge's, not a project's.
        let _ = std::fs::create_dir_all(cfg.data_dir.join("mcp"));
        let secrets = cfg.secrets.clone();
        let clear = forge_mcp::Clear::new(move |text| secrets.redacted(text));
        let daemon = Arc::new(Self {
            started_at_ms: clock.now_ms(),
            program: forge_proto::ProgramFile::at(&cfg.bridge).ok(),
            clock,
            ids: Arc::new(UuidV7),
            run_slots: Arc::new(Semaphore::new(GLOBAL_RUN_LIMIT)),
            factories: RwLock::new(BTreeMap::new()),
            registering: tokio::sync::Mutex::default(),
            draining: AtomicBool::new(false),
            stop: CancellationToken::new(),
            login_env: tokio::sync::Mutex::new(None),
            sessions: Arc::default(),
            browsers: crate::browser::Browsers::default(),
            reader: crate::reader::Reader::default(),
            moving: Arc::default(),
            worktree_turns: crate::worktrees::Turns::default(),
            mcp: forge_mcp::Supervisor::caring(crate::mcp::care(clear)),
            sign_ins: crate::mcp::SignIns::default(),
            phones: crate::phone::Phones::open(&cfg),
            me: crate::me::Me::open(&cfg.data_dir),
            after_limit: crate::after_limit::AfterLimit::open(&cfg.data_dir),
            limits: crate::limits::Limits::default(),
            workflows: tokio::sync::Notify::new(),
            quieter: tokio::sync::Notify::new(),
            deleted: tokio::sync::Notify::new(),
            checks: std::sync::Mutex::default(),
            arriving: crate::copies::arriving::UnderWay::default(),
            background: Mutex::default(),
            cfg,
        });
        for reg in daemon.read_registry()?.factories {
            let host = FactoryHost::open(&daemon, &reg.id, Path::new(&reg.path), None)
                .await
                .with_context(|| format!("can't open factory {}", reg.id))?;
            daemon
                .factories
                .write()
                .expect("factories lock")
                .insert(reg.id.clone(), Arc::clone(&host));
            host.resume_after_start(&daemon).await;
        }
        Ok(daemon)
    }

    /// Your login environment, captured the first time it's needed
    /// (spec §8.2).
    pub async fn login_env(&self) -> Arc<Env> {
        let mut held = self.login_env.lock().await;
        if let Some(env) = held.as_ref() {
            return Arc::clone(env);
        }
        let env = self.capture_login_env().await;
        *held = Some(Arc::clone(&env));
        env
    }

    /// Capture the login environment again (`forge doctor`).
    pub async fn refresh_login_env(&self) -> Arc<Env> {
        let env = self.capture_login_env().await;
        *self.login_env.lock().await = Some(Arc::clone(&env));
        env
    }

    async fn capture_login_env(&self) -> Arc<Env> {
        if let Some(env) = &self.cfg.login_env {
            return Arc::new(env.clone());
        }
        let shell = login_env::default_shell();
        Arc::new(login_env::capture(&shell).await)
    }

    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    pub fn factory_dir(&self, id: &str) -> PathBuf {
        self.cfg.data_dir.join("factories").join(id)
    }

    fn registry_path(&self) -> PathBuf {
        self.cfg.data_dir.join("daemon.toml")
    }

    fn read_registry(&self) -> anyhow::Result<DaemonToml> {
        match std::fs::read_to_string(self.registry_path()) {
            Ok(text) => toml::from_str(&text)
                .with_context(|| format!("{} is invalid", self.registry_path().display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(DaemonToml::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Keep the factories served, and `new` with them.
    fn write_registry(&self, new: &Arc<FactoryHost>) -> anyhow::Result<()> {
        let mut hosts = self.hosts();
        hosts.push(Arc::clone(new));
        hosts.sort_by(|a, b| a.id.cmp(&b.id));
        let reg = DaemonToml {
            factories: hosts
                .iter()
                .map(|h| Registered {
                    id: h.id.clone(),
                    path: h.path.to_string_lossy().into_owned(),
                })
                .collect(),
        };
        let tmp = self.registry_path().with_extension("toml.tmp");
        std::fs::write(&tmp, toml::to_string(&reg)?)?;
        std::fs::rename(tmp, self.registry_path())?;
        Ok(())
    }

    pub fn hosts(&self) -> Vec<Arc<FactoryHost>> {
        self.factories
            .read()
            .expect("factories lock")
            .values()
            .cloned()
            .collect()
    }

    pub fn host(&self, id: &str) -> Option<Arc<FactoryHost>> {
        self.factories
            .read()
            .expect("factories lock")
            .get(id)
            .cloned()
    }

    /// Where bots work or have worked ([`Local::once_worked_in`]), in `host` and
    /// in every other factory registered here: one not open yet, as forged
    /// starts, has them in its file.
    pub fn folders_beside(&self, host: &FactoryHost) -> anyhow::Result<Vec<PathBuf>> {
        let open = self.hosts();
        let mut folders = host.local.once_worked_in();
        for other in open.iter().filter(|other| other.id != host.id) {
            folders.extend(other.local.once_worked_in());
        }
        for reg in self.read_registry()?.factories {
            if reg.id != host.id && !open.iter().any(|other| other.id == reg.id) {
                let (local, _) = Local::open(&self.factory_dir(&reg.id))?;
                folders.extend(local.once_worked_in());
            }
        }
        Ok(folders)
    }

    /// Register a factory folder, or return the host already serving it.
    pub async fn register(
        self: &Arc<Self>,
        id: &str,
        path: &Path,
    ) -> anyhow::Result<Arc<FactoryHost>> {
        self.register_with(id, path, None).await
    }

    /// Register a factory folder whose first project works in `code`.
    pub async fn register_with(
        self: &Arc<Self>,
        id: &str,
        path: &Path,
        code: Option<Folder>,
    ) -> anyhow::Result<Arc<FactoryHost>> {
        let _one_at_a_time = self.registering.lock().await;
        if let Some(existing) = self.host(id) {
            anyhow::ensure!(
                existing.path == path,
                "a factory with id `{id}` is already registered from {}",
                existing.path.display()
            );
            return Ok(existing);
        }
        let host = FactoryHost::open(self, id, path, code).await?;
        // Kept first: one served only until forged stops is no factory.
        self.write_registry(&host)?;
        self.factories
            .write()
            .expect("factories lock")
            .insert(id.to_string(), Arc::clone(&host));
        host.resume_after_start(self).await;
        Ok(host)
    }

    pub fn is_draining(&self) -> bool {
        self.draining.load(Ordering::SeqCst)
    }

    /// Ask the daemon to stop (it exits; launchd starts it again).
    pub fn request_stop(&self) {
        self.stop.cancel();
    }

    pub async fn stopped(&self) {
        self.stop.cancelled().await;
    }

    /// Do `work` in the background until it's done or forged stops; while
    /// forged stops, it isn't started.
    pub fn in_background(&self, work: impl Future<Output = ()> + Send + 'static) {
        let mut background = self
            .background
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while background.try_join_next().is_some() {}
        // Read under the lock `drain` takes the work under.
        if !self.is_draining() {
            background.spawn(work);
        }
    }

    /// Stop admitting runs and suspend running ones at their next step
    /// boundary, waiting at most `grace`.
    pub async fn drain(&self, grace: Duration) {
        self.draining.store(true, Ordering::SeqCst);
        let hosts = self.hosts();
        for h in &hosts {
            h.suspend_all();
        }
        let deadline = tokio::time::Instant::now() + grace;
        while hosts.iter().any(|h| h.active_count() > 0) && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // A check's commands are stopped as a run's are, their process
        // group signalled; then it's given up with the rest.
        let checks = || {
            self.checks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        checks().values().for_each(CancellationToken::cancel);
        self.arriving.stop_all();
        let checked = || checks().is_empty() && self.arriving.is_empty();
        while !checked() && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // They could read until now, as your clients on the Mac.
        self.phones.leave().await;
        // What forged was doing on its own may start a server: it's given
        // up first.
        let mut background = std::mem::take(
            &mut *self
                .background
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        background.abort_all();
        while background.join_next().await.is_some() {}
        // A suspended run's page is lost with forged; a resumed run opens
        // it again.
        self.browsers.close_all().await;
        self.mcp.stop_all().await;
    }

    pub fn active_runs(&self) -> usize {
        self.hosts().iter().map(|h| h.active_count()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two clients registering one folder at once (`forge` started twice
    /// in a new factory) get the one host: a second would open the store
    /// again and resume its runs a second time.
    #[tokio::test]
    async fn a_factory_registered_twice_at_once_is_opened_once() {
        let (home, daemon) = crate::testing::forged().await;
        let factory = home.path().join("acme");
        forge_testkit::write_factory(&factory);
        let (first, second) = tokio::join!(
            daemon.register("test-factory", &factory),
            daemon.register("test-factory", &factory)
        );
        let (first, second) = (first.expect("registered"), second.expect("registered"));
        assert!(Arc::ptr_eq(&first, &second), "one host serves the factory");
        assert_eq!(daemon.hosts().len(), 1);
    }

    /// Kept in memory alone, it would be served until forged stops, without
    /// its runs going on, and then be forgotten.
    #[tokio::test]
    async fn a_factory_that_cant_be_kept_isnt_registered_and_the_next_try_keeps_it() {
        let (home, daemon) = crate::testing::forged().await;
        let factory = home.path().join("acme");
        forge_testkit::write_factory(&factory);
        let in_the_way = home.path().join("daemon.toml.tmp");
        std::fs::create_dir(&in_the_way).unwrap();
        let refused = daemon.register("test-factory", &factory).await;
        refused.expect_err("daemon.toml can't be written");
        assert!(daemon.hosts().is_empty());

        std::fs::remove_dir(&in_the_way).unwrap();
        daemon.register("test-factory", &factory).await.unwrap();
        let kept = daemon.read_registry().unwrap().factories;
        let kept: Vec<_> = kept.into_iter().map(|f| f.id).collect();
        assert_eq!(kept, ["test-factory"]);
    }
}
