//! `settings.*`: this Mac's settings that forged goes by. Yours alone: a
//! bot's session calls its tools and nothing else (`server`), and a phone
//! sets none (`forge_proto::phone`).

use super::{Failure, admitting, host};
use crate::after_limit;
use crate::at_once::{self, AtOnce};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use forge_proto::{BotsAtOnce, BotsAtOnceSetParams, FactoryParams, MacSettings};
use std::sync::Arc;

pub async fn get(daemon: &Daemon) -> MacSettings {
    MacSettings {
        go_on_after_limit: daemon.after_limit.goes_on().await,
    }
}

pub async fn set(daemon: &Arc<Daemon>, settings: MacSettings) -> Result<MacSettings, Failure> {
    admitting(daemon)?;
    after_limit::switch(daemon, settings.go_on_after_limit)
        .await
        .map_err(|e| Failure::internal(format!("can't keep the switch: {e}")))?;
    Ok(get(daemon).await)
}

pub fn bots_at_once(daemon: &Daemon, p: &FactoryParams) -> Result<BotsAtOnce, Failure> {
    Ok(at_once_in(&*host(daemon, p.factory.as_deref())?))
}

/// It holds from now on: runs above a lower number go on, and none starts
/// until enough of them have ended or wait for you.
pub fn set_bots_at_once(daemon: &Daemon, p: &BotsAtOnceSetParams) -> Result<BotsAtOnce, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    // One too big for a usize is too big here as well.
    let runs = usize::try_from(p.runs).unwrap_or(usize::MAX);
    let runs = AtOnce::try_from(runs)
        .map_err(|why| Failure::invalid(format!("{} bots at once: {why}", p.runs)))?;
    host.local.set_at_once(runs)?;
    host.slots
        .set_limit(|| host.local.at_once().unwrap_or(runs).get());
    tracing::info!(factory = %host.id, runs = runs.get(), "bots at once set");
    Ok(at_once_in(&host))
}

fn at_once_in(host: &FactoryHost) -> BotsAtOnce {
    let wire = |runs: usize| u32::try_from(runs).unwrap_or(u32::MAX);
    BotsAtOnce {
        runs: wire(host.slots.at_once()),
        most: wire(at_once::MOST),
        problem: host.local.at_once_problem(),
    }
}
