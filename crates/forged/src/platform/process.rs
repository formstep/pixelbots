//! Starting a program, and stopping a command's processes as a whole (spec
//! §8.2).
//!
//! Every program forged starts is started here or under the same lock
//! (`forge_core::descriptors`), so that it inherits nothing of forged's.
//!
//! Every command a bot runs is started in its own process group, so it and
//! whatever it started can be stopped together: SIGTERM to the group first,
//! SIGKILL if it's still there after a grace period.

use forge_core::descriptors::unshared;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::{Pid, getpgrp};
use std::io;
use std::process::{Output, Stdio};
use tokio::process::{Child, Command};

/// Start `cmd`.
pub fn spawn(cmd: &mut Command) -> io::Result<Child> {
    unshared(|| cmd.spawn())
}

/// Start `cmd` and wait for its end; what it wrote to stdout and stderr.
pub async fn output(cmd: &mut Command) -> io::Result<Output> {
    let child = spawn(cmd.stdout(Stdio::piped()).stderr(Stdio::piped()))?;
    child.wait_with_output().await
}

/// [`output`] where nothing is async: it blocks until `cmd`, which is given
/// no stdin, ends.
pub fn output_blocking(cmd: &mut std::process::Command) -> io::Result<Output> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    unshared(|| cmd.spawn())?.wait_with_output()
}

/// Why a group can't be signalled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GroupError {
    /// 0 means "my own group" and 1 is launchd/init; never either.
    #[error("process group {0} isn't a command's group")]
    NotACommand(u32),
    /// forged's own group: signalling it would stop forged itself.
    #[error("process group {0} is forged's own")]
    Own(u32),
}

/// Send `signal` to every process in the group `pgid`. A group that has
/// already exited is fine.
pub fn signal_group(pgid: u32, signal: Signal) -> Result<(), GroupError> {
    let raw = i32::try_from(pgid).map_err(|_too_big| GroupError::NotACommand(pgid))?;
    if raw <= 1 {
        return Err(GroupError::NotACommand(pgid));
    }
    let group = Pid::from_raw(raw);
    if group == getpgrp() {
        return Err(GroupError::Own(pgid));
    }
    // ESRCH: everyone in it has exited already.
    let _ = killpg(group, signal);
    Ok(())
}

/// Whether a process still runs in the group of a command forged started;
/// one that has ended and waits to be reaped doesn't.
pub fn group_runs(pgid: u32) -> bool {
    let raw = i32::try_from(pgid).unwrap_or_default();
    raw > 1 && killpg(Pid::from_raw(raw), None).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;

    #[test]
    fn refuses_groups_that_arent_a_commands() {
        assert_eq!(
            signal_group(0, Signal::SIGTERM),
            Err(GroupError::NotACommand(0))
        );
        assert_eq!(
            signal_group(1, Signal::SIGTERM),
            Err(GroupError::NotACommand(1))
        );
        assert_eq!(
            signal_group(u32::MAX, Signal::SIGTERM),
            Err(GroupError::NotACommand(u32::MAX))
        );
        let own = u32::try_from(getpgrp().as_raw()).unwrap();
        assert_eq!(
            signal_group(own, Signal::SIGTERM),
            Err(GroupError::Own(own))
        );
        for none in [0, 1, u32::MAX] {
            assert!(!group_runs(none), "{none}");
        }
    }

    #[test]
    fn stops_a_whole_group() {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        assert!(group_runs(child.id()));
        signal_group(child.id(), Signal::SIGKILL).unwrap();
        let status = child.wait().unwrap();
        assert!(!status.success());
        assert!(!group_runs(child.id()));
        // Gone now: signalling it again is fine.
        signal_group(child.id(), Signal::SIGKILL).unwrap();
    }
}
