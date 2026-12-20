//! A local server's process: started in a process group of its own with only
//! the environment it's given, its last lines of stderr kept for when it
//! fails, and stopped as a whole (spec §16.3).

use crate::McpError;
use crate::stderr::{Clear, Stderr};
use forge_core::descriptors::unshared;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// How long a stopped server has to end before it's killed.
const GRACE: Duration = Duration::from_secs(5);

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
    reader: Option<tokio::task::JoinHandle<()>>,
}

impl Process {
    /// Start `launch`, with its stdin and stdout for the protocol; what it
    /// writes to stderr is shown through `clear`.
    pub fn spawn(
        launch: &Launch,
        clear: &Clear,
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
            .map_err(|e| McpError::Start(format!("`{program}` can't be started: {e}")))?;
        let group = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .map(Pid::from_raw);
        let (Some(stdout), Some(stdin), Some(err)) =
            (child.stdout.take(), child.stdin.take(), child.stderr.take())
        else {
            return Err(McpError::Start("its pipes weren't made".into()));
        };
        let stderr = Stderr::new(clear.clone());
        let reader = tokio::spawn(stderr.clone().read(err));
        Ok((
            Self {
                child,
                group,
                stderr,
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

    /// Stop the whole group: SIGTERM, then SIGKILL if it hasn't ended
    /// within a few seconds.
    pub async fn stop(mut self) {
        // Kept until it's all killed: a stop given up midway kills the
        // group as it's dropped.
        let Some(group) = self.group else {
            return;
        };
        let _ = killpg(group, Signal::SIGTERM);
        if tokio::time::timeout(GRACE, self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.start_kill();
        }
        // Whatever else the server started goes too.
        let _ = killpg(group, Signal::SIGKILL);
        self.group = None;
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if let Some(group) = self.group {
            let _ = killpg(group, Signal::SIGKILL);
        }
    }
}
