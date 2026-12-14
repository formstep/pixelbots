//! Stopping a command's processes as a whole (spec §8.2).
//!
//! Every command a bot runs is started in its own process group, so it and
//! whatever it started can be stopped together: SIGTERM to the group first,
//! SIGKILL if it's still there after a grace period.

use nix::sys::signal::{Signal, killpg};
use nix::unistd::{Pid, getpgrp};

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::Command;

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
    }

    #[test]
    fn stops_a_whole_group() {
        let mut child = Command::new("/bin/sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        signal_group(child.id(), Signal::SIGKILL).unwrap();
        let status = child.wait().unwrap();
        assert!(!status.success());
        // Gone now: signalling it again is fine.
        signal_group(child.id(), Signal::SIGKILL).unwrap();
    }
}
