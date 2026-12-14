//! Your login environment, captured once (spec §8.2).
//!
//! Under launchd forged starts with almost no environment. Commands bots run
//! get the variables their bot lists, taken from the environment a login
//! shell of yours sets up: the same `PATH` your terminal has.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long a login shell may take to start before forged gives up on it.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(10);

/// Variables by name.
pub type Env = BTreeMap<String, String>;

/// Start `shell` as a login shell and read the environment it sets up.
/// Falls back to forged's own environment if that fails.
pub fn capture(shell: &Path) -> Env {
    match run_env(shell, &["-l", "-c", "/usr/bin/env -0"]) {
        Ok(env) if env.contains_key("PATH") => env,
        Ok(_) => {
            tracing::warn!(shell = %shell.display(), "the login shell set no PATH; using forged's environment");
            std::env::vars().collect()
        }
        Err(e) => {
            tracing::warn!(shell = %shell.display(), error = %e, "can't read the login environment; using forged's");
            std::env::vars().collect()
        }
    }
}

/// The login shell: `$SHELL`, else zsh (the macOS default).
pub fn default_shell() -> std::path::PathBuf {
    std::env::var_os("SHELL").map_or_else(|| "/bin/zsh".into(), Into::into)
}

/// Run a program that prints `NAME=value` pairs separated by NUL bytes.
fn run_env(program: &Path, args: &[&str]) -> io::Result<Env> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let started = Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            break;
        }
        if started.elapsed() > CAPTURE_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the login shell didn't finish starting",
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output()?;
    Ok(parse(&output.stdout))
}

/// `NAME=value` pairs separated by NUL bytes.
fn parse(raw: &[u8]) -> Env {
    raw.split(|b| *b == 0)
        .filter_map(|pair| {
            let pair = std::str::from_utf8(pair).ok()?;
            let (name, value) = pair.split_once('=')?;
            (!name.is_empty()).then(|| (name.to_string(), value.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nul_separated_pairs() {
        let env = parse(b"PATH=/usr/bin:/bin\0EMPTY=\0MULTI=a\nb=c\0=bad\0junk\0");
        assert_eq!(env.len(), 3);
        assert_eq!(env["PATH"], "/usr/bin:/bin");
        assert_eq!(env["EMPTY"], "");
        assert_eq!(env["MULTI"], "a\nb=c");
    }

    #[test]
    fn reads_what_a_program_prints() {
        let env = run_env(
            Path::new("/usr/bin/env"),
            &["-i", "A=1", "/usr/bin/env", "-0"],
        )
        .unwrap();
        assert_eq!(env, Env::from([("A".to_string(), "1".to_string())]));
    }
}
