//! Your login environment, captured once (spec §8.2).
//!
//! Under launchd forged starts with almost no environment. Commands bots run
//! get the variables their bot lists, taken from the environment a login
//! shell of yours sets up: the same `PATH` your terminal has.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

/// How long a login shell may take to start before forged gives up on it.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(10);

/// Variables by name.
pub type Env = BTreeMap<String, String>;

/// Variables every command and every git call of Forge's gets from your
/// login environment: enough for tools to find themselves and a home.
pub const BASE: &[&str] = &["PATH", "HOME", "USER", "LOGNAME", "LANG", "TMPDIR"];

/// The environment for a command: the [`BASE`] variables and the ones in
/// `listed`, taken from your login environment. Nothing else, and never a
/// credential, whatever is listed (spec §16.2; loading a bot refuses one).
pub fn for_command(login: &Env, listed: &[String]) -> Vec<(String, String)> {
    login
        .iter()
        .filter(|(name, _)| {
            BASE.contains(&name.as_str())
                || (listed.contains(name) && !forge_core::config::is_credential_name(name))
        })
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// Start `shell` as a login shell and read the environment it sets up.
/// Falls back to forged's own environment if that fails.
pub async fn capture(shell: &Path) -> Env {
    match run_env(shell, &["-l", "-c", "/usr/bin/env -0"]).await {
        Ok(env) if env.contains_key("PATH") => env,
        Ok(_) => {
            tracing::warn!(shell = %shell.display(), "the login shell set no PATH; using forged's environment");
            own_env()
        }
        Err(e) => {
            tracing::warn!(shell = %shell.display(), error = %e, "can't read the login environment; using forged's");
            own_env()
        }
    }
}

/// forged's own environment, without the variables that aren't UTF-8
/// (`std::env::vars` would panic on one).
pub fn own_env() -> Env {
    std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .collect()
}

/// The login shell: `$SHELL`, else zsh (the macOS default).
pub fn default_shell() -> std::path::PathBuf {
    std::env::var_os("SHELL").map_or_else(|| "/bin/zsh".into(), Into::into)
}

/// Run a program that prints `NAME=value` pairs separated by NUL bytes,
/// reading its output while it runs (an environment can be bigger than a
/// pipe holds).
async fn run_env(program: &Path, args: &[&str]) -> io::Result<Env> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(CAPTURE_TIMEOUT, output)
        .await
        .map_err(|_slow| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "the login shell didn't finish starting",
            )
        })??;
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

    #[tokio::test]
    async fn reads_what_a_program_prints_however_much() {
        let env = run_env(
            Path::new("/usr/bin/env"),
            &["-i", "A=1", "/usr/bin/env", "-0"],
        )
        .await
        .unwrap();
        assert_eq!(env, Env::from([("A".to_string(), "1".to_string())]));

        // More than a pipe holds before anyone reads it.
        let big = format!("BIG={}", "x".repeat(200 * 1024));
        let env = run_env(
            Path::new("/usr/bin/env"),
            &["-i", &big, "/usr/bin/env", "-0"],
        )
        .await
        .unwrap();
        assert_eq!(env["BIG"].len(), 200 * 1024);
    }

    #[test]
    fn a_command_gets_the_base_and_what_its_bot_lists() {
        let login = Env::from([
            ("PATH".to_string(), "/bin".to_string()),
            ("CARGO_HOME".to_string(), "/c".to_string()),
            ("XAI_API_KEY".to_string(), "key".to_string()),
        ]);
        let names = |env: Vec<(String, String)>| -> Vec<String> {
            env.into_iter().map(|(n, _)| n).collect()
        };
        assert_eq!(names(for_command(&login, &[])), ["PATH"]);
        assert_eq!(
            names(for_command(&login, &["CARGO_HOME".to_string()])),
            ["CARGO_HOME", "PATH"]
        );
        assert_eq!(
            names(for_command(&login, &["XAI_API_KEY".to_string()])),
            ["PATH"],
            "a credential is never passed, even listed"
        );
    }
}
