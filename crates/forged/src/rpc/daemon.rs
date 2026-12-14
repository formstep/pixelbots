//! `daemon.*`: status, restart and the `forge doctor` checks.

use super::{Reply, ok};
use crate::daemon::Daemon;
use crate::platform::secrets;
use crate::providers;
use forge_proto::{Check, DaemonStatus, PROTOCOL_VERSION, RestartParams};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

pub fn status(daemon: &Daemon) -> DaemonStatus {
    DaemonStatus {
        version: env!("CARGO_PKG_VERSION").into(),
        protocol: PROTOCOL_VERSION,
        pid: std::process::id(),
        started_at_ms: daemon.started_at_ms,
        data_dir: daemon.cfg.data_dir.display().to_string(),
        socket: daemon.cfg.socket.display().to_string(),
        factories: daemon.hosts().iter().map(|h| h.summary()).collect(),
        active_runs: u32::try_from(daemon.active_runs()).unwrap_or(u32::MAX),
    }
}

/// Stop the daemon after replying. Under launchd it starts again by itself;
/// running runs are suspended and resume then.
pub fn restart(daemon: &Arc<Daemon>, _params: RestartParams) -> Reply {
    let daemon = Arc::clone(daemon);
    // Owned by the daemon's stop token: this only delays the request a moment
    // so the reply reaches the client first.
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        daemon.request_stop();
    });
    ok(serde_json::json!({ "restarting": true }))
}

pub fn doctor(daemon: &Daemon) -> Vec<Check> {
    let mut checks = vec![
        private("data folder", &daemon.cfg.data_dir, 0o700),
        private("socket", &daemon.cfg.socket, 0o600),
        launchd(),
    ];
    for host in daemon.hosts() {
        let summary = host.summary();
        checks.push(match summary.problem {
            None => check(
                &format!("factory {}", summary.id),
                "ok",
                format!(
                    "{} bots, {} channels at {}",
                    summary.bots, summary.channels, summary.path
                ),
            ),
            Some(why) => check(&format!("factory {}", summary.id), "fail", why),
        });
        if let Ok(loaded) = host.loaded() {
            let mut used: Vec<&str> = loaded
                .factory
                .bots
                .values()
                .map(|b| crate::context::provider_name(&loaded.factory, b))
                .collect();
            used.sort_unstable();
            used.dedup();
            for name in used {
                checks.push(provider(&daemon.cfg.data_dir, name));
            }
        }
    }
    checks
}

fn check(name: &str, status: &str, detail: impl Into<String>) -> Check {
    Check {
        name: name.into(),
        status: status.into(),
        detail: detail.into(),
    }
}

fn private(name: &str, path: &Path, want: u32) -> Check {
    match std::fs::metadata(path) {
        Ok(m) if m.permissions().mode() & 0o777 == want => {
            check(name, "ok", format!("{} ({want:o})", path.display()))
        }
        Ok(m) => check(
            name,
            "fail",
            format!(
                "{} is {:o}, should be {want:o}",
                path.display(),
                m.permissions().mode() & 0o777
            ),
        ),
        Err(e) => check(name, "fail", format!("{}: {e}", path.display())),
    }
}

fn launchd() -> Check {
    // launchd sets XPC_SERVICE_NAME to the job's label.
    match std::env::var("XPC_SERVICE_NAME") {
        Ok(label) if label.starts_with("local.forge") => {
            check("launchd", "ok", format!("running as {label}"))
        }
        _ if cfg!(target_os = "macos") => check(
            "launchd",
            "warn",
            "forged wasn't started by launchd, so it won't restart by itself; `forge daemon install` sets that up",
        ),
        _ => check("launchd", "ok", "not on macOS; start forged yourself"),
    }
}

fn provider(data_dir: &Path, name: &str) -> Check {
    let label = format!("provider {name}");
    if name == "fake" {
        return check(&label, "ok", "fake replies, no model is called");
    }
    if !providers::KNOWN.contains(&name) {
        return check(&label, "fail", "unknown provider");
    }
    match secrets::get(data_dir, name) {
        Some((_, source)) => check(&label, "ok", format!("API key found ({})", source.as_str())),
        None => check(
            &label,
            "fail",
            format!("no API key; run `forge secret set {name}`"),
        ),
    }
}
