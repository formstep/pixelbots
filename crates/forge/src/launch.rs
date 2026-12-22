//! Getting forged running (spec §14.1). On macOS it runs as a launchd
//! LaunchAgent (`launch::agent`) that starts at login and restarts if it
//! dies; `forge` installs it the first time it's needed. Elsewhere, or with
//! `FORGE_NO_LAUNCHD=1`, forge starts forged in the background itself.

mod agent;

pub use agent::{Agent, LABEL};

use anyhow::Context;
use forge::{Client, ClientError};
use forge_proto::paths;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

/// How long forged gets to come up.
const COMES_UP_WITHIN: Duration = Duration::from_secs(10);

/// How often forge asks launchd again while forged isn't up: a forged that
/// was still stopping is gone by then, and has to be loaded again.
const ASKED_AGAIN_AFTER: Duration = Duration::from_secs(1);

/// Connect, starting forged first if it isn't running.
pub async fn connect() -> anyhow::Result<Client> {
    let socket = paths::socket_path();
    match Client::connect(&socket).await {
        Ok(c) => return Ok(c),
        Err(ClientError::Io(_)) => {}
        Err(e) => return Err(e.into()),
    }
    start()?;
    let mut asked = tokio::time::Instant::now();
    let deadline = asked + COMES_UP_WITHIN;
    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        match Client::connect(&socket).await {
            Ok(c) => return Ok(c),
            Err(ClientError::Io(_)) if tokio::time::Instant::now() < deadline => {
                if use_launchd() && asked.elapsed() >= ASKED_AGAIN_AFTER {
                    start()?;
                    asked = tokio::time::Instant::now();
                }
            }
            Err(e) => {
                return Err(e).with_context(|| {
                    format!(
                        "forged didn't come up; its log is in {}",
                        paths::log_dir().display()
                    )
                });
            }
        }
    }
}

/// Connect again after forged went away. Under launchd it's launchd's to
/// bring back: one you stopped (`forge daemon stop`) or uninstalled stays
/// so, whatever is still open.
pub async fn reconnect() -> anyhow::Result<Client> {
    if use_launchd() {
        return Ok(Client::connect(&paths::socket_path()).await?);
    }
    connect().await
}

/// Start forged the platform's way.
pub fn start() -> anyhow::Result<()> {
    if use_launchd() {
        return Agent::of_this_mac()?.start();
    }
    spawn_detached()
}

pub fn use_launchd() -> bool {
    cfg!(target_os = "macos") && std::env::var_os("FORGE_NO_LAUNCHD").is_none()
}

fn spawn_detached() -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    let logs = paths::log_dir();
    std::fs::create_dir_all(&logs)?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(logs.join("forged.log"))?;
    std::process::Command::new(forged_binary().context(NO_FORGED)?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .process_group(0)
        .spawn()
        .context("can't start forged")?;
    Ok(())
}

/// What's said when [`forged_binary`] finds none.
const NO_FORGED: &str = "can't find the forged binary next to forge or on PATH";

/// forged next to this forge binary, else the one on PATH.
fn forged_binary() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.with_file_name("forged");
    if beside.exists() {
        return Some(beside);
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|dir| dir.join("forged"))
        .find(|p| p.exists())
}
