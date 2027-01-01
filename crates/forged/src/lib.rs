//! forged: the Forge daemon (spec §14).
//!
//! One process serves every registered factory. Each factory has a host with
//! its own SQLite store, config and runs. Clients talk JSON-RPC over a Unix
//! socket that only your user can open.

mod after_limit;
mod asks;
mod at_once;
mod board;
pub mod bridge;
pub mod browser;
mod checks;
mod context;
mod copies;
mod daemon;
mod deleted_bots;
mod erasing;
mod files;
mod findings;
mod first_run;
mod git;
pub mod github;
mod host;
mod inside;
mod limits;
mod local;
pub mod log;
mod mcp;
mod me;
mod models;
mod moving;
mod new_bots;
mod notifier;
mod permits;
mod phone;
mod plans;
mod platform;
pub mod reader;
mod redaction;
mod reports;
mod requests;
mod retold;
mod routines;
mod rpc;
mod runner;
mod runs;
mod server;
mod sessions;
mod starter;
#[cfg(test)]
mod testing;
mod tools;
mod trust;
mod unasked;
mod upkeep;
mod workflows;
mod workplaces;
mod workspace;
mod worktrees;

pub use browser::BrowserConfig;
pub use daemon::{Daemon, DaemonConfig};
pub use platform::inherited::close as close_inherited;
pub use platform::notify::{Notice, Notices};
pub use platform::secrets::Store as SecretStore;
pub use routines::Here;

use anyhow::Context;
use std::sync::Arc;
use std::time::Duration;

/// How long a clean shutdown waits for runs to reach a step boundary.
const DRAIN_GRACE: Duration = Duration::from_secs(20);

/// Run the daemon until it's told to stop (SIGTERM, SIGINT or
/// `daemon.restart`). Running runs are suspended at their next step boundary
/// and resume by themselves on the next start.
pub async fn run(cfg: DaemonConfig) -> anyhow::Result<()> {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let signalled = async move {
        tokio::select! {
            _ = term.recv() => tracing::info!("SIGTERM: shutting down"),
            _ = tokio::signal::ctrl_c() => tracing::info!("SIGINT: shutting down"),
        }
    };
    serve_until(cfg, signalled).await
}

/// Run the daemon until `stop` completes or a client asks it to restart.
/// Tests use this to run a daemon inside the test process.
pub async fn serve_until(
    cfg: DaemonConfig,
    stop: impl std::future::Future<Output = ()>,
) -> anyhow::Result<()> {
    platform::lock::create_private_dir(&cfg.data_dir)
        .with_context(|| format!("can't create {}", cfg.data_dir.display()))?;
    let lock = cfg.data_dir.join(forge_proto::paths::LOCK_FILE);
    let _lock = platform::lock::DaemonLock::acquire(&lock)?;
    // Before the factories: one that can't be opened ends forged, and
    // launchd starts it over and over.
    upkeep::small_log(cfg.log.as_deref());

    // Before the factories too: a run taken up as one opens connects to it.
    // Whatever connects waits there until it's served.
    let socket = cfg.socket.clone();
    let listener = server::bind(&socket)?;
    let served = serve_on(listener, cfg, stop).await;
    // However it ended, and while the lock is held: a later forged's stays.
    let _ = std::fs::remove_file(&socket);
    served
}

/// Start the daemon and serve it on `listener` until `stop` completes or a
/// client asks it to restart. A start that fails closes `listener`, which
/// lets go of the clients that wait on it.
async fn serve_on(
    listener: tokio::net::UnixListener,
    cfg: DaemonConfig,
    stop: impl std::future::Future<Output = ()>,
) -> anyhow::Result<()> {
    let daemon = Daemon::start(cfg).await?;
    tracing::info!(socket = %daemon.cfg.socket.display(), pid = std::process::id(), "forged is listening");
    let server = tokio::spawn(server::serve(Arc::clone(&daemon), listener));
    daemon.in_background(routines::keep_looking(Arc::clone(&daemon)));
    daemon.in_background(reports::keep_looking(Arc::clone(&daemon)));
    daemon.in_background(findings::keep_looking(Arc::clone(&daemon)));
    let telling = notifier::start(Arc::clone(&daemon));
    daemon.in_background(workflows::keep_going(Arc::clone(&daemon)));
    daemon.in_background(board::held::keep_looking(Arc::clone(&daemon)));
    daemon.in_background(board::done::keep_looking(Arc::clone(&daemon)));
    daemon.in_background(copies::arriving::keep_looking(Arc::clone(&daemon)));
    daemon.in_background(copies::gone::keep_looking(Arc::clone(&daemon)));
    daemon.in_background(upkeep::keep_up(Arc::clone(&daemon)));
    daemon.in_background(phone::keep_connected(Arc::clone(&daemon)));

    tokio::select! {
        () = stop => {}
        () = daemon.stopped() => tracing::info!("restart requested: shutting down"),
    }

    // Only a display already under way may keep its receipt alive after
    // draining. Don't keep serving RPCs during that additional wait.
    telling.cancel();
    daemon.drain(DRAIN_GRACE).await;
    server.abort();
    telling.stop().await;
    tracing::info!("forged stopped");
    Ok(())
}
