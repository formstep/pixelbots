//! forged: the Forge daemon (spec §14).
//!
//! One process serves every registered factory. Each factory has a host with
//! its own SQLite store, config and runs. Clients talk JSON-RPC over a Unix
//! socket that only your user can open.

mod context;
mod daemon;
mod host;
mod platform;
mod providers;
mod rpc;
mod runs;
mod server;
mod starter;

pub use daemon::{Daemon, DaemonConfig};

use anyhow::Context;
use std::sync::Arc;
use std::time::Duration;

/// How long a clean shutdown waits for runs to reach a step boundary.
const DRAIN_GRACE: Duration = Duration::from_secs(20);

/// Run the daemon until it's told to stop (SIGTERM, SIGINT or
/// `daemon.restart`). Running runs are suspended at their next step boundary
/// and resume by themselves on the next start.
pub async fn run(cfg: DaemonConfig) -> anyhow::Result<()> {
    platform::lock::create_private_dir(&cfg.data_dir)
        .with_context(|| format!("can't create {}", cfg.data_dir.display()))?;
    let _lock = platform::lock::DaemonLock::acquire(&cfg.data_dir.join("forged.lock"))?;

    let daemon = Daemon::start(cfg).await?;
    let listener = server::bind(&daemon.cfg.socket)?;
    tracing::info!(socket = %daemon.cfg.socket.display(), pid = std::process::id(), "forged is listening");
    let server = tokio::spawn(server::serve(Arc::clone(&daemon), listener));

    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        _ = term.recv() => tracing::info!("SIGTERM: shutting down"),
        _ = tokio::signal::ctrl_c() => tracing::info!("SIGINT: shutting down"),
        () = daemon.stopped() => tracing::info!("restart requested: shutting down"),
    }

    daemon.drain(DRAIN_GRACE).await;
    server.abort();
    let _ = std::fs::remove_file(&daemon.cfg.socket);
    tracing::info!("forged stopped");
    Ok(())
}
