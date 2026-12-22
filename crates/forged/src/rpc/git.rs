//! `git.*`: the snapshots of what bots' git commands lost, and
//! putting one back (spec §8.6, `/git restore`).
//!
//! A restore is Forge's own act, on your say: it first saves what is there
//! now as another snapshot, so the restore can be undone the same way.

use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::git::{self, Snapshot};
use crate::platform::login_env;
use crate::platform::sandbox::walled;
use crate::rpc::stored;
use forge_core::run::RunStatus;
use forge_proto::{GitRestoreParams, GitSnapshotsParams, RestoreResult, SnapshotInfo, code};
use forge_store::git_snapshots::{self, GitSnapshot};
use forge_store::runs;
use std::path::Path;

/// The runs that may still go on, and so work in their project's tree.
const UNFINISHED: &[RunStatus] = &[
    RunStatus::Queued,
    RunStatus::Running,
    RunStatus::Waiting,
    RunStatus::Suspended,
    RunStatus::Interrupted,
];

pub async fn snapshots(
    daemon: &Daemon,
    p: GitSnapshotsParams,
) -> Result<Vec<SnapshotInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.min(500);
    let found = host
        .store
        .read(move |c| {
            git_snapshots::recent(c, limit)?
                .into_iter()
                .map(|s| Ok((number(c, &s)?, s)))
                .collect::<forge_store::Result<Vec<_>>>()
        })
        .await?;
    Ok(found.iter().map(|(n, s)| info(s, *n)).collect())
}

/// Put a snapshot back. Refused while a run is working in that project.
pub async fn restore(daemon: &Daemon, p: GitRestoreParams) -> Result<RestoreResult, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let id = stored(p.id);
    let (snap, working) = host
        .store
        .read(move |c| {
            let Some(snap) = git_snapshots::get(c, id)? else {
                return Ok(None);
            };
            // A run that will go on works in the tree as it left it.
            let working: Vec<i64> = runs::with_status(c, UNFINISHED)?
                .into_iter()
                .filter(|r| r.project.is_some() && r.project == snap.project)
                .map(|r| r.number)
                .collect();
            Ok(Some((snap, working)))
        })
        .await?
        .ok_or_else(|| Failure::new(code::NOT_FOUND, format!("no snapshot {}", p.id)))?;
    if let Some(n) = working.first() {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "run {n} is working in this project; wait for it to end or cancel it, \
                 then restore"
            ),
        ));
    }
    if !Path::new(&snap.repo).is_dir() {
        return Err(Failure::new(
            code::CONFLICT,
            format!("`{}` isn't on this Mac any more", snap.repo),
        ));
    }

    let repo = Path::new(&snap.repo);
    // A bot may have written there: Forge's git runs walled (ADR 11).
    let wall = walled::mark(repo, &daemon.cfg.data_dir);
    let mut base = login_env::for_command(&*daemon.login_env().await, &[]);
    base.push(wall);
    let env = git::safe_env(repo, &base, forge_core::permissions::Hooks::Off).await;
    let name = format!("restore-{}-{}", snap.id, daemon.now_ms());
    let cant = |e: String| {
        Failure::new(
            code::CONFLICT,
            format!("the snapshot can't be restored: {e}"),
        )
    };
    let snapshot = Snapshot::from_store(&snap);
    let restore = git::check_restore(&snapshot, &env).await.map_err(cant)?;
    let before = restore.save_before(&name, &env).await.map_err(cant)?;
    // Recorded before the restore goes on: if it fails halfway, what was
    // there can still be put back.
    let (project, repo_text) = (snap.project.clone(), snap.repo.clone());
    let before_id = host
        .write(daemon.now_ms(), move |tx| {
            git_snapshots::record(tx, &before.to_store(&repo_text, None, project.as_deref()))
        })
        .await?;
    restore.apply(&env).await.map_err(|e| {
        cant(format!(
            "{e}; what was there before is saved as snapshot {before_id}"
        ))
    })?;
    let (restored, saved) = host
        .write(daemon.now_ms(), move |tx| {
            git_snapshots::restored(tx, id, before_id)?;
            let c = tx.conn();
            let restored = git_snapshots::get(c, id)?;
            let saved = git_snapshots::get(c, before_id)?;
            Ok((restored, saved))
        })
        .await?;
    let missing = || Failure::new(code::INTERNAL, "the snapshot vanished while restoring");
    let restored = restored.ok_or_else(missing)?;
    let saved = saved.ok_or_else(missing)?;
    let run = host
        .store
        .read({
            let r = restored.clone();
            move |c| number(c, &r)
        })
        .await?;
    Ok(RestoreResult {
        restored: info(&restored, run),
        before: info(&saved, None),
    })
}

fn number(c: &forge_store::Connection, s: &GitSnapshot) -> forge_store::Result<Option<u64>> {
    let run = s.run_id.as_deref().map(|id| runs::get(c, id)).transpose()?;
    Ok(run.flatten().and_then(|r| u64::try_from(r.number).ok()))
}

fn info(s: &GitSnapshot, run: Option<u64>) -> SnapshotInfo {
    SnapshotInfo {
        id: u64::try_from(s.id).unwrap_or(0),
        kind: crate::rpc::snapshot_kind(s.kind),
        command: s.command.clone(),
        repo: s.repo.clone(),
        branch: s.branch.clone(),
        git_ref: s.git_ref.clone(),
        run,
        created_at_ms: s.created_at,
        restored: s.restored_at.is_some(),
    }
}
