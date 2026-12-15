//! Your `!` shell (spec §6.5).
//!
//! The TUI steps aside and your command runs on your own terminal, as you,
//! in the project folder, through your login shell. `script(1)` gives it a
//! real terminal and keeps a copy of what it printed, which the TUI then
//! records in the channel as plain text.

use forge::text::screen_text;
use std::fs::File;
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

/// The most of a command's output sent to forged: its start and its end.
/// forged keeps less; this only bounds what travels.
const SENT_HEAD: u64 = 128 * 1024;
const SENT_TAIL: u64 = 64 * 1024;

/// What a command printed, and how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub output: String,
    /// `None` if it didn't exit on its own (a signal).
    pub exit_code: Option<i32>,
}

/// Run `command` on your terminal while the TUI is set aside, then wait for
/// ⏎ so you can read what it printed.
pub fn on_your_terminal(command: &str, cwd: &Path) -> io::Result<Ran> {
    let mut out = io::stdout();
    writeln!(out, "{}$ {command}", cwd.display())?;
    out.flush()?;
    let ran = run(command, cwd, true);
    let ending = match &ran {
        Ok(Ran {
            exit_code: Some(code),
            ..
        }) => format!("[exit code {code}]"),
        Ok(_) => "[stopped by a signal]".to_string(),
        Err(e) => format!("[couldn't run it: {e}]"),
    };
    write!(out, "\n{ending} ⏎ back to forge ")?;
    out.flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    ran
}

/// Run `command` through your shell under `script`, keeping what it printed.
/// Off `terminal`, nothing is read from or shown on yours.
pub fn run(command: &str, cwd: &Path, terminal: bool) -> io::Result<Ran> {
    let io = || {
        if terminal {
            Stdio::inherit()
        } else {
            Stdio::null()
        }
    };
    let log = Transcript::new()?;
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    let status = script(&log.path, &shell, command)
        .current_dir(cwd)
        .stdin(io())
        .stdout(io())
        .stderr(io())
        .status()?;
    Ok(Ran {
        output: screen_text(&log.read()?),
        exit_code: status.code(),
    })
}

/// `script` writing to `log`, running `shell -c command`. It returns the
/// command's exit code.
#[cfg(target_os = "macos")]
fn script(log: &Path, shell: &std::ffi::OsStr, command: &str) -> Command {
    let mut c = Command::new("/usr/bin/script");
    c.arg("-q").arg(log).arg(shell).arg("-c").arg(command);
    c
}

/// `script` writing to `log`, running `shell -c command`. It returns the
/// command's exit code.
#[cfg(not(target_os = "macos"))]
fn script(log: &Path, shell: &std::ffi::OsStr, command: &str) -> Command {
    let mut c = Command::new("script");
    // util-linux runs `-c` through $SHELL itself.
    c.env("SHELL", shell)
        .args(["-q", "-e", "-c", command])
        .arg(log);
    c
}

/// A file only this run of the TUI writes, removed when dropped.
struct Transcript {
    path: PathBuf,
}

impl Transcript {
    fn new() -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("forge-shell-{}-{n}.log", std::process::id()));
        // Made here, so nobody else's file is written to or read.
        File::options().write(true).create_new(true).open(&path)?;
        Ok(Self { path })
    }

    /// Its start and its end, if it's long.
    fn read(&self) -> io::Result<String> {
        let mut file = File::open(&self.path)?;
        let len = file.metadata()?.len();
        let mut bytes = Vec::new();
        if len <= SENT_HEAD + SENT_TAIL {
            file.read_to_end(&mut bytes)?;
            return Ok(String::from_utf8_lossy(&bytes).into_owned());
        }
        Read::by_ref(&mut file)
            .take(SENT_HEAD)
            .read_to_end(&mut bytes)?;
        let mut tail = Vec::new();
        file.seek(SeekFrom::End(-i64::try_from(SENT_TAIL).unwrap_or(i64::MAX)))?;
        file.read_to_end(&mut tail)?;
        Ok(format!(
            "{}\n[… {} bytes not kept …]\n{}",
            String::from_utf8_lossy(&bytes),
            len - SENT_HEAD - SENT_TAIL,
            String::from_utf8_lossy(&tail)
        ))
    }
}

impl Drop for Transcript {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quietly(command: &str, cwd: &Path) -> Ran {
        run(command, cwd, false).expect("script runs")
    }

    #[test]
    fn a_command_runs_in_the_folder_on_a_terminal() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("here.txt"), "").unwrap();
        let ran = quietly("ls; test -t 1 && echo terminal; exit 3", dir.path());
        assert_eq!(ran.exit_code, Some(3));
        let lines: Vec<&str> = ran.output.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines, ["here.txt", "terminal"], "{:?}", ran.output);
    }

    #[test]
    fn colors_and_progress_come_out_plain() {
        let dir = tempfile::tempdir().unwrap();
        let ran = quietly(r"printf '\033[31mred\033[0m\n10%%\r100%%\n'", dir.path());
        assert_eq!(ran.exit_code, Some(0));
        assert!(ran.output.contains("red\n100%"), "{:?}", ran.output);
    }

    #[test]
    fn long_output_keeps_its_ends() {
        let dir = tempfile::tempdir().unwrap();
        let ran = quietly("seq 1 100000", dir.path());
        assert!(ran.output.contains("bytes not kept"), "cut in the middle");
        assert!(ran.output.trim_end().ends_with("100000"));
        assert!(ran.output.len() < 200 * 1024);
    }
}
