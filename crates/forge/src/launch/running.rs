//! Ending a forged that launchd doesn't have, by its lock: held for as long
//! as it runs, with its process id in it.
//!
//! Not over its socket: a forged of another protocol refuses this forge,
//! and that's the one an upgrade has to end.

use anyhow::{Context, bail};
use forge_proto::paths;
use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use std::fs::{File, TryLockError};
use std::path::Path;
use std::time::{Duration, Instant};

/// Said while forged ends, which takes as long as its runs need to get to
/// the end of a step.
pub const STOPPING: &str =
    "stopping forged; running runs are suspended and continue when it starts";

/// How long it gets to suspend its runs and end.
const ENDS_WITHIN: Duration = Duration::from_secs(120);

/// End the forged that serves your data folder, and wait until it has:
/// whatever starts next needs its lock and its socket. Whether one ran.
pub fn end() -> anyhow::Result<bool> {
    end_holder(&paths::data_dir().join(paths::LOCK_FILE), ENDS_WITHIN)
}

fn end_holder(lock: &Path, within: Duration) -> anyhow::Result<bool> {
    let file = match File::open(lock) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e).with_context(|| format!("can't open {}", lock.display())),
    };
    if free(&file)? {
        return Ok(false);
    }
    // Held, so the process that wrote its id here is there still.
    let forged = holder(&std::fs::read_to_string(lock)?)
        .context("forged is still starting; try again in a moment")?;
    println!("{STOPPING}");
    kill(forged, Signal::SIGTERM).with_context(|| format!("can't stop forged ({forged})"))?;
    let asked = Instant::now();
    while !free(&file)? {
        if asked.elapsed() > within {
            bail!("forged is still stopping; try again in a minute");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(true)
}

/// The one process a lock file names. Never `0`, `1` or less, which stand
/// for a group of processes, for launchd and for every process you have.
fn holder(said: &str) -> Option<Pid> {
    let id = said.trim().parse().ok()?;
    (id > 1).then(|| Pid::from_raw(id))
}

/// Whether nobody holds the lock on `file`. Its process id alone wouldn't
/// say: a forged that ended keeps its id until what started it has noticed.
fn free(file: &File) -> anyhow::Result<bool> {
    match file.try_lock() {
        Ok(()) => {
            file.unlock()?;
            Ok(true)
        }
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command, Stdio};

    /// Gone with the test that started it, passed or not.
    struct Started(Child);

    impl Drop for Started {
        fn drop(&mut self) {
            // It may have ended by itself.
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// A process that holds `lock` with its id in it, as forged does, and
    /// does `on_term` when it's asked to end.
    fn holding(lock: &Path, on_term: &str) -> Started {
        let script = "import fcntl, os, signal, sys, time\n\
            f = open(sys.argv[1], 'w'); fcntl.flock(f, fcntl.LOCK_EX)\n\
            signal.signal(signal.SIGTERM, lambda *_: exec(sys.argv[2]))\n\
            f.write(str(os.getpid()) + '\\n'); f.flush()\n\
            while True: time.sleep(0.05)\n";
        let child = Command::new("/usr/bin/python3")
            .args(["-I", "-c", script])
            .arg(lock)
            .arg(on_term)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let started = Started(child.expect("python runs"));
        while std::fs::read_to_string(lock)
            .unwrap_or_default()
            .trim()
            .is_empty()
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        started
    }

    /// It ends by itself, its runs suspended, and stays a process until
    /// what started it looks: its lock is what tells.
    #[test]
    fn a_forged_is_asked_to_end_and_waited_for() {
        let dir = tempfile::tempdir().expect("a folder");
        let lock = dir.path().join(paths::LOCK_FILE);
        let ended = "time.sleep(0.3); open(sys.argv[1] + '.ended', 'w').close(); os._exit(0)";
        let _forged = holding(&lock, ended);
        assert!(end_holder(&lock, ENDS_WITHIN).expect("ended"));
        assert!(dir.path().join("forged.lock.ended").exists());
        assert!(
            !end_holder(&lock, ENDS_WITHIN).expect("looked"),
            "it's gone"
        );
    }

    #[test]
    fn a_forged_that_doesnt_end_in_time_is_said() {
        let dir = tempfile::tempdir().expect("a folder");
        let lock = dir.path().join(paths::LOCK_FILE);
        let _forged = holding(&lock, "pass");
        let why = end_holder(&lock, Duration::from_millis(100)).expect_err("it goes on");
        assert!(why.to_string().contains("still stopping"), "{why}");
    }

    /// The id a crash left is some other process's by now, or nobody's.
    #[test]
    fn an_id_left_by_a_forged_that_died_is_never_signalled() {
        let dir = tempfile::tempdir().expect("a folder");
        let lock = dir.path().join(paths::LOCK_FILE);
        assert!(!end_holder(&lock, ENDS_WITHIN).expect("no lock at all"));
        let sleeps = Command::new("sleep").arg("30").spawn();
        let mut other = Started(sleeps.expect("sleeps"));
        std::fs::write(&lock, format!("{}\n", other.0.id())).expect("left behind");
        assert!(!end_holder(&lock, ENDS_WITHIN).expect("looked"));
        assert!(other.0.try_wait().expect("looked").is_none(), "it runs");
        // Held with no id yet, nothing is signalled either.
        let held = File::create(&lock).expect("a lock");
        held.try_lock().expect("held");
        let why = end_holder(&lock, ENDS_WITHIN).expect_err("no id");
        assert!(why.to_string().contains("still starting"), "{why}");
    }

    /// Nothing is signalled here: a slip would reach every process you have.
    #[test]
    fn a_lock_names_one_process_or_none() {
        assert_eq!(holder("4821\n"), Some(Pid::from_raw(4821)));
        for none in ["", "0", "1", "-1", "-4821", "forged", "99999999999"] {
            assert_eq!(holder(none), None, "{none:?}");
        }
    }
}
