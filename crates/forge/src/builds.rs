//! Whether the forged that runs is the one this forge would start.
//!
//! A forged built again, or put in place by an upgrade, runs only once the
//! old one is restarted; until then forge talks to the old one, whose
//! version and protocol may well be the same.

use forge_proto::{DaemonStatus, ProgramFile};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Whether the forged of `status` is another build than the file `beside`
/// this forge.
///
/// It is if its own file was replaced since it started, or if it's another
/// file with other contents. One that doesn't say what it was started from
/// is older than this forge.
///
/// Reads both files where they're two, so not on an async task.
pub fn another_runs(status: &DaemonStatus, beside: &Path) -> bool {
    // With nothing to start instead, what runs is the one to have.
    let Ok(beside) = ProgramFile::at(beside) else {
        return false;
    };
    let Some(ran) = &status.program else {
        return true;
    };
    if ran.path == beside.path {
        return *ran != beside;
    }
    let now = ProgramFile::at(Path::new(&ran.path)).ok();
    now.as_ref() != Some(ran)
        || ran.bytes != beside.bytes
        || !same_contents(Path::new(&ran.path), Path::new(&beside.path)).unwrap_or(false)
}

fn same_contents(a: &Path, b: &Path) -> std::io::Result<bool> {
    let (mut a, mut b) = (
        BufReader::new(File::open(a)?),
        BufReader::new(File::open(b)?),
    );
    let (mut left, mut right) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let n = a.read(&mut left)?;
        if n == 0 {
            return Ok(b.read(&mut right)? == 0);
        }
        // The other file may end sooner, or give its bytes in other pieces.
        if b.read_exact(&mut right[..n]).is_err() || left[..n] != right[..n] {
            return Ok(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    fn status(program: Option<ProgramFile>) -> DaemonStatus {
        DaemonStatus {
            version: "0.1.0".into(),
            protocol: 16,
            pid: 1,
            started_at_ms: 0,
            data_dir: String::new(),
            socket: String::new(),
            factories: Vec::new(),
            active_runs: 0,
            program,
        }
    }

    /// A forged of `contents` in a folder named `at`, last written `ago`.
    fn forged(dir: &Path, at: &str, contents: &[u8], ago: u64) -> PathBuf {
        let path = dir.join(at).join("forged");
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        std::fs::write(&path, contents).expect("written");
        let then = SystemTime::now() - Duration::from_secs(ago);
        let file = File::options().write(true).open(&path).expect("opened");
        file.set_modified(then).expect("dated");
        path
    }

    fn started(path: &Path) -> DaemonStatus {
        status(Some(ProgramFile::at(path).expect("a file")))
    }

    #[test]
    fn the_forged_beside_forge_is_this_one_until_its_file_is_replaced() {
        let dir = tempfile::tempdir().expect("a folder");
        let beside = forged(dir.path(), "bin", b"one", 60);
        let ran = started(&beside);
        assert!(!another_runs(&ran, &beside));
        // Built again with as many bytes: only its time tells.
        forged(dir.path(), "bin", b"two", 0);
        assert!(another_runs(&ran, &beside));
    }

    #[test]
    fn a_forged_elsewhere_is_this_one_if_its_file_is_the_same() {
        let dir = tempfile::tempdir().expect("a folder");
        let long = vec![7; 200_000];
        let beside = forged(dir.path(), "target", &long, 0);
        let installed = forged(dir.path(), "installed", &long, 60);
        assert!(!another_runs(&started(&installed), &beside), "a copy");
        let mut other = long.clone();
        *other.last_mut().expect("a byte") = 8;
        let other = forged(dir.path(), "other", &other, 60);
        assert!(another_runs(&started(&other), &beside), "another build");
        let longer = forged(dir.path(), "longer", &[long.as_slice(), b"x"].concat(), 60);
        assert!(another_runs(&started(&longer), &beside));
    }

    /// What's in its place now is no word on the one that runs.
    #[test]
    fn a_forged_elsewhere_whose_file_was_replaced_or_removed_is_another() {
        let dir = tempfile::tempdir().expect("a folder");
        let installed = forged(dir.path(), "installed", b"old", 60);
        let ran = started(&installed);
        let beside = forged(dir.path(), "target", b"new", 0);
        forged(dir.path(), "installed", b"new", 0);
        assert!(another_runs(&ran, &beside));
        std::fs::remove_file(&installed).expect("removed");
        assert!(another_runs(&ran, &beside));
    }

    #[test]
    fn a_forged_that_doesnt_say_is_older_and_nothing_beside_forge_says_nothing() {
        let dir = tempfile::tempdir().expect("a folder");
        let beside = forged(dir.path(), "bin", b"one", 0);
        assert!(another_runs(&status(None), &beside));
        assert!(!another_runs(&status(None), &dir.path().join("none")));
    }
}
