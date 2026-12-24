//! `daemon.*`: status, restart and the `forge doctor` checks.

use super::Reply;
use crate::daemon::Daemon;
use forge_core::config::Factory;
use forge_proto::{Check, CheckStatus, DaemonStatus, PROTOCOL_VERSION, RestartParams};
use std::ffi::OsString;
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
        program: daemon.program.clone(),
    }
}

/// Stop the daemon after replying. Under launchd it starts again by itself;
/// running runs are suspended and resume then.
pub fn restart(daemon: &Arc<Daemon>, _params: RestartParams) -> Reply {
    let asked = Arc::clone(daemon);
    // A moment later, so the reply reaches the client first. While forged
    // stops it isn't started: forged is doing what it would ask for.
    daemon.in_background(async move {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        asked.request_stop();
    });
    // `ok` here is the doctor check below; this is the RPC reply.
    super::ok(serde_json::json!({ "restarting": true }))
}

pub async fn doctor(daemon: &Daemon) -> Vec<Check> {
    let mut checks = vec![
        private("data folder", &daemon.cfg.data_dir, 0o700),
        private("socket", &daemon.cfg.socket, 0o600),
        launchd(|name| std::env::var_os(name)),
        login_env(&*daemon.refresh_login_env().await),
    ];
    for host in daemon.hosts() {
        let summary = host.summary();
        let name = format!("factory {}", summary.id);
        checks.push(match summary.problem {
            None => ok(
                &name,
                format!(
                    "{} bots, {} channels at {}",
                    summary.bots, summary.channels, summary.path
                ),
            ),
            Some(why) => fail(&name, why),
        });
        let leads = |factory: &Factory| factory.team().lead.is_some();
        if host.loaded().is_ok_and(|l| !leads(&l.factory)) {
            checks.push(warn(
                &format!("lead of {}", summary.id),
                "none, so a message that names no bot starts nothing in a channel without its \
                 own default bot; add a bot `lead`, or name one as `default_bot` under `[chat]` \
                 in forge.toml",
            ));
        }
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
        Some(chrome) => ok("Chrome", chrome.display().to_string()),
        None => warn(
            "Chrome",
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
        return fail(
            "Claude Code",
            "not installed: there's no `claude` on your PATH",
        );
    };
    match crate::runs::claude::auth_status(&program, &login).await {
        Ok(how) => ok("Claude Code", how),
        Err(why) => fail("Claude Code", why),
    }
}

/// The login environment was just captured again; say what commands get.
fn login_env(env: &crate::platform::login_env::Env) -> Check {
    match env.get("PATH") {
        Some(path) => ok(
            "login environment",
            format!(
                "{} variables captured; commands get PATH with {} folders",
                env.len(),
                path.split(':').filter(|p| !p.is_empty()).count()
            ),
        ),
        None => warn(
            "login environment",
            "no PATH in your login environment; commands may not find programs",
        ),
    }
}

fn private(name: &str, path: &Path, want: u32) -> Check {
    match std::fs::metadata(path) {
        Ok(m) if m.permissions().mode() & 0o777 == want => {
            ok(name, format!("{} ({want:o})", path.display()))
        }
        Ok(m) => fail(
            name,
            format!(
                "{} is {:o}, should be {want:o}",
                path.display(),
                m.permissions().mode() & 0o777
            ),
        ),
        Err(e) => fail(name, format!("{}: {e}", path.display())),
    }
}

/// Whether launchd keeps forged running, by its environment `var`.
fn launchd(var: impl Fn(&str) -> Option<OsString>) -> Check {
    // launchd sets XPC_SERVICE_NAME to the job's label.
    let label = var("XPC_SERVICE_NAME").and_then(|label| label.into_string().ok());
    match label {
        Some(label) if label.starts_with("local.forge") => {
            ok("launchd", format!("running as {label}"))
        }
        // The login item is another Forge's, which this one leaves alone.
        _ if var("FORGE_NO_LAUNCHD").is_some() => ok(
            "launchd",
            "not used, as FORGE_NO_LAUNCHD says: `forge` starts forged when it isn't running",
        ),
        _ if cfg!(target_os = "macos") => warn(
            "launchd",
            "forged wasn't started by launchd, so it won't restart by itself; `forge daemon install` sets that up",
        ),
        _ => ok("launchd", "not on macOS; start forged yourself"),
    }
}

/// A check that passed.
fn ok(name: &str, detail: impl Into<String>) -> Check {
    Check {
        name: name.into(),
        status: CheckStatus::Ok,
        detail: detail.into(),
    }
}

/// A check that works but deserves a look.
fn warn(name: &str, detail: impl Into<String>) -> Check {
    Check {
        name: name.into(),
        status: CheckStatus::Warn,
        detail: detail.into(),
    }
}

/// A check that failed: `forge doctor` exits non-zero.
fn fail(name: &str, detail: impl Into<String>) -> Check {
    Check {
        name: name.into(),
        status: CheckStatus::Fail,
        detail: detail.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DaemonConfig;
    use forge_proto::ProgramFile;

    /// Your login item is another Forge's then: nothing here says to
    /// install it.
    #[test]
    fn a_forged_kept_apart_from_launchd_isnt_told_to_be_a_login_item() {
        let said = |set: &[(&str, &str)]| {
            let var = |name: &str| set.iter().find(|(n, _)| *n == name).map(|(_, v)| v.into());
            let check = launchd(var);
            (check.status, check.detail)
        };
        let label = ("XPC_SERVICE_NAME", "local.forge.forged");
        let terminal = ("XPC_SERVICE_NAME", "application.com.apple.Terminal.1");
        let apart = ("FORGE_NO_LAUNCHD", "1");
        for set in [&[apart][..], &[terminal, apart]] {
            let (status, detail) = said(set);
            assert_eq!(status, CheckStatus::Ok, "{detail}");
            assert!(!detail.contains("daemon install"), "{detail}");
        }
        assert!(said(&[label]).1.contains("running as local.forge.forged"));
        if cfg!(target_os = "macos") {
            for set in [&[][..], &[terminal]] {
                let (status, detail) = said(set);
                assert_eq!(status, CheckStatus::Warn, "{detail}");
                assert!(detail.contains("`forge daemon install`"), "{detail}");
            }
        }
    }

    /// Built again while it runs, it's still the old one that answers.
    #[tokio::test]
    async fn status_names_the_file_forged_was_started_from_as_it_was_then() {
        let home = tempfile::tempdir().expect("a home");
        let forged = home.path().join("forged");
        std::fs::write(&forged, "old").expect("a forged");
        let then = ProgramFile::at(&forged).expect("its file");
        let daemon = Daemon::start(DaemonConfig {
            bridge: forged.clone(),
            ..crate::testing::config(&home.path().join("data"))
        })
        .await
        .expect("started");
        std::fs::write(&forged, "built again").expect("another");
        assert_eq!(status(&daemon).program, Some(then));
    }

    /// The moment a restart waits, so its answer is sent first, is
    /// forged's: once forged has stopped, nothing of it is left to ask
    /// again.
    #[tokio::test]
    async fn a_restart_asked_for_as_forged_stops_is_given_up_with_it() {
        let (_home, daemon) = crate::testing::forged().await;
        tokio::time::pause();
        let _answer = restart(&daemon, RestartParams::default());
        daemon.drain(std::time::Duration::ZERO).await;
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let asked = tokio::time::timeout(std::time::Duration::ZERO, daemon.stopped()).await;
        assert!(asked.is_err(), "forged was asked to stop after it had");
    }

    /// A restart asks forged to stop, a moment later.
    #[tokio::test]
    async fn a_restart_asks_forged_to_stop() {
        let (_home, daemon) = crate::testing::forged().await;
        tokio::time::pause();
        let _answer = restart(&daemon, RestartParams::default());
        let asked = tokio::time::timeout(std::time::Duration::from_secs(1), daemon.stopped());
        asked.await.expect("forged is asked to stop");
    }
}
