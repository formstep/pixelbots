//! One factory inside the daemon: its store, its current config, its live
//! runs, and the channels subscribers listen on.
//!
//! The host doesn't drive runs (that's `runs`) or speak the protocol (that's
//! `rpc`); it owns the state they share.

use crate::after_limit;
use crate::daemon::Daemon;
use crate::local::{Folder, Local};
use crate::platform::lock::create_private_dir;
use crate::runs::slots::FactorySlots;
use crate::runs::{self, RunControl, StopKind};
use crate::trust;
use crate::workplaces::Workplaces;
use forge_core::Slug;
use forge_core::approval::Notice;
use forge_core::arrival::News;
use forge_core::chat::{LEAD_CHAT, Place};
use forge_core::config::{
    Bot, Budgets, Factory, Issue, Made, left_boards, left_channels, load_factory, load_factory_with,
};
use forge_core::digest::sha256_hex;
use forge_core::face::Face;
use forge_core::project::first_name;
use forge_core::run::{RunMode, RunStatus, WaitReason};
use forge_core::text::in_a_line;
use forge_proto::{FactoryState, FactorySummary, RunDelta};
use forge_store::messages::NewMessage;
use forge_store::projects::{self, Projects};
use forge_store::runs::Run;
use forge_store::{Store, StoreError, Tx, channels, events, faces, messages, snapshots};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::{broadcast, watch};

/// A validated config and the id of its stored snapshot.
#[derive(Debug)]
pub struct Loaded {
    pub factory: Factory,
    pub snapshot: String,
    /// Each of its bots' face.
    faces: BTreeMap<String, Face>,
}

impl Loaded {
    /// The face of `bot`, one of the factory's.
    pub fn face(&self, bot: &Slug) -> Face {
        let face = self.faces.get(bot.as_str());
        *face.expect("each bot of a loaded factory has a face")
    }

    /// The bot `id`, for a run of it to start; a conflict if it isn't in the
    /// factory.
    pub fn bot(&self, id: &str) -> Result<&Bot, StoreError> {
        let gone = || StoreError::Conflict(format!("the bot `{id}` isn't in the factory"));
        self.factory.bots.get(id).ok_or_else(gone)
    }
}

#[derive(Debug)]
enum Config {
    /// Not yet loaded on this daemon start; durable batches may be valid.
    Loading,
    Ready(Arc<Loaded>),
    /// Why the factory can't be used right now.
    Degraded(String),
}

#[derive(Debug)]
pub struct FactoryHost {
    pub id: String,
    pub path: PathBuf,
    pub store: Store,
    /// This Mac's settings for the factory (`local.toml`).
    pub local: Local,
    /// The store's projects, as they are since they last changed.
    projects: RwLock<Arc<Projects>>,
    /// Held while a project or a folder changes: each change checks the
    /// other's, so two at once could leave a project without its folder.
    pub places: tokio::sync::Mutex<()>,
    /// Held while a card's copy of the repository is made, committed in or
    /// removed: each looks at what's on disk and in the store, and changes
    /// both ([`crate::copies`]).
    pub copies: Arc<tokio::sync::Mutex<()>>,
    config: RwLock<Config>,
    /// Held while the factory loads, from the first read until the config
    /// is set: a load that ended after a newer one would put back rules you
    /// just took away. Taken last: `places` or `factory_file` may be held
    /// then, and a load takes neither.
    loading: tokio::sync::Mutex<()>,
    /// The newest stored event. Subscribers wake on a change and read the log,
    /// so they never miss or reorder events.
    pub seq: watch::Sender<i64>,
    /// Streaming model output. Not stored; late subscribers miss old deltas.
    pub deltas: broadcast::Sender<RunDelta>,
    active: Mutex<HashMap<String, Arc<RunControl>>>,
    /// Runs at once for this factory (`budgets.max_concurrent_runs`), as
    /// its config says since it last loaded.
    pub slots: Arc<FactorySlots>,
    /// Held while Forge changes a factory file (`rpc/factory_edit.rs`):
    /// each change reads the file and writes it back, so two at once would
    /// lose one.
    pub factory_file: tokio::sync::Mutex<()>,
}

