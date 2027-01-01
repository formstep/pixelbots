//! `artifact.*`: Knowledge, the documents all projects share (spec §10.2).
//!
//! A list brings the rows in step with the folders they're in first; a
//! document is asked for by its id, and its title and text go out without
//! the secrets known now.

use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::files::{self, Homes, Unreadable};
use crate::git::{self, LastCommit};
use crate::redaction;
use crate::rpc::{stored, wire};
use crate::worktrees::git_env;
use forge_core::files::{KNOWLEDGE, Origin};
use forge_core::redact::Redactor;
use forge_proto::{
    ArtifactDetail, ArtifactInfo, ArtifactKind, ArtifactListParams, ArtifactParams,
    ArtifactPinParams, code,
};
use forge_store::artifacts::{self, Artifact};

pub async fn list(daemon: &Daemon, p: ArtifactListParams) -> Result<Vec<ArtifactInfo>, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let secrets = redaction::for_factory(daemon, &host).await;
    let homes = Homes::of(&host);
    let found = {
        let (homes, secrets) = (homes.clone(), secrets.clone());
        tokio::task::spawn_blocking(move || files::scan(&homes, &secrets))
            .await
            .map_err(|e| Failure::internal(format!("the documents can't be read: {e}")))?
    };
    let listed = host
        .write(daemon.now_ms(), move |tx| {
            artifacts::sync(tx, &found)?;
            artifacts::list(tx.conn())
        })
        .await?;
    let env = git_env(daemon, &homes.factory).await;
    let of_the_factory = git::last_commits(&homes.factory, &env, KNOWLEDGE).await;
    let mut infos = Vec::with_capacity(listed.len());
    for a in &listed {
        let of_the_project = match a.kind.origin() {
            Origin::Factory => None,
            Origin::Project => last_commit(daemon, &homes, a).await,
        };
        let commit = of_the_project.as_ref();
        let commit = commit.or_else(|| of_the_factory.get(&a.path));
        infos.push(info(a, &homes, commit, &secrets));
    }
    Ok(infos)
}

pub async fn get(daemon: &Daemon, p: ArtifactParams) -> Result<ArtifactDetail, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let id = stored(p.id);
    let found = host.store.read(move |c| artifacts::get(c, id)).await?;
    let a = found.ok_or_else(|| Failure::not_found(format!("there's no document {}", p.id)))?;
    let homes = Homes::of(&host);
    let read = match homes.root(a.kind.origin()) {
        Some(root) => {
            let (root, path) = (root.to_path_buf(), a.path.clone());
            tokio::task::spawn_blocking(move || files::read(&root, &path))
                .await
                .map_err(|e| Failure::internal(format!("the document can't be read: {e}")))?
        }
        None => Err(Unreadable::Gone),
    };
    let text = read.map_err(|why| {
        let code = match why {
            Unreadable::Gone => code::NOT_FOUND,
            Unreadable::Outside | Unreadable::TooLarge | Unreadable::NotText => code::CONFLICT,
            Unreadable::Failed(_) => code::INTERNAL,
        };
        Failure::new(code, why.to_string())
    })?;
    let secrets = redaction::for_factory(daemon, &host).await;
    let commit = last_commit(daemon, &homes, &a).await;
    Ok(ArtifactDetail {
        artifact: info(&a, &homes, commit.as_ref(), &secrets),
        text: secrets.redact(&text).into_owned(),
    })
}

pub async fn pin(daemon: &Daemon, p: ArtifactPinParams) -> Result<ArtifactInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let id = stored(p.id);
    let pinned = p.pinned;
    let a = host
        .write(daemon.now_ms(), move |tx| artifacts::pin(tx, id, pinned))
        .await?;
    let secrets = redaction::for_factory(daemon, &host).await;
    let homes = Homes::of(&host);
    let commit = last_commit(daemon, &homes, &a).await;
    Ok(info(&a, &homes, commit.as_ref(), &secrets))
}

/// A document as the client sees it: made by its last commit's author, in
/// the run its trailer names.
fn info(
    a: &Artifact,
    homes: &Homes,
    commit: Option<&LastCommit>,
    secrets: &Redactor,
) -> ArtifactInfo {
    let path = match (a.kind.origin(), &homes.project) {
        (Origin::Project, Some(folder)) => format!("{}/{}", folder.name, a.path),
        _ => a.path.clone(),
    };
    ArtifactInfo {
        id: wire(a.id),
        kind: kind(a.kind),
        title: secrets.redact(&a.title).into_owned(),
        path,
        pinned: a.pinned,
        project: match a.kind.origin() {
            Origin::Project => Some(homes.main.clone()),
            Origin::Factory => a.project.clone(),
        },
        by: commit.map(|c| c.author.clone()),
        run: commit.and_then(|c| c.run),
        at_ms: commit.map(|c| c.at_ms),
    }
}

fn kind(k: forge_core::files::ArtifactKind) -> ArtifactKind {
    use forge_core::files::ArtifactKind as K;
    match k {
        K::Glossary => ArtifactKind::Glossary,
        K::Decision => ArtifactKind::Decision,
        K::Brief => ArtifactKind::Brief,
        K::Product => ArtifactKind::Product,
        K::Design => ArtifactKind::Design,
    }
}

/// The last commit that changed `a`, by Forge's own git command in the
/// folder it's in.
async fn last_commit(daemon: &Daemon, homes: &Homes, a: &Artifact) -> Option<LastCommit> {
    let root = homes.root(a.kind.origin())?;
    let env = git_env(daemon, root).await;
    git::last_commit(root, &env, &a.path).await
}
