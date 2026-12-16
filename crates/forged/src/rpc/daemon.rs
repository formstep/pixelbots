//! `daemon.*`: status, restart and the `forge doctor` checks.

use super::{Reply, ok};
use crate::daemon::Daemon;
use forge_proto::{Check, CheckStatus, DaemonStatus, PROTOCOL_VERSION, RestartParams};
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

pub async fn doctor(daemon: &Daemon) -> Vec<Check> {
    let mut checks = vec![
        private("data folder", &daemon.cfg.data_dir, 0o700),
        private("socket", &daemon.cfg.socket, 0o600),
        launchd(),
        login_env(&*daemon.refresh_login_env().await),
    ];
    for host in daemon.hosts() {
        let summary = host.summary();
        checks.push(match summary.problem {
            None => check(
                &format!("factory {}", summary.id),
                CheckStatus::Ok,
                format!(
                    "{} bots, {} channels at {}",
                    summary.bots, summary.channels, summary.path
                ),
            ),
            Some(why) => check(&format!("factory {}", summary.id), CheckStatus::Fail, why),
        });
    }
    checks.push(claude(daemon).await);
    checks.push(chrome(daemon));
    checks
}

/// Bots browse with `forge browser` in a headless Chrome (spec §11): which
/// one?
fn chrome(daemon: &Daemon) -> Check {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    match crate::browser::find_chrome(daemon.cfg.browser.chrome.as_deref(), home.as_deref()) {
        Some(chrome) => check("Chrome", CheckStatus::Ok, chrome.display().to_string()),
        None => check(
            "Chrome",
            CheckStatus::Warn,
            match &daemon.cfg.browser.chrome {
                Some(given) => format!("{} isn't there; bots can't browse", given.display()),
                None => "not installed; bots can't browse until you install Google Chrome".into(),
            },
        ),
    }
}

/// Bots run in Claude Code on your subscription (ADR 0006): is it there,
/// and are you logged in?
async fn claude(daemon: &Daemon) -> Check {
    let login = daemon.login_env().await;
    let program = daemon
        .cfg
        .claude
        .clone()
        .or_else(|| crate::runs::claude::find_claude(&login));
    let Some(program) = program else {
        return check(
            "Claude Code",
            CheckStatus::Fail,
            "not installed: there's no `claude` on your PATH",
        );
    };
    match crate::runs::claude::auth_status(&program, &login).await {
        Ok(how) => check("Claude Code", CheckStatus::Ok, how),
        Err(why) => check("Claude Code", CheckStatus::Fail, why),
    }
}

/// The login environment was just captured again; say what commands get.
fn login_env(env: &crate::platform::login_env::Env) -> Check {
    match env.get("PATH") {
        Some(path) => check(
            "login environment",
            CheckStatus::Ok,
            format!(
                "{} variables captured; commands get PATH with {} folders",
                env.len(),
                path.split(':').filter(|p| !p.is_empty()).count()
            ),
        ),
        None => check(
            "login environment",
            CheckStatus::Warn,
            "no PATH in your login environment; commands may not find programs",
        ),
    }
}

fn check(name: &str, status: CheckStatus, detail: impl Into<String>) -> Check {
    Check {
        name: name.into(),
        status,
        detail: detail.into(),
    }
}

fn private(name: &str, path: &Path, want: u32) -> Check {
    match std::fs::metadata(path) {
        Ok(m) if m.permissions().mode() & 0o777 == want => check(
            name,
            CheckStatus::Ok,
            format!("{} ({want:o})", path.display()),
        ),
        Ok(m) => check(
            name,
            CheckStatus::Fail,
            format!(
                "{} is {:o}, should be {want:o}",
                path.display(),
                m.permissions().mode() & 0o777
            ),
        ),
        Err(e) => check(name, CheckStatus::Fail, format!("{}: {e}", path.display())),
    }
}

fn launchd() -> Check {
    // launchd sets XPC_SERVICE_NAME to the job's label.
    match std::env::var("XPC_SERVICE_NAME") {
        Ok(label) if label.starts_with("local.forge") => {
            check("launchd", CheckStatus::Ok, format!("running as {label}"))
        }
        _ if cfg!(target_os = "macos") => check(
            "launchd",
            CheckStatus::Warn,
            "forged wasn't started by launchd, so it won't restart by itself; `forge daemon install` sets that up",
        ),
        _ => check(
            "launchd",
            CheckStatus::Ok,
            "not on macOS; start forged yourself",
        ),
    }
}