impl FactoryHost {
    /// Open the factory's store and load its config. A config that doesn't
    /// validate leaves the factory degraded, never the daemon down.
    ///
    /// A factory without projects gets its main one here, in `code` if
    /// that's given, or what it had before the store kept them.
    pub async fn open(
        daemon: &Daemon,
        id: &str,
        path: &Path,
        code: Option<Folder>,
    ) -> anyhow::Result<Arc<Self>> {
        let dir = daemon.factory_dir(id);
        create_private_dir(&dir)?;
        let store = Store::open(&dir.join("forge.db"))?;
        let (local, before) = Local::open(&dir)?;
        let folder = code.as_ref().map(|code| code.name.clone());
        let main = main_name(id, path, folder.as_ref()).await?;
        let was = before.clone().unwrap_or_default();
        let settle = move |tx: &mut Tx<'_>| {
            projects::settle(tx, &main, folder.as_ref(), &was)?;
            projects::all(tx.conn())
        };
        let (projects, _) = store.write(daemon.now_ms(), settle).await?;
        if let Some(Folder { name, path }) = code {
            local.link(name, path)?;
        } else if before.is_some() {
            // The store has them now.
            local.rewrite()?;
        }
        let last = store.read(events::last_seq).await?;
        let host = Arc::new(Self {
            id: id.to_string(),
            path: path.to_path_buf(),
            store,
            local,
            projects: RwLock::new(Arc::new(projects)),
            places: tokio::sync::Mutex::new(()),
            copies: Arc::default(),
            config: RwLock::new(Config::Loading),
            loading: tokio::sync::Mutex::new(()),
            seq: watch::channel(last).0,
            deltas: broadcast::channel(4096).0,
            active: Mutex::new(HashMap::new()),
            slots: Arc::new(FactorySlots::new(unloaded_run_limit())),
            factory_file: tokio::sync::Mutex::new(()),
        });
        if host.reload(daemon).await.is_err() {
            tracing::warn!(factory = id, "factory is degraded");
        }
        Ok(host)
    }

    /// Bring runs back after a start: interrupted ones wait for you, unless
    /// they were automated and only reading, or a roll call, which is over;
    /// suspended and queued ones continue by themselves (spec §7.4). Those at
    /// your Claude limit wait on for its reset, or for your word.
    pub async fn resume_after_start(self: &Arc<Self>, daemon: &Arc<Daemon>) {
        let ids = Arc::clone(&daemon.ids);
        let recovered = self
            .write(daemon.now_ms(), move |tx| {
                let runs = forge_store::runs::recover_after_crash(tx)?;
                runs::roll_calls::recovered(tx, ids.as_ref(), &runs)?;
                for run in runs.iter().filter(|run| run.mode != RunMode::RollCall) {
                    let n = run.number;
                    let next = if run.status == RunStatus::Queued {
                        "It only read, so it goes on by itself.".to_string()
                    } else {
                        format!("Press r to resume it (or `forge run resume {n}`).")
                    };
                    let text = format!(
                        "run #{n} ({}) was interrupted when forged stopped. {next}",
                        run.bot
                    );
                    let id = ids.new_uuid().to_string();
                    post_notice(tx, &id, &run.channel, &text, Some(&run.id))?;
                }
                Ok(runs.len())
            })
            .await;
        match recovered {
            Ok(0) => {}
            Ok(runs) => {
                tracing::warn!(factory = %self.id, runs, "runs interrupted by an unclean stop");
            }
            Err(e) => tracing::error!(factory = %self.id, error = %e, "crash recovery failed"),
        }

        // Queued and suspended runs go on, and so do waiting runs whose
        // question you answered before forged stopped: not those that asked
        // none, but stopped at your limit.
        let at_limit = |run: &Run| {
            matches!(
                run.wait_reason,
                Some(WaitReason::Provider | WaitReason::GoOn)
            )
        };
        let pending = self
            .store
            .read(move |c| {
                let mut runs =
                    forge_store::runs::with_status(c, &[RunStatus::Suspended, RunStatus::Queued])?;
                for run in forge_store::runs::with_status(c, &[RunStatus::Waiting])? {
                    if !at_limit(&run) && !forge_store::approvals::has_pending(c, &run.id)? {
                        runs.push(run);
                    }
                }
                Ok(runs)
            })
            .await
            .unwrap_or_else(|e| {
                tracing::error!(factory = %self.id, error = %e, "runs to go on with can't be read");
                Vec::new()
            });
        for run in pending {
            let run = if run.status == RunStatus::Suspended {
                let id = run.id.clone();
                let requeued = self
                    .write(daemon.now_ms(), move |tx| {
                        forge_store::runs::set_status(tx, &id, RunStatus::Queued, None, None)
                    })
                    .await;
                match requeued {
                    Ok(run) => run,
                    Err(e) => {
                        tracing::error!(run = run.number, error = %e, "can't resume a suspended run");
                        continue;
                    }
                }
            } else {
                run
            };
            runs::spawn(Arc::clone(daemon), Arc::clone(self), run);
        }
        // Last: what goes on by it is queued and started there, once.
        after_limit::after_start(daemon, self).await;
    }

    /// Load and validate the factory folder again. On success the new config
    /// is used by runs that start from now on.
    ///
    /// The files that decide what bots may do are read only in the version
    /// you trust; other changes to them wait for you (spec §8.6).
    ///
    /// One load at a time: the next begins once this one's config is set.
    pub async fn reload(&self, daemon: &Daemon) -> Result<Arc<Loaded>, Vec<Issue>> {
        let _one_at_a_time = self.loading.lock().await;
        let verified = match trust::check(daemon, self).await {
            Ok(v) => v,
            Err(e) => {
                let issues = vec![issue("forge.db", format!("checking factory files: {e}"))];
                self.set_degraded(daemon, &issues).await;
                return Err(issues);
            }
        };
        let path = self.path.clone();
        let loaded = tokio::task::spawn_blocking(move || load_factory_with(&path, &verified))
            .await
            .unwrap_or_else(|e| Err(vec![issue("forge.toml", format!("loader crashed: {e}"))]))
            .and_then(|f| self.check_id(f))
            .and_then(|f| self.check_columns(f));
        let factory = match loaded {
            Ok(f) => f,
            Err(mut issues) => {
                // Said with the projects there are, which its files can't say.
                for left in self.left_files() {
                    issues.retain(|issue| issue.file != left.file);
                    issues.push(left);
                }
                self.set_degraded(daemon, &issues).await;
                return Err(issues);
            }
        };

        let body = serde_json::to_string(&factory).unwrap_or_default();
        let snapshot = sha256_hex(body.as_bytes());
        let lead = factory.team().lead.to_string();
        let snap = snapshot.clone();
        let bots: Vec<String> = factory.bots.keys().map(ToString::to_string).collect();
        let (ignored, main) = (factory.ignored(), self.main_chat());
        // What changed under a config that had no reports, or another lead,
        // is told by none: up to the write that makes this config the one,
        // since checking and reading the files take a while. A cold start
        // differs: its still-valid pending batches deliberately survive.
        let silenced = !factory.forge.chat.has_reports()
            || match &*self.config.read().expect("config lock poisoned") {
                Config::Loading => false,
                Config::Degraded(_) => true,
                Config::Ready(previous) => {
                    !previous.factory.forge.chat.has_reports()
                        || previous.factory.team().lead != factory.team().lead
                }
            };
        let stored = self
            .write(daemon.now_ms(), move |tx| {
                // The first load makes the lead's chat, where all are, and
                // its `factory.loaded` announces that too: the
                // `channel.created` says so. Going back to files it had
                // before is a new load too, also after some that couldn't
                // be loaded.
                snapshots::put(tx, &snap, &body)?;
                if silenced {
                    forge_store::reports::silence(tx)?;
                }
                let new = last_loaded(tx.conn())?.as_ref() != Some(&snap);
                let loaded = new.then_some(snap.as_str());
                channels::ensure_in(tx, LEAD_CHAT, "factory", loaded)?;
                channels::join_leads(tx, &lead)?;
                if new {
                    let data = json!({ "snapshot": snap, "bots": bots.len() });
                    tx.event("factory.loaded", "factory", data)?;
                }
                say_ignored(tx, &main, &ignored)?;
                faces::settle(tx, &bots)
            })
            .await;
        let faces = match stored {
            Ok(faces) => faces,
            Err(e) => {
                let issues = vec![issue("forge.db", e.to_string())];
                self.set_degraded(daemon, &issues).await;
                return Err(issues);
            }
        };

        learn_secrets(daemon, &factory).await;
        self.slots.set_limit(run_limit(&factory.forge.budgets));
        let loaded = Arc::new(Loaded {
            factory,
            snapshot,
            faces,
        });
        *self.config.write().expect("config lock poisoned") = Config::Ready(Arc::clone(&loaded));
        Ok(loaded)
    }

    /// The files that a factory has no more and this one still does, each
    /// with the commands that make what it said.
    fn left_files(&self) -> impl Iterator<Item = Issue> {
        let projects = self.projects();
        let main = projects.main();
        let names: Vec<Slug> = projects.iter().map(|p| p.name.clone()).collect();
        let made = Made {
            names: &names,
            folder: main.folder.as_ref(),
        };
        let boards = left_boards(&self.path, Some(&main.name));
        boards
            .into_iter()
            .chain(left_channels(&self.path, Some(made)))
    }

    fn check_id(&self, factory: Factory) -> Result<Factory, Vec<Issue>> {
        if factory.id().as_str() == self.id {
            return Ok(factory);
        }
        Err(vec![issue(
            "forge.toml",
            format!(
                "factory.id is `{}` but this factory is registered as `{}`",
                factory.id(),
                self.id
            ),
        )])
    }

    /// Refuse a routine that waits for a column its project's board hasn't.
    fn check_columns(&self, factory: Factory) -> Result<Factory, Vec<Issue>> {
        let projects = self.projects();
        let columns = |of: &Slug| projects.get(of.as_str()).map(projects::Project::columns);
        let issues = factory.waits_nowhere(columns);
        if issues.is_empty() {
            return Ok(factory);
        }
        Err(issues)
    }

    async fn set_degraded(&self, daemon: &Daemon, issues: &[Issue]) {
        let mut why = issues
            .first()
            .map_or_else(|| "unknown problem".into(), ToString::to_string);
        if issues.len() > 1 {
            let _ = write!(why, " (and {} more)", issues.len() - 1);
        }
        *self.config.write().expect("config lock poisoned") = Config::Degraded(why);
        self.consume_reports(daemon).await;
    }

    async fn consume_reports(&self, daemon: &Daemon) {
        if let Err(e) = self
            .write(daemon.now_ms(), forge_store::reports::silence)
            .await
        {
            tracing::error!(factory = %self.id, error = %e, "unavailable report batches can't be consumed");
        }
    }

    /// The current config, or why there isn't one.
    pub fn loaded(&self) -> Result<Arc<Loaded>, String> {
        match &*self.config.read().expect("config lock poisoned") {
            Config::Loading => Err("loading".into()),
            Config::Ready(l) => Ok(Arc::clone(l)),
            Config::Degraded(why) => Err(why.clone()),
        }
    }

    /// Write in one transaction, then wake subscribers.
    pub async fn write<R: Send + 'static>(
        &self,
        now_ms: i64,
        f: impl FnOnce(&mut Tx<'_>) -> Result<R, StoreError> + Send + 'static,
    ) -> Result<R, StoreError> {
        let (value, appended) = self.store.write(now_ms, f).await?;
        if let Some(last) = appended.iter().map(|e| e.seq).max() {
            self.seq.send_if_modified(|current| {
                let newer = last > *current;
                if newer {
                    *current = last;
                }
                newer
            });
        }
        Ok(value)
    }

    /// Every project, as it is now.
    pub fn projects(&self) -> Arc<Projects> {
        Arc::clone(&self.projects.read().expect("projects lock poisoned"))
    }

    /// Where Forge writes what's about no card and no project (ADR 50): the
    /// main project's chat, which is there however broken the factory's
    /// files are.
    pub fn main_chat(&self) -> String {
        let projects = self.projects();
        Place::Project(projects.main().name.as_str()).to_string()
    }

    /// Every project with where it's worked on, as they are now.
    pub fn workplaces(&self) -> Workplaces {
        Workplaces::new(self.projects(), self.local.folders())
    }

    /// Change a project in one transaction, as [`FactoryHost::write`]; hold
    /// `places` meanwhile.
    pub async fn write_projects<R: Send + 'static>(
        &self,
        now_ms: i64,
        change: impl FnOnce(&mut Tx<'_>) -> Result<R, StoreError> + Send + 'static,
    ) -> Result<R, StoreError> {
        let write = move |tx: &mut Tx<'_>| {
            let changed = change(tx)?;
            Ok((changed, projects::all(tx.conn())?))
        };
        let (changed, projects) = self.write(now_ms, write).await?;
        *self.projects.write().expect("projects lock poisoned") = Arc::new(projects);
        Ok(changed)
    }

    pub fn summary(&self) -> FactorySummary {
        let path = self.path.to_string_lossy().into_owned();
        match &*self.config.read().expect("config lock poisoned") {
            Config::Ready(l) => FactorySummary {
                id: self.id.clone(),
                name: l.factory.forge.factory.name.clone(),
                path,
                state: FactoryState::Ok,
                problem: None,
                bots: u32::try_from(l.factory.bots.len()).unwrap_or(u32::MAX),
            },
            Config::Loading => FactorySummary {
                id: self.id.clone(),
                name: self.id.clone(),
                path,
                state: FactoryState::Degraded,
                problem: Some("loading".into()),
                bots: 0,
            },
            Config::Degraded(why) => FactorySummary {
                id: self.id.clone(),
                name: self.id.clone(),
                path,
                state: FactoryState::Degraded,
                problem: Some(why.clone()),
                bots: 0,
            },
        }
    }

    pub fn track(&self, run_id: &str, control: Arc<RunControl>) {
        self.active_runs().insert(run_id.to_string(), control);
    }

    /// Forget a run's task, unless a newer task for the same run (started
    /// by your answer while this one was ending) has taken its place.
    pub fn untrack(&self, run_id: &str, control: &Arc<RunControl>) {
        let mut active = self.active_runs();
        if active.get(run_id).is_some_and(|c| Arc::ptr_eq(c, control)) {
            active.remove(run_id);
        }
    }

    pub fn active_count(&self) -> usize {
        self.active_runs().len()
    }

    /// Hand your answer to a live run holding its call open for it; false
    /// if there's none, so the caller starts a task for the run.
    pub fn deliver(&self, run_id: &str) -> bool {
        self.active_runs().get(run_id).is_some_and(|c| c.deliver())
    }

    /// Stop a live run; returns false if it isn't running in this daemon.
    pub fn stop(&self, run_id: &str, kind: StopKind) -> bool {
        self.active_runs().get(run_id).is_some_and(|c| {
            c.stop(kind);
            true
        })
    }

    pub fn suspend_all(&self) {
        for control in self.active_runs().values() {
            control.stop(StopKind::Suspend);
        }
    }

    fn active_runs(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<RunControl>>> {
        self.active.lock().expect("active runs lock poisoned")
    }
}

