//! `artifact.*`: Files (spec §10.2). A list brings the factory's knowledge
//! rows in step with its folder first; a file is asked for by its id, and
//! its text goes out without the secrets known now.

use super::{Failure, host};
use crate::daemon::Daemon;
use crate::files::{self, Unreadable};
use crate::git;
use crate::host::FactoryHost;
use crate::platform::login_env;
use crate::redaction;
use forge_core::files::Origin;
use forge_proto::{
    ArtifactDetail, ArtifactInfo, ArtifactKind, ArtifactListParams, ArtifactParams,
    ArtifactPinParams, code,
};
use forge_store::artifacts::{self, Artifact};
use forge_store::runs;

pub async fn list(daemon: &Daemon, p: ArtifactListParams) -> Result<Vec<ArtifactInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let root = host.path.clone();
    let found = tokio::task::spawn_blocking(move || files::scan(&root))
        .await
        .map_err(|e| Failure::new(code::INTERNAL, format!("the factory can't be read: {e}")))?;
    let listed = host
        .write(daemon.now_ms(), move |tx| {
            artifacts::sync_factory(tx, &found)?;
            made_by(tx.conn(), artifacts::list(tx.conn())?)
        })
        .await?;
    let env = git_env(daemon, &host).await;
    let mut infos = Vec::with_capacity(listed.len());
    for (a, run) in listed {
        infos.push(info(&host, &env, &a, run).await);
    }
    Ok(infos)
}

pub async fn get(daemon: &Daemon, p: ArtifactParams) -> Result<ArtifactDetail, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let id = i64::try_from(p.id).unwrap_or(i64::MAX);
    let found = host
        .store
        .read(move |c| made_by(c, artifacts::get(c, id)?.into_iter().collect()))
        .await?;
    let Some((a, run)) = found.into_iter().next() else {
        return Err(Failure::new(
            code::NOT_FOUND,
            format!("there's no file {}", p.id),
        ));
    };
    let Some(path) = a.repo_path.clone() else {
        return Err(Failure::new(
            code::NOT_FOUND,
            format!("file {}'s text isn't kept on this Mac", p.id),
        ));
    };
    let root = host.path.clone();
    let read = tokio::task::spawn_blocking(move || files::read(&root, &path))
        .await
        .map_err(|e| Failure::new(code::INTERNAL, format!("the file can't be read: {e}")))?;
    let text = read.map_err(|why| {
        let code = match why {
            Unreadable::Gone => code::NOT_FOUND,
            Unreadable::Outside | Unreadable::TooLarge(_) | Unreadable::NotText => code::CONFLICT,
        };
        Failure::new(code, format!("file {} can't be shown: {why}", p.id))
    })?;
    let secrets = redaction::for_factory(daemon, &host).await;
    let env = git_env(daemon, &host).await;
    Ok(ArtifactDetail {
        artifact: info(&host, &env, &a, run).await,
        text: secrets.redact(&text).into_owned(),
    })
}

pub async fn pin(daemon: &Daemon, p: ArtifactPinParams) -> Result<ArtifactInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let id = i64::try_from(p.id).unwrap_or(i64::MAX);
    let pinned = p.pinned;
    let (a, run) = host
        .write(daemon.now_ms(), move |tx| {
            let a = artifacts::pin(tx, id, pinned)?;
            Ok(made_by(tx.conn(), vec![a])?.remove(0))
        })
        .await?;
    let env = git_env(daemon, &host).await;
    Ok(info(&host, &env, &a, run).await)
}

/// Each file with the run that made it, if a run did.
fn made_by(
    conn: &forge_store::Connection,
    listed: Vec<Artifact>,
) -> Result<Vec<(Artifact, Option<runs::Run>)>, forge_store::StoreError> {
    listed
        .into_iter()
        .map(|a| {
            let run = match (a.origin, a.origin_id.as_deref()) {
                (Origin::Run, Some(id)) => runs::get(conn, id)?,
                _ => None,
            };
            Ok((a, run))
        })
        .collect()
}

/// A file as the client sees it: a factory file made by its last commit's
/// author, in the run its trailer names; a run's by its bot.
async fn info(
    host: &FactoryHost,
    env: &[(String, String)],
    a: &Artifact,
    run: Option<runs::Run>,
) -> ArtifactInfo {
    let positive = |n: i64| u64::try_from(n).unwrap_or_default();
    let (by, run, at_ms) = match (&a.repo_path, run) {
        (Some(path), _) => match git::last_commit(&host.path, env, path).await {
            Some(c) => (Some(c.author), c.run, Some(c.at_ms)),
            None => (None, None, None),
        },
        (None, Some(r)) => (Some(r.bot), Some(positive(r.number)), Some(a.created_at)),
        (None, None) => (None, None, Some(a.created_at)),
    };
    ArtifactInfo {
        id: positive(a.id),
        kind: kind(a.kind),
        title: a.title.clone(),
        path: a.repo_path.clone(),
        pinned: a.pinned,
        by,
        run,
        at_ms,
    }
}

fn kind(k: forge_core::files::ArtifactKind) -> ArtifactKind {
    use forge_core::files::ArtifactKind as K;
    match k {
        K::Glossary => ArtifactKind::Glossary,
        K::Decision => ArtifactKind::Decision,
        K::Brief => ArtifactKind::Brief,
        K::Report => ArtifactKind::Report,
        K::Design => ArtifactKind::Design,
        K::Attachment => ArtifactKind::Attachment,
        K::Image => ArtifactKind::Image,
        K::Log => ArtifactKind::Log,
    }
}

/// The environment Forge's own git commands in the factory run with.
async fn git_env(daemon: &Daemon, host: &FactoryHost) -> Vec<(String, String)> {
    let base = login_env::for_command(&*daemon.login_env().await, &[]);
    git::safe_env(&host.path, &base, forge_core::permissions::Hooks::Off).await
}
