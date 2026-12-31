//! Runs eligible to go on after a restart or your factory-wide resume.
//! Interrupted runs and unanswered waits are never made runnable here.

use super::FactoryHost;
use crate::daemon::Daemon;
use crate::runs;
use forge_core::run::{RunStatus, WaitReason};
use forge_store::runs::Run;
use forge_store::{Connection, StoreError};
use std::sync::Arc;

/// Whether a task that left may be taken up again. Used both by resume's
/// scan and the leaving task, so racing a resume cannot strand it.
pub(crate) fn pending(c: &Connection, run: &Run) -> Result<bool, StoreError> {
    if !forge_store::pause::may_start(c, &run.project)? {
        return Ok(false);
    }
    Ok(match run.status {
        RunStatus::Queued | RunStatus::Suspended => true,
        RunStatus::Waiting => {
            !matches!(
                run.wait_reason,
                Some(WaitReason::Provider | WaitReason::GoOn)
            ) && !forge_store::approvals::has_pending(c, &run.id)?
        }
        _ => false,
    })
}

impl FactoryHost {
    pub(crate) async fn resume_pending(
        self: &Arc<Self>,
        daemon: &Arc<Daemon>,
    ) -> Result<(), StoreError> {
        let pending = self
            .store
            .read(|c| {
                let runs = forge_store::runs::with_status(
                    c,
                    &[RunStatus::Queued, RunStatus::Suspended, RunStatus::Waiting],
                )?;
                let mut ready = Vec::new();
                for run in runs {
                    if pending(c, &run)? {
                        ready.push(run);
                    }
                }
                Ok(ready)
            })
            .await?;
        for run in pending {
            runs::spawn(Arc::clone(daemon), Arc::clone(self), run);
        }
        Ok(())
    }
}