/// What the first project of the factory `id` at `path` is called: after its
/// `folder`, or else after the factory.
async fn main_name(id: &str, path: &Path, folder: Option<&Slug>) -> anyhow::Result<Slug> {
    let (id, path, folder) = (Slug::new(id)?, path.to_path_buf(), folder.cloned());
    let named = move || {
        // One it can't load has no bots to be called like.
        let loaded = load_factory(&path).ok();
        first_name(folder.as_ref(), &id, loaded.as_ref())
    };
    Ok(tokio::task::spawn_blocking(named).await?)
}

/// Say in `chat` what Forge ignores in the factory's files: once of each
/// file, however often it's loaded.
fn say_ignored(tx: &mut Tx<'_>, chat: &str, ignored: &[Issue]) -> Result<(), StoreError> {
    for issue in ignored {
        let id = format!("ignored:{}", issue.file);
        if messages::get(tx.conn(), &id)?.is_none() {
            post_notice(tx, &id, chat, &issue.to_string(), None)?;
        }
    }
    Ok(())
}

/// A message from forge itself, posted in `channel`.
pub fn post_notice(
    tx: &mut Tx<'_>,
    id: &str,
    channel: &str,
    text: &str,
    run_id: Option<&str>,
) -> Result<(), StoreError> {
    messages::insert(tx, notice(id, channel, text, run_id))?;
    Ok(())
}

