//! Leaving and taking up a run deferred by the factory's pause.
//! The store gate is authoritative; these checks only avoid needless setup
//! and close the race between a resume scan and a task still suspending.

use crate::daemon::Daemon;
use crate::host::{FactoryHost, resuming};
use forge_core::run::RunStatus;
use forge_store::{StoreError, pause, runs};
use std::sync::Arc;

pub(super) async fn check(host: &FactoryHost, project: &str) -> Result<(), StoreError> {
    let project = project.to_string();
    if host
        .store
        .read(move |c| pause::may_start(c, &project))
        .await?
    {
        Ok(())
    } else {
        Err(StoreError::Paused)
    }
}

/// A last-moment claim was deferred. A session that was already running
/// stays resumable, not failed; a queued run stays queued.
pub(super) async fn keep(host: &FactoryHost, now: i64, id: &str) -> Result<(), StoreError> {
    let id = id.to_string();
    host.write(now, move |tx| {
        if let Some(run) = runs::get(tx.conn(), &id)?
            && run.status == RunStatus::Running
        {
            runs::set_status(tx, &id, RunStatus::Suspended, None, None)?;
        }
        Ok(())
    })
    .await
}

pub(super) async fn take_up(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, id: &str) {
    if daemon.is_draining() {
        return;
    }
    let id = id.to_string();
    let pending = host
        .store
        .read(move |c| {
            let Some(run) = runs::get(c, &id)? else {
                return Ok(None);
            };
            if resuming::pending(c, &run)? {
                Ok(Some(run))
            } else {
                Ok(None)
            }
        })
        .await;
    match pending {
        Ok(Some(run)) => super::spawn(Arc::clone(daemon), Arc::clone(host), run),
        Ok(None) => {}
        Err(e) => {
            tracing::error!(factory = %host.id, error = %e, "deferred run couldn't be taken up");
        }
    }
}
