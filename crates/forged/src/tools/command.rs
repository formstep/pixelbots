//! `run_command` (spec §8.2): a command line checked against the bot's
//! rules, segment by segment, then run by the command runner.

use super::{CommandArgs, Outcome};
use crate::runner::{self, Ending, Job, RunError};
use crate::workspace::Workspace;
use forge_core::command::{CommandLine, parse};
use forge_core::permissions::{CommandRule, RuleSource, Verdict, decide_command};
use std::fmt::Write as _;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Variables every command gets from your login environment, on top of the
/// ones its bot lists: enough for tools to find themselves and a home.
pub const BASE_ENV: &[&str] = &["PATH", "HOME", "USER", "LOGNAME", "LANG", "TMPDIR"];

/// What a command needs besides its arguments.
#[derive(Debug)]
pub struct Context<'a> {
    pub workspace: &'a Workspace,
    pub rules: &'a [CommandRule],
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
    pub stop: CancellationToken,
}

pub async fn run(args: &CommandArgs, cx: Context<'_>) -> Outcome {
    let line = match parse(&args.command) {
        Ok(line) => line,
        Err(e) => return Outcome::refused(format!("The command can't be run: {e}.")),
    };
    if let Some(why) = refusal(&line, cx.rules) {
        return Outcome::refused(why);
    }
    let cwd = match args.cwd.as_deref() {
        None | Some("" | ".") => cx.workspace.root().to_path_buf(),
        Some(dir) => match cx.workspace.open_read(dir) {
            Ok((file, real)) if file.metadata().is_ok_and(|m| m.is_dir()) => real,
            Ok(_) => return Outcome::refused(format!("`{dir}` isn't a folder.")),
            Err(e) => return Outcome::refused(format!("{e}.")),
        },
    };
    let finished = runner::run(Job {
        line: &line,
        workspace: cx.workspace,
        cwd,
        env: cx.env,
        timeout: cx.timeout,
        stop: cx.stop,
    })
    .await;
    let finished = match finished {
        Ok(f) => f,
        Err(RunError::Path(e)) => return Outcome::refused(format!("{e}; nothing was run.")),
        Err(RunError::Io(e)) => {
            return Outcome::refused(format!("The command can't be started: {e}."));
        }
    };
    let mut text = format!("$ {line}\n{}", super::files::shorten(&finished.output));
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
    Outcome {
        ok,
        text,
        change: None,
    }
}

/// Why the rules don't let the line run, if they don't. Every command in it
/// must be allowed; until asking arrives, `ask` refuses too.
fn refusal(line: &CommandLine, rules: &[CommandRule]) -> Option<String> {
    let decision = decide_command(line, rules);
    match decision.verdict {
        Verdict::Allow => None,
        Verdict::Deny => {
            let seg = decision
                .segments
                .iter()
                .find(|s| s.verdict == Verdict::Deny)?;
            Some(format!(
                "`{}` is never allowed for this bot (rule `{}` in {}); nothing was run.",
                seg.argv.join(" "),
                seg.rule.as_deref().unwrap_or("never"),
                seg.source.map_or("its rules", RuleSource::place)
            ))
        }
        Verdict::Ask => {
            let asked: Vec<String> = decision
                .segments
                .iter()
                .filter(|s| s.verdict == Verdict::Ask)
                .map(|s| format!("`{}`", s.argv.join(" ")))
                .collect();
            Some(format!(
                "This bot isn't allowed to run {} without permission; nothing was run.",
                asked.join(", ")
            ))
        }
    }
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
    use super::*;
    use forge_core::permissions::Mode;

    fn rules() -> Vec<CommandRule> {
        [
            ("echo …", Mode::Always),
            ("cat …", Mode::Always),
            ("rm …", Mode::Never),
        ]
        .iter()
        .map(|(r, m)| CommandRule::parse(r, *m, RuleSource::Bot).unwrap())
        .collect()
    }

    fn fixture() -> (tempfile::TempDir, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(dir.path().join("factory")).unwrap();
        std::fs::create_dir_all(dir.path().join("forge-data")).unwrap();
        let ws = Workspace::new(
            &root,
            &dir.path().join("factory"),
            &dir.path().join("forge-data"),
        )
        .unwrap();
        (dir, ws)
    }

    async fn go(ws: &Workspace, command: &str, cwd: Option<&str>) -> Outcome {
        let rules = rules();
        run(
            &CommandArgs {
                command: command.into(),
                reason: None,
                cwd: cwd.map(String::from),
            },
            Context {
                workspace: ws,
                rules: &rules,
                env: vec![("PATH".into(), "/usr/bin:/bin".into())],
                timeout: Duration::from_secs(20),
                stop: CancellationToken::new(),
            },
        )
        .await
    }

    #[tokio::test]
    async fn every_command_in_a_line_must_be_allowed() {
        let (_dir, ws) = fixture();
        let out = go(&ws, "echo hi", None).await;
        assert!(out.ok);
        assert_eq!(out.text, "$ echo hi\nhi\n[exit code 0]");

        let out = go(&ws, "echo hi && rm -rf sub", None).await;
        assert!(!out.ok);
        assert_eq!(
            out.text,
            "`rm -rf sub` is never allowed for this bot (rule `rm …` in the bot's bot.toml); \
             nothing was run."
        );
        let out = go(&ws, "echo hi > x.txt ; ls", None).await;
        assert_eq!(
            out.text,
            "This bot isn't allowed to run `ls` without permission; nothing was run."
        );
        assert!(!ws.root().join("x.txt").exists());
        assert!(ws.root().join("sub").exists());
    }

    #[tokio::test]
    async fn refused_lines_and_folders_run_nothing() {
        let (_dir, ws) = fixture();
        let out = go(&ws, "echo $HOME", None).await;
        assert!(
            out.text.starts_with("The command can't be run:"),
            "{}",
            out.text
        );
        let out = go(&ws, "echo x > ../x", None).await;
        assert!(out.text.ends_with("nothing was run."), "{}", out.text);
        assert!(!go(&ws, "echo x", Some("../")).await.ok);
        assert!(!go(&ws, "echo x", Some("missing")).await.ok);
        let out = go(&ws, "cat missing.txt", Some("sub")).await;
        assert!(out.text.ends_with("[exit code 1]"), "{}", out.text);
        assert!(!out.ok);
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(humanize(Duration::from_secs(600)), "10m");
        assert_eq!(humanize(Duration::from_secs(90)), "90s");
        assert_eq!(humanize(Duration::from_millis(300)), "300ms");
    }
}