/// Forge's word that `run` reached your Claude limit, with its reset or
/// retry time. What becomes of the run then is your switch's to say,
/// also once this is written, so it isn't said here.
pub fn post_limit(
    tx: &mut Tx<'_>,
    id: &str,
    run: &Run,
    reset: messages::LimitReset,
) -> Result<(), StoreError> {
    let text = format!("{} reached your Claude limit", run.bot);
    let message = notice(id, &run.channel, &text, Some(&run.id));
    messages::insert_limit(tx, message, reset).map(drop)
}

/// Forge's `news` of a card's work (spec §7.1, §10.1), as `text` for
/// whoever isn't shown more of it. It may quote what a bot's code printed,
/// or name its files.
pub fn post_news(
    tx: &mut Tx<'_>,
    id: &str,
    channel: &str,
    text: &str,
    news: News,
    run_id: Option<&str>,
) -> Result<(), StoreError> {
    let message = NewMessage {
        trust: "bot",
        ..notice(id, channel, text, run_id)
    };
    messages::insert_news(tx, message, news).map(drop)
}

/// Forge's notice about an approval (spec §8.4): the ask, posted where it
/// arose, or your answer to it, saying which beside its words. It's one
/// line, and may be all you read before you answer, so what you wouldn't
/// see in it, or would take for another line, is marked, and no run of
/// blanks sets what follows on a line of its own. `trust` is `bot` when it
/// quotes a bot's command or reason.
pub fn post_approval_notice(
    tx: &mut Tx<'_>,
    id: &str,
    channel: &str,
    text: &str,
    run_id: Option<&str>,
    trust: &str,
    about: &Notice,
) -> Result<(), StoreError> {
    let about = match about {
        Notice::Asks { id, what } => Notice::Asks {
            id: *id,
            what: in_a_line(what),
        },
        Notice::Answers { id } => Notice::Answers { id: *id },
    };
    let text = in_a_line(text);
    let message = NewMessage {
        trust,
        approval: Some(&about),
        ..notice(id, channel, &text, run_id)
    };
    messages::insert(tx, message)?;
    Ok(())
}

