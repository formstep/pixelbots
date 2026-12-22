//! Getting forged running (spec §14.1). On macOS it runs as a launchd
//! LaunchAgent (`launch::agent`) that starts at login and restarts if it
//! dies; `forge` installs it the first time it's needed. Elsewhere, or with
//! `FORGE_NO_LAUNCHD=1`, forge starts forged in the background itself.

mod agent;
mod log;
pub mod running;

pub use agent::{Agent, LABEL};

use anyhow::Context;
use forge::{Client, ClientError};
use forge_proto::{Check, CheckStatus, DaemonStatus, method, paths};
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
    let log = log::Since::now();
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
                let said = log.path().display();
                return Err(match log.error() {
                    Some(why) => anyhow::anyhow!("forged didn't come up ({said}):\n  {why}"),
                    None => anyhow::Error::new(e)
                        .context(format!("forged didn't come up; its log is {said}")),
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

/// What `forge doctor` and `/doctor` show: forged's own checks, then
/// whether it's the build this forge would start.
pub async fn doctor(client: &Client) -> Result<Vec<Check>, ClientError> {
    let mut checks: Vec<Check> = client.call(method::DAEMON_DOCTOR, ()).await?;
    checks.extend(check_build(client).await);
    Ok(checks)
}

/// Whether the forged that answers `client` is another build than the one
/// this forge would start, as a check that says what to do about it.
pub async fn check_build(client: &Client) -> Option<Check> {
    let status: DaemonStatus = client.call(method::DAEMON_STATUS, ()).await.ok()?;
    let beside = forged_binary()?;
    let another = move || forge::builds::another_runs(&status, &beside);
    if !tokio::task::spawn_blocking(another).await.ok()? {
        return None;
    }
    let how = if use_launchd() {
        "`forge daemon install` starts this one's"
    } else {
        "`forge daemon restart` starts this one's"
    };
    Some(Check {
        name: "build".into(),
        status: CheckStatus::Warn,
        detail: format!("the forged that runs is another build than this forge: {how}"),
    })
}

/// Stop forged, however it was started, and wait until it has ended:
/// whether one ran. Its runs are suspended and go on when it starts.
pub fn stop() -> anyhow::Result<bool> {
    if use_launchd() {
        let agent = Agent::of_this_mac()?;
        if agent.loaded() {
            println!("{}", running::STOPPING);
            agent.stop()?;
            return Ok(true);
        }
    }
    running::end()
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
