//! Running a line the rules allowed, and what the bot is told of it.

use super::{Prepared, given};
use crate::platform::sandbox::{Sandbox, walled};
use crate::runner::{self, Ending, Job, RunError};
use crate::tools::{Outcome, files};
use crate::workspace::Workspace;
use forge_core::permissions::Hooks;
use forge_core::redact::Redactor;
use std::fmt::Write as _;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// What a command needs besides its line.
#[derive(Debug)]
pub struct Context<'a> {
    pub workspace: &'a Workspace,
    pub env: Vec<(String, String)>,
    /// What its commands run in, if they do (spec §8.6).
    pub sandbox: Option<Sandbox>,
    pub timeout: Duration,
    pub stop: CancellationToken,
    /// Whether git hooks may run (`git.hooks = "always"`).
    pub hooks: Hooks,
    /// Names of snapshots saved around git commands start so.
    pub snapshot_prefix: String,
    /// Removed from the whole output before it's shortened (spec §16.2).
    pub secrets: Redactor,
    /// The secrets each command is given, read from the store; already in
    /// `secrets`.
    pub granted: given::Values,
}

/// Run a prepared line the rules allowed, and say how it went.
pub async fn run(prepared: &Prepared, cx: Context<'_>) -> Outcome {
    match ran(prepared, cx).await {
        Ok(ran) => ran.outcome,
        Err(refused) => refused,
    }
}

/// A line that ran: how its last command ended, and what the model is
/// told of it.
#[derive(Debug)]
pub struct Ran {
    pub ending: Ending,
    /// What of that the line's commands printed.
    pub printed: String,
    pub outcome: Outcome,
}

/// Run a prepared line the rules allowed: how it ended, or, if it
/// couldn't start, what the model is told.
pub async fn ran(prepared: &Prepared, cx: Context<'_>) -> Result<Ran, Outcome> {
    let cx_secrets = cx.secrets;
    // What was planted since the last command goes before forged's git
    // reads the folder's config, as `safe_env` does.
    let plants = cx.sandbox.as_ref().map(Sandbox::plants);
    let moved = match runner::take_out(plants.as_ref()).await {
        Some(Err(told)) => return Err(Outcome::refused(told)),
        Some(Ok(said)) => said,
        None => String::new(),
    };
    // Git's settings are forced for every command: any of them may run git.
    // Read where Forge's git reads: for a sandboxed bot, the run's own
    // repository, never one its command planted where it runs (spec §8.6).
    let at = match cx.sandbox {
        Some(_) => cx.workspace.root(),
        None => prepared.cwd.as_path(),
    };
    // Forge's git there runs walled, the settings it reads too (ADR 11).
    let wall = cx.sandbox.as_ref().map(Sandbox::git_wall);
    let base: Vec<(String, String)> = cx.env.iter().cloned().chain(wall).collect();
    let configs = crate::git::Configs::read(at, &base).await;
    let git_env = configs.env(Hooks::Off);
    let env = configs.env(cx.hooks);
    let env = env.into_iter().filter(|(k, _)| k != walled::MARK).collect();
    let finished = runner::run(Job {
        line: &prepared.line,
        workspace: cx.workspace,
        cwd: prepared.cwd.clone(),
        env,
        git_env,
        sandbox: cx.sandbox.as_ref(),
        timeout: cx.timeout,
        stop: cx.stop,
        snapshot_prefix: cx.snapshot_prefix,
        secrets: &cx_secrets,
        granted: cx.granted,
    })
    .await;
    let finished = match finished {
        Ok(f) => f,
        Err(RunError::Path(e)) => return Err(Outcome::refused(format!("{e}; nothing was run."))),
        Err(RunError::Planted(said)) => return Err(Outcome::refused(said.trim_end().to_string())),
        Err(RunError::Io(e)) => {
            return Err(Outcome::refused(format!(
                "The command can't be started: {e}."
            )));
        }
        Err(crosses @ RunError::Crosses) => {
            return Err(Outcome::refused(format!(
                "The command can't be run: {crosses}. Nothing was run."
            )));
        }
    };
    let printed = files::read::shorten(&cx_secrets.redact(&finished.output));
    let mut text = format!("{moved}$ {}\n{printed}", prepared.line.shown(&cx_secrets));
    if !text.ends_with('\n') {
        text.push('\n');
    }
    let ok = finished.ending == Ending::Exited(0);
    let _ = match finished.ending {
        Ending::Exited(code) => write!(text, "[exit code {code}]"),
        Ending::Signalled(signal) => write!(text, "[killed by signal {signal}]"),
        Ending::TimedOut(limit) => {
            write!(text, "[stopped: it ran longer than {}]", humanize(limit))
        }
        Ending::Stopped => write!(text, "[stopped: the run was stopped]"),
    };
    if !ok && cx.sandbox.is_some() && finished.output.contains("Operation not permitted") {
        text.push_str(
            "\n[it ran in a sandbox: it can write only in your folder, outside `.git`'s hooks and \
             settings, and in $TMPDIR]",
        );
    }
    Ok(Ran {
        printed,
        ending: finished.ending,
        outcome: Outcome {
            ok,
            text,
            snapshots: finished.snapshots,
            moves: finished.moves,
            ..Outcome::default()
        },
    })
}