/// The snapshot the log's newest `factory.loaded` is of.
fn last_loaded(conn: &forge_store::Connection) -> Result<Option<String>, StoreError> {
    let newest = events::Find {
        kind: Some("factory.loaded"),
        limit: 1,
        ..events::Find::default()
    };
    let found = events::find(conn, &newest)?;
    let last = found.first().and_then(|e| e.data["snapshot"].as_str());
    Ok(last.map(String::from))
}

/// A notice from forge, with the factory's trust and about no approval.
fn notice<'a>(
    id: &'a str,
    channel: &'a str,
    text: &'a str,
    run_id: Option<&'a str>,
) -> NewMessage<'a> {
    NewMessage {
        id,
        channel,
        author: "forge",
        author_kind: "forge",
        trust: "factory",
        text,
        run_id,
        reply: None,
        visibility: forge_core::chat::Visibility::All,
        approval: None,
    }
}

fn issue(file: &str, message: impl Into<String>) -> Issue {
    Issue {
        file: file.into(),
        message: message.into(),
    }
}

/// The runs a factory with `budgets` may have at once.
fn run_limit(budgets: &Budgets) -> usize {
    usize::try_from(budgets.max_concurrent_runs).unwrap_or(usize::MAX)
}

/// The runs a factory whose config hasn't loaded yet may have at once:
/// what one that doesn't say has.
fn unloaded_run_limit() -> usize {
    run_limit(&Budgets::default())
}

