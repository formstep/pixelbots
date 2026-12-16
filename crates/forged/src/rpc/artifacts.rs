//! `artifact.*`: Files (spec §10.2).
//!
//! A list brings the factory's knowledge rows in step with its folder
//! first; a file is asked for by its id, and its title and text go out
//! without the secrets known now.

use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::files::{self, Unreadable};
use crate::git;
use crate::host::FactoryHost;
use crate::platform::login_env;
use crate::redaction;
use forge_core::files::{KNOWLEDGE, Origin};
use forge_core::redact::Redactor;
use forge_proto::{
    ArtifactDetail, ArtifactInfo, ArtifactKind, ArtifactListParams, ArtifactParams,
    ArtifactPinParams, code,
};
use forge_store::artifacts::{self, Artifact};
use forge_store::runs;
use std::collections::HashMap;

pub async fn list(daemon: &Daemon, p: ArtifactListParams) -> Result<Vec<ArtifactInfo>, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let secrets = redaction::for_factory(daemon, &host).await;
    let root = host.path.clone();
    let mut found = tokio::task::spawn_blocking(move || files::scan(&root))
        .await
        .map_err(|e| Failure::new(code::INTERNAL, format!("the factory can't be read: {e}")))?;
    for f in &mut found {
        f.title = secrets.redact(&f.title).into_owned();
    }
    let listed = host
        .write(daemon.now_ms(), move |tx| {
            artifacts::sync_factory(tx, &found)?;
            made_by(tx.conn(), artifacts::list(tx.conn())?)
        })
        .await?;
    let commits = commits(daemon, &host, KNOWLEDGE).await;
    Ok(listed
        .iter()
        .map(|(a, run)| info(a, run.as_ref(), &commits, &secrets))
        .collect())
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
    let read = {
        let path = path.clone();
        tokio::task::spawn_blocking(move || files::read(&root, &path))
            .await
            .map_err(|e| Failure::new(code::INTERNAL, format!("the file can't be read: {e}")))?
    };
    let text = read.map_err(|why| {
        let code = match why {
            Unreadable::Gone => code::NOT_FOUND,
            Unreadable::Outside | Unreadable::TooLarge | Unreadable::NotText => code::CONFLICT,
            Unreadable::Failed(_) => code::INTERNAL,
        };
        Failure::new(code, format!("file {} can't be shown: {why}", p.id))
    })?;
    let secrets = redaction::for_factory(daemon, &host).await;
    let commits = commits(daemon, &host, &path).await;
    Ok(ArtifactDetail {
        artifact: info(&a, run.as_ref(), &commits, &secrets),
        text: secrets.redact(&text).into_owned(),
    })
}

pub async fn pin(daemon: &Daemon, p: ArtifactPinParams) -> Result<ArtifactInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let id = i64::try_from(p.id).unwrap_or(i64::MAX);
    let pinned = p.pinned;
    let (a, run) = host
        .write(daemon.now_ms(), move |tx| {
            let a = artifacts::pin(tx, id, pinned)?;
            Ok(made_by(tx.conn(), vec![a])?.remove(0))
        })
        .await?;
    let secrets = redaction::for_factory(daemon, &host).await;
    let commits = match &a.repo_path {
        Some(path) => commits(daemon, &host, path).await,
        None => HashMap::new(),
    };
    Ok(info(&a, run.as_ref(), &commits, &secrets))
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
fn info(
    a: &Artifact,
    run: Option<&runs::Run>,
    commits: &HashMap<String, git::LastCommit>,
    secrets: &Redactor,
) -> ArtifactInfo {
    let positive = |n: i64| u64::try_from(n).unwrap_or_default();
    let (by, run, at_ms) = match (&a.repo_path, run) {
        (Some(path), _) => match commits.get(path) {
            Some(c) => (Some(c.author.clone()), c.run, Some(c.at_ms)),
            None => (None, None, None),
        },
        (None, Some(r)) => (
            Some(r.bot.clone()),
            Some(positive(r.number)),
            Some(a.created_at),
        ),
        (None, None) => (None, None, Some(a.created_at)),
    };
    ArtifactInfo {
        id: positive(a.id),
        kind: kind(a.kind),
        title: secrets.redact(&a.title).into_owned(),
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

/// The last commit that changed each file at `path` in the factory (a file
/// or a folder), by Forge's own git command.
async fn commits(
    daemon: &Daemon,
    host: &FactoryHost,
    path: &str,
) -> HashMap<String, git::LastCommit> {
    let base = login_env::for_command(&*daemon.login_env().await, &[]);
    let env = git::safe_env(&host.path, &base, forge_core::permissions::Hooks::Off).await;
    git::last_commits(&host.path, &env, path).await
}
