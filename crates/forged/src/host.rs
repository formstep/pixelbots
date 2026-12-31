//! One factory inside the daemon: its store, its current config, its live
//! runs, and the channels subscribers listen on.
//!
//! The host doesn't drive runs (that's `runs`) or speak the protocol (that's
//! `rpc`); it owns the state they share.

mod loading;
mod notices;

pub use loading::Loaded;
pub use notices::{post_approval_notice, post_limit, post_news, post_notice};

use loading::Config;

use crate::daemon::Daemon;
use crate::first_run::{self, Asking};
use crate::local::{Folder, Local};
use crate::platform::lock::create_private_dir;
use crate::runs::slots::FactorySlots;
use crate::runs::{self, RunControl, StopKind};
use crate::workplaces::Workplaces;
use crate::{after_limit, at_once, deleted_bots, new_bots};
use forge_core::Slug;
use forge_core::chat::Place;
use forge_core::config::{Budgets, load_factory};
use forge_core::project::first_name;
use forge_core::run::{RunMode, RunStatus, WaitReason};
use forge_proto::{FactoryState, FactorySummary, RunDelta};
use forge_store::projects::{self, Projects};
use forge_store::runs::Run;
use forge_store::{Store, StoreError, Tx, events};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::{broadcast, watch};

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
    /// Runs at once for this factory, as you set it on this Mac, or else as
    /// its config says since it last loaded ([`at_once`]).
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
    /// that's given, or what it had before the store kept them. One made for
    /// `code` asks whether its lead may read it, before anything runs.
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
        let asking = match &code {
            Some(code) => Asking::about(daemon, path, code).await?,
            None => None,
        };
        let settle = move |tx: &mut Tx<'_>| {
            let is_new = projects::settle(tx, &main, folder.as_ref(), &was)?;
            if let Some(asking) = asking.filter(|_| is_new) {
                asking.put(tx)?;
            }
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
        // Until its config loads, `forge.toml` counts as one that doesn't say.
        let slots = FactorySlots::new(at_once::limit(&local, &Budgets::default()));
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
            slots: Arc::new(slots),
            factory_file: tokio::sync::Mutex::new(()),
        });
        // Before the load, which would ask you whether to trust them.
        deleted_bots::finish(&host, daemon.now_ms()).await?;
        new_bots::clear_left(&host).await?;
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
        first_run::keep_yes(self).await;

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
                deleted_bots: l.deleted_bots(),
            },
            Config::Loading => FactorySummary {
                id: self.id.clone(),
                name: self.id.clone(),
                path,
                state: FactoryState::Degraded,
                problem: Some("loading".into()),
                bots: 0,
                deleted_bots: Vec::new(),
            },
            Config::Degraded(why) => FactorySummary {
                id: self.id.clone(),
                name: self.id.clone(),
                path,
                state: FactoryState::Degraded,
                problem: Some(why.clone()),
                bots: 0,
                deleted_bots: Vec::new(),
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