fn humanize(d: Duration) -> String {
    let secs = d.as_secs();
    if secs >= 60 && secs.is_multiple_of(60) {
        format!("{}m", secs / 60)
    } else if secs > 0 {
        format!("{secs}s")
    } else {
        format!("{}ms", d.as_millis())
    }
}
#[cfg(test)]
mod tests {
    use super::super::prepare;
    use super::super::tests::fixture;
    use super::*;
    use crate::tools::CommandArgs;

    /// What a process left running planted where the next command runs is
    /// moved out before forged's git reads the settings there, as it does
    /// for every command; and once something can't be, nothing runs.
    #[tokio::test]
    async fn whats_planted_goes_before_forgeds_git_reads_the_folder() {
        use crate::platform::sandbox::Folders;
        let sh = |line: &str, at: &std::path::Path| {
            let ran = std::process::Command::new("/bin/sh")
                .args(["-c", line])
                .current_dir(at)
                .status()
                .expect("sh");
            assert!(ran.success(), "{line}");
        };
        let (dir, ws) = fixture();
        let home = dir.path().canonicalize().unwrap();
        let root = home.join("p");
        sh("git init -q", &root);
        let forge = home.join("forge-data");
        let Ok(sandbox) = Sandbox::new(&Folders {
            work: &root,
            yours: &[],
            forge: &forge,
            made: false,
        }) else {
            return;
        };
        let plants = sandbox.plants();
        let sandbox = sandbox.keeping(plants);
        let made = tempfile::tempdir().unwrap();
        sh(
            "git init -q r && git -C r config filter.planted.clean cat",
            made.path(),
        );
        std::fs::rename(root.join("sub"), made.path().join("old")).unwrap();
        std::fs::rename(made.path().join("r"), root.join("sub")).unwrap();

        let args = CommandArgs {
            command: "printenv | grep -c planted || true".into(),
            reason: None,
            cwd: Some("sub".into()),
        };
        let (prepared, _) = prepare(&args, &ws, &Redactor::default()).expect("prepared");
        let cx = || Context {
            workspace: &ws,
            env: vec![("PATH".into(), "/usr/bin:/bin".into())],
            sandbox: Some(sandbox.clone()),
            timeout: Duration::from_secs(20),
            stop: CancellationToken::new(),
            hooks: Hooks::Off,
            snapshot_prefix: "t".into(),
            secrets: Redactor::default(),
            granted: Vec::new(),
        };
        let out = run(&prepared, cx()).await;
        assert!(
            out.text.starts_with("forge: moved `sub/.git`"),
            "{}",
            out.text
        );
        assert!(
            out.text.contains("\n0\n"),
            "the run's own settings: {}",
            out.text
        );

        let made = tempfile::tempdir().unwrap();
        sh("mkdir -p n/.git", made.path());
        std::fs::rename(made.path().join("n"), root.join("n")).unwrap();
        sh("chmod 0 n", &root);
        let out = run(&prepared, cx()).await;
        sh("chmod 755 n", &root);
        assert!(!out.ok);
        assert!(
            out.text.starts_with("forge: couldn't read `n`"),
            "{}",
            out.text
        );
        assert!(
            !out.text.contains("$ printenv"),
            "nothing ran: {}",
            out.text
        );
    }

    /// A bot allowed hooks runs them with its own git; Forge's git, saving
    /// a snapshot around it, runs none.
    #[tokio::test]
    async fn forgeds_own_git_runs_no_hook() {
        let (_dir, ws) = fixture();
        let root = ws.root().to_path_buf();
        let sh = |line: &str| {
            let ran = std::process::Command::new("/bin/sh")
                .args(["-c", line])
                .current_dir(&root)
                .status()
                .expect("sh");
            assert!(ran.success(), "{line}");
        };
        sh(
            "git init -q && git -c user.name=t -c user.email=t@t commit -q --allow-empty -m x \
            && git branch side",
        );
        let hook = root.join(".git/hooks/reference-transaction");
        std::fs::write(
            &hook,
            format!(
                "#!/bin/sh\nwhile read o n r; do echo \"$r\" >> {}; done\n",
                root.join("hooked").display()
            ),
        )
        .unwrap();
        sh("chmod +x .git/hooks/reference-transaction");
        let args = CommandArgs {
            command: "git branch -D side".into(),
            reason: None,
            cwd: None,
        };
        let (prepared, _) = prepare(&args, &ws, &Redactor::default()).expect("prepared");
        let cx = Context {
            workspace: &ws,
            env: vec![("PATH".into(), "/usr/bin:/bin".into())],
            sandbox: None,
            timeout: Duration::from_secs(20),
            stop: CancellationToken::new(),
            hooks: Hooks::Run,
            snapshot_prefix: "t".into(),
            secrets: Redactor::default(),
            granted: Vec::new(),
        };
        let out = run(&prepared, cx).await;
        assert!(out.ok, "{}", out.text);
        assert_eq!(out.snapshots.len(), 1, "{}", out.text);
        let hooked = std::fs::read_to_string(root.join("hooked")).unwrap();
        assert!(hooked.contains("refs/heads/side"), "the bot's: {hooked}");
        assert!(!hooked.contains("refs/forge/"), "Forge's: {hooked}");
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(humanize(Duration::from_secs(600)), "10m");
        assert_eq!(humanize(Duration::from_secs(90)), "90s");
        assert_eq!(humanize(Duration::from_millis(300)), "300ms");
    }
}
