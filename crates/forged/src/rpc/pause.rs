//! The person's factory-wide pause, on this Mac or a paired device.
//! Bots reach only tools, none of which calls this module.

use super::{Failure, host};
use crate::daemon::Daemon;
use forge_core::caller::Caller;
use forge_proto::{WorkParams, WorkState};
use forge_store::pause;
use std::sync::Arc;

fn scoped(
    daemon: &Daemon,
    p: &WorkParams,
    by: Caller,
) -> Result<Arc<crate::host::FactoryHost>, Failure> {
    if by.phone().is_some() && p.factory.as_deref().is_none_or(str::is_empty) {
        return Err(Failure::invalid("name the factory explicitly"));
    }
    host(daemon, p.factory.as_deref())
}

pub(super) async fn state(
    daemon: &Daemon,
    p: WorkParams,
    by: Caller,
) -> Result<WorkState, Failure> {
    let host = scoped(daemon, &p, by)?;
    Ok(WorkState {
        paused_at_ms: host.store.read(pause::paused_at).await?,
    })
}

pub(super) async fn pause(
    daemon: &Arc<Daemon>,
    p: WorkParams,
    by: Caller,
) -> Result<WorkState, Failure> {
    let host = scoped(daemon, &p, by)?;
    let _one_change = host.work_state.lock().await;
    let channel = host.main_chat();
    let id = daemon.ids.new_uuid().to_string();
    let paused_at_ms = host
        .write(daemon.now_ms(), move |tx| {
            if pause::paused_at(tx.conn())?.is_none() {
                pause::pause(tx)?;
                crate::host::post_notice(
                    tx,
                    &id,
                    &channel,
                    "Everything is paused. Bots answer when you resume.",
                    None,
                )?;
            }
            pause::paused_at(tx.conn())
        })
        .await?;
    // Stored first: no new claim can pass while existing tasks stop at
    // their step boundary, exactly as they do during an install.
    host.suspend_all();
    crate::workflows::suspend_checks(daemon, &host)
        .await
        .map_err(Failure::half_done)?;
    Ok(WorkState { paused_at_ms })
}

pub(super) async fn resume(
    daemon: &Arc<Daemon>,
    p: WorkParams,
    by: Caller,
) -> Result<WorkState, Failure> {
    let host = scoped(daemon, &p, by)?;
    let _one_change = host.work_state.lock().await;
    let channel = host.main_chat();
    let id = daemon.ids.new_uuid().to_string();
    host.write(daemon.now_ms(), move |tx| {
        if pause::paused_at(tx.conn())?.is_some() {
            pause::resume(tx)?;
            crate::host::post_notice(tx, &id, &channel, "Work can go on.", None)?;
        }
        Ok(())
    })
    .await?;
    // The leaving task takes itself up if this scan finds it still tracked.
    host.resume_pending(daemon)
        .await
        .map_err(Failure::half_done)?;
    daemon.workflows.notify_one();
    Ok(WorkState { paused_at_ms: None })
}
