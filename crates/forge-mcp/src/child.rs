//! A local server's process: started in a process group of its own with only
//! the environment it's given, its last lines of stderr kept for when it
//! fails, and stopped as a whole (spec §16.3).

use crate::McpError;
use crate::stderr::{Clear, Stderr};
use forge_core::descriptors::unshared;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// How long a stopped server has to end before it's killed.
const GRACE: Duration = Duration::from_secs(5);

/// How a server that's stopped ends together with all it started.
///
/// It's given the process id of the server, which leads a group of its own
/// and wasn't waited for yet, and how long that has to end by itself.
#[derive(Clone)]
pub struct Ends(Arc<EndsAll>);

type EndsAll = dyn Fn(u32, Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync;

impl Ends {
    pub fn new<F: Future<Output = ()> + Send + 'static>(
        ends: impl Fn(u32, Duration) -> F + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(move |server, grace| Box::pin(ends(server, grace))))
    }
}

impl std::fmt::Debug for Ends {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ends").finish_non_exhaustive()
    }
}

/// How the servers' processes are looked after.
#[derive(Debug, Clone, Default)]
pub struct Care {
    /// What they write to stderr is shown through it.
    pub clear: Clear,
    /// Without it only a server's process group ends.
    pub ends: Option<Ends>,
}

/// How to start a local server.
#[derive(Clone, PartialEq, Eq)]
pub struct Launch {
    /// The program and its arguments; the program is looked up on the
    /// `PATH` in `env`.
    pub command: Vec<String>,
    /// The whole environment it gets; nothing is inherited from forged.
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
}

impl std::fmt::Debug for Launch {
    /// Without the environment's values, which may be secrets.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = self.env.iter().map(|(name, _)| name.as_str()).collect();
        f.debug_struct("Launch")
            .field("command", &self.command)
            .field("env", &names)
            .field("cwd", &self.cwd)
            .finish()
    }
}

/// A running server process. Dropped, its whole group is killed.
#[derive(Debug)]
pub struct Process {
    child: Child,
    group: Option<Pid>,
    pub stderr: Stderr,
    ends: Option<Ends>,
    reader: Option<tokio::task::JoinHandle<()>>,
}

impl Process {
    /// Start `launch`, with its stdin and stdout for the protocol.
    pub fn spawn(
        launch: &Launch,
        care: &Care,
    ) -> Result<(Self, ChildStdout, ChildStdin), McpError> {
        let Some((program, args)) = launch.command.split_first() else {
            return Err(McpError::Start("its command is empty".into()));
        };
        let mut cmd = Command::new(program);
        cmd.args(args)
            .env_clear()
            .envs(launch.env.iter().map(|(k, v)| (k, v)))
            .current_dir(&launch.cwd)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .process_group(0)
            .kill_on_drop(true);
        let mut child = unshared(|| cmd.spawn())
            .map_err(|e| McpError::Start(not_started(program, launch, &e)))?;
        let group = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .map(Pid::from_raw);
        let (Some(stdout), Some(stdin), Some(err)) =
            (child.stdout.take(), child.stdin.take(), child.stderr.take())
        else {
            return Err(McpError::Start("its pipes weren't made".into()));
        };
        let stderr = Stderr::new(care.clear.clone());
        let reader = tokio::spawn(stderr.clone().read(err));
        Ok((
            Self {
                child,
                group,
                stderr,
                ends: care.ends.clone(),
                reader: Some(reader),
            },
            stdout,
            stdin,
        ))
    }

    /// Wait a moment for what it wrote to stderr to be read: it failed,
    /// and its last words say why.
    pub async fn drain_stderr(&mut self) {
        if let Some(reader) = self.reader.take() {
            let _ = tokio::time::timeout(Duration::from_millis(500), reader).await;
        }
    }

    /// The process's id, which is its group's too.
    pub fn id(&self) -> Option<u32> {
        self.child.id()
    }

    /// Stop the server and what it started: SIGTERM, then SIGKILL for what
    /// hasn't ended within a few seconds.
    pub async fn stop(mut self) {
        // Its number is the group's only until it's waited for, so that's
        // last. Kept until it's all killed: a stop given up midway kills the
        // group as it's dropped.
        let (Some(group), Some(server)) = (self.group, self.child.id()) else {
            self.group = None;
            return;
        };
        if let Some(Ends(ends)) = &self.ends {
            ends(server, GRACE).await;
        } else {
            let _ = killpg(group, Signal::SIGTERM);
            group_ends(group).await;
        }
        let _ = killpg(group, Signal::SIGKILL);
        self.group = None;
        if tokio::time::timeout(GRACE, self.child.wait())
            .await
            .is_err()
        {
            tracing::warn!(server, "an MCP server didn't end though it was killed");
        }
    }
}

