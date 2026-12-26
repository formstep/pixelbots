//! Getting forged running (spec §14.1). On macOS it runs as a launchd
//! LaunchAgent (`launch::agent`) that starts at login and restarts if it
//! dies; `forge` installs it the first time it's needed. Elsewhere, or with
//! `FORGE_NO_LAUNCHD=1`, forge starts forged in the background itself.

mod agent;
mod log;
pub mod running;

pub use agent::LABEL;

use agent::Agent;

use anyhow::{Context, bail};
use forge::{Client, ClientError};
use forge_proto::{Check, CheckStatus, DaemonStatus, method, paths};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::time::Instant;

/// Set, it keeps a Forge apart from your login item: forge starts its forged
/// in the background itself.
const NO_LAUNCHD: &str = "FORGE_NO_LAUNCHD";

/// How long forged gets to come up.
const COMES_UP_WITHIN: Duration = Duration::from_secs(10);

/// How often forge tries its socket while forged comes up. A try costs next
/// to nothing, and forged is there within a few of them: a longer wait is
/// most of what starting it takes.
const TRIED_AGAIN_AFTER: Duration = Duration::from_millis(10);

/// How often forge asks launchd again while forged isn't up: a forged that
/// was still stopping is gone by then, and has to be loaded again.
const ASKED_AGAIN_AFTER: Duration = Duration::from_secs(1);

/// Connect, starting forged first if it isn't running.
pub async fn connect() -> anyhow::Result<Client> {
    let socket = paths::socket_path();
    let log = log::Since::now();
    let deadline = Instant::now() + COMES_UP_WITHIN;
    match connect_by(&socket, deadline).await {
        Ok(c) => return Ok(c),
        Err(e) if !e.is_not_up() => return Err(e.into()),
        // One is there, and still starting.
        Err(e) if Instant::now() >= deadline => return Err(didnt_come_up(&log, e)),
        Err(_) => {}
    }
    start()?;
    let mut asked = Instant::now();
    let deadline = asked + COMES_UP_WITHIN;
    loop {
        tokio::time::sleep(TRIED_AGAIN_AFTER).await;
        match connect_by(&socket, deadline).await {
            Ok(c) => return Ok(c),
            Err(e) if e.is_not_up() && Instant::now() < deadline => {
                if use_launchd() && asked.elapsed() >= ASKED_AGAIN_AFTER {
                    start()?;
                    asked = Instant::now();
                }
            }
            Err(e) => return Err(didnt_come_up(&log, e)),
        }
    }
}

/// Connect, giving up at `deadline`: a forged that's starting has its
/// socket already, and answers on it only once it serves.
async fn connect_by(socket: &Path, deadline: Instant) -> Result<Client, ClientError> {
    tokio::time::timeout_at(deadline, Client::connect(socket))
        .await
        .unwrap_or_else(|late| Err(ClientError::Io(late.into())))
}

/// What's said when forged isn't up in time, `e` being the last try's: why,
/// if its log has it.
fn didnt_come_up(log: &log::Since, e: ClientError) -> anyhow::Error {
    let said = log.path().display();
    match log.error() {
        Some(why) => anyhow::anyhow!("forged didn't come up ({said}):\n  {why}"),
        None => anyhow::Error::new(e).context(format!("forged didn't come up; its log is {said}")),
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

/// Install forged as a login item, or again for the forged beside this
/// forge. One that runs is stopped first.
pub fn install() -> anyhow::Result<()> {
    let agent = login_item(std::env::var_os(NO_LAUNCHD).as_deref())?;
    if !agent.loaded() {
        running::end()?;
    }
    agent.install()
}

/// Take the login item out, and stop its forged.
pub fn uninstall() -> anyhow::Result<()> {
    login_item(std::env::var_os(NO_LAUNCHD).as_deref())?.uninstall()
}

/// Your login item, to change it. There's one on a Mac, whatever this
/// forge's home is, so a Forge kept apart with `FORGE_NO_LAUNCHD`, which
/// `apart` is, isn't given it: it would have your Mac start the Forge kept
/// apart in place of yours.
fn login_item(apart: Option<&OsStr>) -> anyhow::Result<Agent> {
    if apart.is_some() {
        bail!(
            "{NO_LAUNCHD} is set, so this Forge is kept apart from your login item, which is \
             left as it is; `forge daemon start` and `forge daemon stop` are this one's"
        );
    }
    Agent::of_this_mac()
}

/// Start forged the platform's way.
pub fn start() -> anyhow::Result<()> {
    if use_launchd() {
        return Agent::of_this_mac()?.start();
    }
    spawn_detached()
}

pub fn use_launchd() -> bool {
    cfg!(target_os = "macos") && std::env::var_os(NO_LAUNCHD).is_none()
}

fn spawn_detached() -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    std::fs::create_dir_all(paths::log_dir())?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths::log_file())?;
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
pub const NO_FORGED: &str = "can't find the forged binary next to forge or on PATH";

/// forged next to this forge binary, else the one on PATH.
pub fn forged_binary() -> Option<PathBuf> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;
    use tokio::net::UnixListener;

    /// Its socket is there before it serves: one that never gets that far
    /// is given up on in time.
    #[tokio::test]
    async fn a_forged_that_never_gets_to_serving_isnt_waited_for_past_the_deadline() {
        let dir = tempfile::tempdir().expect("a folder");
        let socket = dir.path().join("s");
        let _starting = UnixListener::bind(&socket).expect("a socket");
        let deadline = Instant::now() + Duration::from_millis(50);
        let tried = tokio::time::timeout(COMES_UP_WITHIN, connect_by(&socket, deadline));
        let late = tried.await.expect("given up").expect_err("nobody answers");
        assert!(late.is_not_up(), "{late}");
    }

    /// A start that fails lets go of who connected meanwhile: that's
    /// forged not up, which is started again, or why it isn't is told.
    #[tokio::test]
    async fn a_forged_that_goes_away_as_it_starts_isnt_up() {
        let dir = tempfile::tempdir().expect("a folder");
        let socket = dir.path().join("s");
        let starting = UnixListener::bind(&socket).expect("a socket");
        let fails = async {
            let (mut client, _) = starting.accept().await.expect("a client");
            // Its hello is taken, so that it's the answer that doesn't come.
            let read = client.read(&mut [0; 4096]).await.expect("read");
            assert!(read > 0, "it said hello");
        };
        let deadline = Instant::now() + COMES_UP_WITHIN;
        let (tried, ()) = tokio::join!(connect_by(&socket, deadline), fails);
        let gone = tried.expect_err("nobody answers");
        assert!(matches!(gone, ClientError::Closed), "{gone}");
        assert!(gone.is_not_up());
    }

    /// Installing or removing it would stop the forged you use and start
    /// another in its place. This asks for the login item only: nothing
    /// here may change it.
    #[test]
    fn a_forge_kept_apart_isnt_given_the_login_item() {
        for set in ["1", ""] {
            let refused = login_item(Some(OsStr::new(set))).err();
            let why = refused.expect("refused").to_string();
            assert!(why.starts_with("FORGE_NO_LAUNCHD is set"), "{why}");
        }
        assert_eq!(login_item(None).is_ok(), cfg!(target_os = "macos"));
    }
}
