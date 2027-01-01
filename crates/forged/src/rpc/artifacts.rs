//! `artifact.*`: Knowledge, the documents all projects share (spec §10.2).
//!
//! A list brings the rows in step with the folders they're in first; a
//! document is asked for by its id, and its title and text go out without
//! the secrets known now.

use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::files::{self, Homes, Unreadable};
use crate::git::{self, LastCommit};
use crate::host::FactoryHost;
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
    let listed = scan_and_sync(&host, daemon.now_ms(), {
        let (homes, secrets) = (homes.clone(), secrets.clone());
        async move {
            tokio::task::spawn_blocking(move || files::scan(&homes, &secrets))
                .await
                .map_err(|e| Failure::internal(format!("the documents can't be read: {e}")))
        }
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

/// A scan cannot outlive an acceptance and then erase the row it registered.
/// Acquire the same lock before starting the disk work, not just before sync.
async fn scan_and_sync(
    host: &FactoryHost,
    now_ms: i64,
    scan: impl Future<Output = Result<Vec<artifacts::Found>, Failure>>,
) -> Result<Vec<Artifact>, Failure> {
    let _one_at_a_time = host.factory_file.lock().await;
    let found = scan.await?;
    Ok(host
        .write(now_ms, move |tx| {
            artifacts::sync(tx, &found)?;
            artifacts::list(tx.conn())
        })
        .await?)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpc::factory_edit::{self, Answering};
    use crate::testing::{forged_with_factory, new_run, project};
    use forge_core::Slug;
    use forge_core::approval::{Ask, BriefAsk, Resolution, YesNo};
    use forge_store::{approvals, proposals, runs};
    use tokio::sync::oneshot;

    #[tokio::test]
    async fn a_scan_started_before_acceptance_cannot_erase_the_briefs_project() {
        let (_home, daemon, host) = forged_with_factory().await;
        let name = Slug::new("export").unwrap();
        let ask = Ask::Brief(BriefAsk::new("lead", &name, "a spec", false));
        let id = host
            .write(daemon.now_ms(), move |tx| {
                project(tx, "other")?;
                forge_store::snapshots::put(tx, "snap", "{}")?;
                let run = runs::insert(
                    tx,
                    runs::NewRun {
                        project: "other",
                        ..new_run("export-run", "lead", "all")
                    },
                )?;
                let approval = approvals::ask(
                    tx,
                    approvals::NewApproval {
                        ask: &ask,
                        run_id: Some(&run.id),
                        call_key: None,
                        requested_by: "lead",
                        channel: None,
                    },
                )?;
                proposals::add(
                    tx,
                    proposals::NewProposal {
                        approval_id: approval.id,
                        kind: "brief",
                        target_path: "knowledge/briefs/export.md",
                        origin_run_id: Some(&run.id),
                        tainted: false,
                        base_sha256: "",
                        content: "# Export\n",
                    },
                )?;
                Ok(approval.id)
            })
            .await
            .unwrap();
        let (scanned, after_scan) = oneshot::channel();
        let (resume, before_sync) = oneshot::channel();
        let homes = Homes::of(&host);
        let scanning = scan_and_sync(&host, daemon.now_ms(), async {
            let found = files::scan(&homes, &Redactor::default());
            assert!(found.is_empty(), "the brief isn't on disk yet");
            scanned.send(()).unwrap();
            before_sync.await.unwrap();
            Ok(found)
        });
        let accepting = async {
            after_scan.await.unwrap();
            let acceptance = factory_edit::make_brief(
                &daemon,
                &host,
                &name,
                async { Ok("# Export\n".to_string()) },
                Answering {
                    id,
                    resolution: Resolution::yes_no(YesNo::Yes),
                },
            );
            tokio::pin!(acceptance);
            // Try the offending order exactly: scan, accept, stale sync. If
            // the scan excludes acceptance, it must finish before acceptance
            // can start. No sleep or race with the store's writer is needed.
            let can_accept = host.factory_file.try_lock().is_ok();
            if can_accept {
                acceptance.as_mut().await.unwrap();
            }
            resume.send(()).unwrap();
            if !can_accept {
                acceptance.await.unwrap();
            }
        };
        let (listed, ()) = tokio::join!(scanning, accepting);
        listed.unwrap();
        let listed = list(&daemon, ArtifactListParams { factory: None })
            .await
            .unwrap();
        let brief = listed
            .iter()
            .find(|a| a.path == "knowledge/briefs/export.md")
            .unwrap();
        assert_eq!(brief.project.as_deref(), Some("other"));
    }
}