/// Back once nobody runs in `group` any more, or once [`GRACE`] is over. Who
/// has ended and wasn't waited for doesn't count.
async fn group_ends(group: Pid) {
    let deadline = tokio::time::Instant::now() + GRACE;
    while killpg(group, None).is_ok() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Why `program` couldn't be started. One that isn't on the `PATH` it's
/// looked up on is said to be that, with where it was looked for and what to
/// do; a missing working folder and a script whose interpreter is missing
/// give the same error, and aren't.
fn not_started(program: &str, launch: &Launch, e: &io::Error) -> String {
    let path = launch.env.iter().rfind(|(name, _)| name == "PATH");
    match path {
        Some((_, path))
            if e.kind() == io::ErrorKind::NotFound
                && !program.contains('/')
                && !on_path(program, path, launch) =>
        {
            format!(
                "`{program}` isn't in any folder of the PATH it's looked up on ({path}). Give its \
                 full path in mcp/servers.toml (`command -v {program}` in a terminal says it), or \
                 add its folder to PATH in the file your login shell reads (for zsh ~/.zprofile, \
                 not ~/.zshrc) and run `forge doctor`"
            )
        }
        _ => format!("`{program}` can't be started: {e}"),
    }
}

/// Whether a folder of `path` has a `program` that can be run.
fn on_path(program: &str, path: &str, launch: &Launch) -> bool {
    std::env::split_paths(path).any(|folder| {
        std::fs::metadata(launch.cwd.join(folder).join(program))
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}

impl Drop for Process {
    fn drop(&mut self) {
        if let Some(group) = self.group {
            let _ = killpg(group, Signal::SIGKILL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Why `program`, given `path` as its `PATH` and started in `cwd`,
    /// doesn't start.
    fn why(program: &str, path: Option<&str>, cwd: &Path) -> String {
        let launch = Launch {
            command: vec![program.into()],
            env: path
                .map(|p| ("PATH".into(), p.into()))
                .into_iter()
                .collect(),
            cwd: cwd.into(),
        };
        match Process::spawn(&launch, &Care::default()) {
            Err(McpError::Start(why)) => why,
            other => panic!("{other:?}"),
        }
    }

    fn executable(path: &Path, text: &str) {
        std::fs::write(path, text).expect("written");
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("set");
    }

    #[tokio::test]
    async fn a_program_not_on_its_path_is_said_to_be_that_with_what_to_do() {
        let dir = tempfile::tempdir().expect("a folder");
        let path = format!("/usr/bin:{}", dir.path().display());
        let said = why("no-such-server", Some(&path), dir.path());
        assert!(
            said.starts_with(&format!(
                "`no-such-server` isn't in any folder of the PATH it's looked up on ({path})."
            )),
            "{said}"
        );
        for todo in ["mcp/servers.toml", "~/.zprofile", "`forge doctor`"] {
            assert!(said.contains(todo), "{todo}: {said}");
        }
    }

    /// The same error, for another reason: the program itself is there, or
    /// was never looked up.
    #[tokio::test]
    async fn another_missing_thing_isnt_taken_for_a_program_not_on_its_path() {
        let dir = tempfile::tempdir().expect("a folder");
        let gone = dir.path().join("gone");
        let plain = |program: &str, said: &str| {
            assert!(
                said.starts_with(&format!("`{program}` can't be started: ")),
                "{said}"
            );
        };
        plain("env", &why("env", Some("/usr/bin"), &gone));
        executable(&dir.path().join("script"), "#!/no/such/interpreter\n");
        let here = dir.path().display().to_string();
        plain("script", &why("script", Some(&here), dir.path()));
        plain(
            "/no/such/server",
            &why("/no/such/server", Some("/usr/bin"), dir.path()),
        );
        plain("no-such-server", &why("no-such-server", None, dir.path()));
    }

    /// What's looked up is the `PATH` the server is given, not forged's.
    #[tokio::test]
    async fn a_program_only_on_its_own_path_starts() {
        let dir = tempfile::tempdir().expect("a folder");
        executable(&dir.path().join("only-here"), "#!/bin/sh\nexec cat\n");
        let launch = Launch {
            command: vec!["only-here".into()],
            env: vec![(
                "PATH".into(),
                format!("{}:/usr/bin:/bin", dir.path().display()),
            )],
            cwd: dir.path().into(),
        };
        let (process, ..) = Process::spawn(&launch, &Care::default()).expect("started");
        process.stop().await;
    }
}