/// Read the value of every secret `factory`'s bots are granted, so that
/// redaction knows it from the start (spec §16.2): a command given one may
/// have written it into a file that a later run reads, after a restart too.
async fn learn_secrets(daemon: &Daemon, factory: &Factory) {
    let store = daemon.cfg.secrets.clone();
    let accounts: Vec<String> = factory
        .secrets_named()
        .into_keys()
        .map(|name| crate::tools::command::given::account(factory.id(), name))
        .collect();
    let read = tokio::task::spawn_blocking(move || {
        for account in &accounts {
            if let Err(e) = store.get(account) {
                tracing::warn!(%account, error = %e, "a secret couldn't be read to redact it");
            }
        }
    });
    if let Err(e) = read.await {
        tracing::warn!(error = %e, "reading secrets to redact them crashed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs::slots::{self, Line, Slots};
    use forge_core::trust::{TrustSource, Version};
    use forge_store::factory_files;
    use std::time::Duration;

    /// The places `host`'s runs could take now.
    async fn free(daemon: &Daemon, host: &FactoryHost) -> Vec<Slots> {
        let control = RunControl::default();
        let mut taken = Vec::new();
        loop {
            let slot = tokio::select! {
                biased;
                slot = slots::acquire(daemon, host, Line::Ordinary, &control) => slot,
                () = std::future::ready(()) => None,
            };
            match slot {
                Some(slot) => taken.push(slot),
                None => return taken,
            }
        }
    }

    /// `budgets.max_concurrent_runs` is read with the rest of the config:
    /// a factory forged couldn't read as it started is held to its own
    /// number once it loads, not to the one a factory that says none has.
    #[tokio::test]
    async fn a_factory_runs_as_many_at_once_as_the_config_it_loaded_says() {
        let (home, daemon) = crate::testing::forged().await;
        let factory = home.path().join("acme");
        forge_testkit::write_factory(&factory);
        let two = format!(
            "{}\n[budgets]\nmax_concurrent_runs = 2\n",
            forge_testkit::FORGE_TOML
        );
        forge_testkit::write(&factory, "forge.toml", &two);
        // A bot without its instructions: the factory can't be used yet.
        let qa = "[bot]\nid = \"qa\"\nname = \"QA\"\n";
        forge_testkit::write(&factory, "bots/qa/bot.toml", qa);
        let host = daemon
            .register("test-factory", &factory)
            .await
            .expect("registered");
        host.loaded().expect_err("degraded");

        forge_testkit::write(&factory, "bots/qa/system.md", "Test it.");
        host.reload(&daemon).await.expect("it loads now");
        assert_eq!(free(&daemon, &host).await.len(), 2);
    }

    /// A file already approved by the person, without a scheduler task:
    /// these checks exercise transitions between ticks deterministically.
    async fn approved_chat(
        host: &FactoryHost,
        daemon: &Daemon,
        toml: &str,
    ) -> Result<Arc<Loaded>, Vec<Issue>> {
        forge_testkit::write(&host.path, "forge.toml", toml);
        let approved = Version::new(toml.into());
        host.write(daemon.now_ms(), move |tx| {
            factory_files::trust(tx, "forge.toml", &approved, TrustSource::You)
        })
        .await
        .expect("approved fixture");
        host.reload(daemon).await
    }

    #[tokio::test]
    async fn an_opt_out_and_reenable_between_ticks_cannot_revive_ineligible_changes() {
        use forge_store::reports::{self, Kind};
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        host.write(10, |tx| reports::record(tx, Kind::Failed, "before", None))
            .await
            .unwrap();
        let off = forge_testkit::FORGE_TOML.replace("[chat]", "[chat]\nreports = false");
        approved_chat(&host, &daemon, &off).await.unwrap();
        assert!(
            host.store
                .read(|c| reports::ready(c, i64::MAX))
                .await
                .unwrap()
                .is_empty()
        );
        host.write(20, |tx| {
            reports::record(tx, Kind::Failed, "while-off", None)
        })
        .await
        .unwrap();
        approved_chat(&host, &daemon, forge_testkit::FORGE_TOML)
            .await
            .unwrap();
        assert!(
            host.store
                .read(|c| reports::ready(c, i64::MAX))
                .await
                .unwrap()
                .is_empty()
        );
        // New, eligible work is still reported after the transition.
        host.write(30, |tx| reports::record(tx, Kind::Failed, "after", None))
            .await
            .unwrap();
        let pending = host
            .store
            .read(|c| reports::ready(c, i64::MAX))
            .await
            .unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].items[0].source, "after");
    }

    /// A load that makes reports available again is held where it reads the
    /// files: the runtime's one thread for that is taken. What changed
    /// meanwhile changed while there were no reports, so none tells it.
    #[test]
    fn what_changed_while_reports_were_being_switched_on_is_not_reported() {
        use forge_store::reports::{self, Kind};
        let broken = forge_testkit::FORGE_TOML
            .replace("default_bot = \"lead\"", "default_bot = \"missing\"");
        let off = forge_testkit::FORGE_TOML.replace("[chat]", "[chat]\nreports = false");
        let test = async |before: &str| {
            let (_home, daemon, host) = crate::testing::forged_with_factory().await;
            let loaded = approved_chat(&host, &daemon, before).await;
            assert_eq!(loaded.is_err(), before == broken);
            forge_testkit::write(&host.path, "forge.toml", forge_testkit::FORGE_TOML);
            let approved = Version::new(forge_testkit::FORGE_TOML.into());
            host.write(10, move |tx| {
                factory_files::trust(tx, "forge.toml", &approved, TrustSource::You)
            })
            .await
            .unwrap();

            let (let_go, held) = std::sync::mpsc::channel::<()>();
            let holding = tokio::task::spawn_blocking(move || held.recv());
            let load = {
                let (daemon, host) = (Arc::clone(&daemon), Arc::clone(&host));
                tokio::spawn(async move { host.reload(&daemon).await.map(drop) })
            };
            while host.loading.try_lock().is_ok() {
                tokio::task::yield_now().await;
            }
            host.write(20, |tx| reports::record(tx, Kind::Failed, "during", None))
                .await
                .unwrap();
            assert!(!load.is_finished(), "it's held");
            let_go.send(()).expect("it holds the load until now");
            holding.await.expect("no panic").expect("let go");
            load.await.expect("no panic").expect("it loads");

            host.write(30, |tx| reports::record(tx, Kind::Failed, "after", None))
                .await
                .unwrap();
            let pending = host.store.read(|c| reports::ready(c, i64::MAX)).await;
            let pending = pending.unwrap();
            let told = pending.iter().flat_map(|b| &b.items);
            let told: Vec<&str> = told.map(|i| i.source.as_str()).collect();
            assert_eq!(told, ["after"], "{before}");
        };
        for before in [&broken, &off] {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .max_blocking_threads(1)
                .build()
                .expect("a runtime")
                .block_on(test(before));
        }
    }

    #[tokio::test]
    async fn a_missing_lead_still_refuses_loading_and_consumes_pending_prose() {
        use forge_store::reports::{self, Kind};
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        host.write(10, |tx| reports::record(tx, Kind::Failed, "before", None))
            .await
            .unwrap();
        let absent = forge_testkit::FORGE_TOML
            .replace("default_bot = \"lead\"", "default_bot = \"missing\"");
        approved_chat(&host, &daemon, &absent)
            .await
            .expect_err("a missing lead is refused");
        assert!(
            host.loaded().is_err(),
            "no fallback lead or weakened validation"
        );
        assert!(
            host.store
                .read(|c| reports::ready(c, i64::MAX))
                .await
                .unwrap()
                .is_empty()
        );
        host.write(20, |tx| {
            reports::record(tx, Kind::Failed, "while-unavailable", None)
        })
        .await
        .unwrap();
        approved_chat(&host, &daemon, forge_testkit::FORGE_TOML)
            .await
            .unwrap();
        assert!(
            host.store
                .read(|c| reports::ready(c, i64::MAX))
                .await
                .unwrap()
                .is_empty()
        );
    }

    /// The other end of `pipe`, once something reads it.
    async fn read_from(pipe: &Path) -> std::fs::File {
        use std::os::unix::fs::OpenOptionsExt;
        let opened = async {
            loop {
                let mut end = std::fs::OpenOptions::new();
                end.write(true).custom_flags(nix::libc::O_NONBLOCK);
                match end.open(pipe) {
                    Ok(end) => return end,
                    Err(_nobody_reads) => tokio::time::sleep(Duration::from_millis(5)).await,
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(20), opened)
            .await
            .expect("a load reads the secret")
    }

    /// A load that read the files before you took a secret from a bot
    /// doesn't give it back by ending after the load that knows. The first
    /// is held back by the secret itself: a pipe, read once its end closes.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_load_under_way_never_puts_back_the_rules_you_took_away() {
        let (home, daemon) = crate::testing::forged().await;
        let factory = home.path().join("test-factory");
        forge_testkit::write_factory(&factory);
        let without = "[bot]\nid = \"developer\"\nname = \"Developer\"\n";
        let with = format!(
            "{without}[permissions]\nsecrets = [{{ name = \"KEY\", commands = [\"printenv\"] }}]\n"
        );
        let toml = "bots/developer/bot.toml";
        forge_testkit::write(&factory, toml, &with);
        let host = daemon
            .register("test-factory", &factory)
            .await
            .expect("registered");
        let secrets = daemon.cfg.data_dir.join("secrets/test-factory");
        std::fs::create_dir_all(&secrets).expect("a folder");
        let pipe = secrets.join("KEY");
        nix::unistd::mkfifo(&pipe, nix::sys::stat::Mode::S_IRWXU).expect("a pipe");
        let load = || {
            let (daemon, host) = (Arc::clone(&daemon), Arc::clone(&host));
            tokio::spawn(async move { host.reload(&daemon).await.map(drop) })
        };

        let first = load();
        let held = read_from(&pipe).await;
        forge_testkit::write(&factory, toml, without);
        let yours = Version::new(without.into());
        host.write(1, move |tx| {
            factory_files::trust(tx, toml, &yours, TrustSource::You)
        })
        .await
        .expect("trusted");
        let mut second = load();
        // Time for the second to end first, if it could.
        let early = tokio::time::timeout(Duration::from_millis(500), &mut second).await;
        drop(held);
        first.await.expect("no panic").expect("it loads");
        if early.is_err() {
            second.await.expect("no panic").expect("it loads");
        }

        let now = host.loaded().expect("it loads");
        let given = now.factory.secrets_named();
        assert!(given.is_empty(), "{given:?} was taken away");
    }
}
