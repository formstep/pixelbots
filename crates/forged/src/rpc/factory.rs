//! `factory.*`: validate, register, create and reload factory folders.

use super::{Failure, folders};
use crate::daemon::Daemon;
use crate::local::Local;
use crate::starter::{self, New};
use anyhow::Context;
use forge_core::config::{Issue, load_factory};
use forge_proto::{FactoryParams, FactorySummary, InitParams, PathParams, ValidateResult, code};
use forge_store::memories::gone;
use forge_store::{Store, Tx};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub async fn validate(p: PathParams) -> ValidateResult {
    let path = PathBuf::from(p.path);
    match tokio::task::spawn_blocking(move || load_factory(&path)).await {
        Ok(Ok(f)) => ValidateResult {
            ok: true,
            factory: Some(f.id().to_string()),
            issues: Vec::new(),
            ignored: f.ignored().into_iter().map(to_proto).collect(),
        },
        Ok(Err(issues)) => ValidateResult {
            ok: false,
            factory: None,
            issues: issues.into_iter().map(to_proto).collect(),
            ignored: Vec::new(),
        },
        Err(e) => ValidateResult {
            ok: false,
            factory: None,
            issues: vec![forge_proto::Issue {
                file: String::new(),
                message: format!("validation crashed: {e}"),
            }],
            ignored: Vec::new(),
        },
    }
}

pub async fn register(daemon: &Arc<Daemon>, p: PathParams) -> Result<FactorySummary, Failure> {
    let path = canonical(&p.path)?;
    let id = factory_id(&path).await?;
    let host = daemon.register(&id, &path).await?;
    Ok(host.summary())
}

/// Make a factory with the starter's lead, and the bots of it you name, and
/// serve it. One made for a folder with code asks whether its lead may read
/// it (`first_run.rs`).
pub async fn init(daemon: &Arc<Daemon>, p: InitParams) -> Result<FactorySummary, Failure> {
    let path = PathBuf::from(&p.path);
    // Before anything is written: the factory stays, whatever is wrong here.
    let new = New {
        bots: starter::bots(&p.bots).map_err(Failure::invalid)?,
        id: p.id,
        name: p.name,
        model: p.model,
    };
    let folder = p.folder.as_ref();
    let folder = folder
        .map(|code| folders::checked(daemon, &path, code))
        .transpose()
        .map_err(|Failure(why)| Failure::new(code::INVALID_FOLDER, why.message))?;
    let new = on_disk(&path, new, starter::check).await?;
    if let Some(there) = daemon.host(&new.id) {
        return Err(Failure::conflict(format!(
            "a factory with the id `{}` is there already, in {}",
            there.id,
            there.path.display()
        )));
    }
    forget_earlier(daemon, &new)
        .await
        .map_err(|e| Failure::internal(format!("nothing was made: {e:#}")))?;
    on_disk(&path, new, starter::write).await?;
    let path = canonical(&p.path)?;
    let id = factory_id(&path).await?;
    let host = daemon.register_with(&id, &path, folder).await?;
    Ok(host.summary())
}

/// Do `step` in making the factory `new` in the folder `path`, off the async
/// threads: `new` again, once it's done.
async fn on_disk(
    path: &Path,
    new: New,
    step: fn(&Path, &New) -> anyhow::Result<()>,
) -> Result<New, Failure> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || step(&path, &new).map(|()| new))
        .await
        .map_err(|e| Failure::internal(e.to_string()))?
        .map_err(|e| Failure::conflict(format!("{e:#}")))
}

/// Drop what an earlier factory with this id left on this Mac for the bots of
/// the `new` one: your answers "always on this Mac" and their memories, both
/// kept by a bot's id. It's done before the new bots' files are there: from
/// then on they'd have them.
async fn forget_earlier(daemon: &Daemon, new: &New) -> anyhow::Result<()> {
    let left = daemon.factory_dir(&new.id);
    if !left.exists() {
        return Ok(());
    }
    let ids: Vec<String> = new.bots.iter().map(ToString::to_string).collect();
    let (local, _) = Local::open(&left)?;
    local
        .forget_grants(&ids)
        .context("can't drop what you allowed an earlier factory's bots")?;
    let coach = new.bots.contains(&"process-coach");
    let forget = move |tx: &mut Tx<'_>| {
        if coach {
            for name in ["card-retro", "weekly-audit"] {
                forge_store::routines::switch(tx, name, forge_core::routine::Switch::Off)?;
            }
        }
        ids.iter().try_for_each(|id| gone::earlier_bots(tx, id))
    };
    let store = Store::open(&left.join("forge.db"))?;
    store
        .write(daemon.now_ms(), forget)
        .await
        .context("can't drop the memories of an earlier factory's bots")?;
    Ok(())
}

pub async fn reload(daemon: &Arc<Daemon>, p: FactoryParams) -> Result<FactorySummary, Failure> {
    let host = super::host(daemon, p.factory.as_deref())?;
    host.reload(daemon).await.map_err(invalid)?;
    Ok(host.summary())
}

fn canonical(path: &str) -> Result<PathBuf, Failure> {
    Path::new(path)
        .canonicalize()
        .map_err(|e| Failure::not_found(format!("{path}: {e}")))
}

async fn factory_id(path: &Path) -> Result<String, Failure> {
    let path = path.to_path_buf();
    let loaded = tokio::task::spawn_blocking(move || load_factory(&path))
        .await
        .map_err(|e| Failure::internal(e.to_string()))?;
    Ok(loaded.map_err(invalid)?.id().to_string())
}

fn invalid(issues: Vec<Issue>) -> Failure {
    let issues: Vec<forge_proto::Issue> = issues.into_iter().map(to_proto).collect();
    let message = format!("the factory has {} problem(s)", issues.len());
    Failure::from(forge_proto::RpcError::new(code::INVALID_FACTORY, message).with_data(issues))
}

fn to_proto(i: Issue) -> forge_proto::Issue {
    forge_proto::Issue {
        file: i.file,
        message: i.message,
    }
}
