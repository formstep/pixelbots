//! Loading a factory's folder: the config the runs that start from now on
//! use, or why there's none. Only the versions you trust are read of the
//! files that decide what bots may do (spec §8.6); which those are is
//! `trust`'s to say.

use super::{FactoryHost, post_notice};
use crate::daemon::Daemon;
use crate::{at_once, trust};
use forge_core::Slug;
use forge_core::config::{
    Bot, Factory, Issue, Made, left_boards, left_channels, load_factory_with,
};
use forge_core::digest::sha256_hex;
use forge_core::face::Face;
use forge_core::new_bot::NewBot;
use forge_proto::DeletedBot;
use forge_store::{StoreError, Tx, channels, events, faces, messages, projects, snapshots};
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;

/// A validated config and the id of its stored snapshot.
#[derive(Debug)]
pub struct Loaded {
    pub factory: Factory,
    pub snapshot: String,
    /// Each of its bots' face.
    faces: BTreeMap<String, Face>,
    /// That of each bot you deleted.
    deleted: BTreeMap<String, Face>,
}

impl Loaded {
    /// The bots you deleted, for whoever shows what they said and did.
    pub fn deleted_bots(&self) -> Vec<DeletedBot> {
        let each = self.deleted.iter().map(|(id, face)| DeletedBot {
            id: id.clone(),
            face: forge_proto::Face {
                shape: face.shape,
                hue: face.hue,
            },
        });
        each.collect()
    }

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

    /// The same factory with the bots `new`, as it will load once their
    /// files are in it and trusted, or why it wouldn't.
    pub fn with_bots(&self, new: &[NewBot]) -> Result<Self, String> {
        let mut factory = self.factory.clone();
        let (mut faces, mut deleted) = (self.faces.clone(), self.deleted.clone());
        for bot in new {
            let others: Vec<Face> = faces.values().chain(deleted.values()).copied().collect();
            let had = deleted.remove(bot.id.as_str());
            let face = had.unwrap_or_else(|| Face::pick(bot.id.as_str(), &others));
            faces.insert(bot.id.to_string(), face);
            factory.bots.insert(bot.id.clone(), bot.loaded()?);
        }
        let (snapshot, _) = snapshot_of(&factory);
        Ok(Self {
            factory,
            snapshot,
            faces,
            deleted,
        })
    }

    /// Keep what its snapshot names, for a run that begins before the
    /// factory has loaded so.
    pub fn keep(&self, tx: &mut Tx<'_>) -> Result<(), StoreError> {
        let (_, body) = snapshot_of(&self.factory);
        snapshots::put(tx, &self.snapshot, &body).map(drop)
    }
}

/// The id of `factory`'s snapshot, and all it holds.
fn snapshot_of(factory: &Factory) -> (String, String) {
    let body = serde_json::to_string(factory).unwrap_or_default();
    (sha256_hex(body.as_bytes()), body)
}

#[derive(Debug)]
pub(super) enum Config {
    /// Not yet loaded on this daemon start; durable batches may be valid.
    Loading,
    Ready(Arc<Loaded>),
    /// Why the factory can't be used right now.
    Degraded(String),
}

impl FactoryHost {
    /// No load begins while this is held: files Forge writes and trusts in
    /// two steps are never read between them, where they'd be asked about.
    pub async fn hold_loads(&self) -> tokio::sync::OwnedMutexGuard<()> {
        Arc::clone(&self.loading).lock_owned().await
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

        let (snapshot, body) = snapshot_of(&factory);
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
                channels::of_lead(tx, loaded)?;
                channels::join_leads(tx, &lead)?;
                if new {
                    let data = json!({ "snapshot": snap, "bots": bots.len() });
                    tx.event("factory.loaded", "factory", data)?;
                }
                say_ignored(tx, &main, &ignored)?;
                Ok((faces::settle(tx, &bots)?, faces::deleted(tx.conn())?))
            })
            .await;
        let (faces, deleted) = match stored {
            Ok(faces) => faces,
            Err(e) => {
                let issues = vec![issue("forge.db", e.to_string())];
                self.set_degraded(daemon, &issues).await;
                return Err(issues);
            }
        };

        learn_secrets(daemon, &factory).await;
        at_once::follow(&self.slots, &self.local, &factory.forge.budgets);
        let loaded = Arc::new(Loaded {
            factory,
            snapshot,
            faces,
            deleted,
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

fn issue(file: &str, message: impl Into<String>) -> Issue {
    Issue {
        file: file.into(),
        message: message.into(),
    }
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
    use forge_core::trust::{TrustSource, Version};
    use forge_store::factory_files;
    use std::path::Path;
    use std::time::Duration;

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
