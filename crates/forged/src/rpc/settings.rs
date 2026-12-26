//! `settings.get` and `settings.set`: this Mac's settings that forged goes
//! by. Yours alone: a bot's session calls its tools and nothing else
//! (`server`).

use super::{Failure, admitting};
use crate::after_limit;
use crate::daemon::Daemon;
use forge_proto::MacSettings;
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
