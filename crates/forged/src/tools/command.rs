//! `run_command` (spec §8.2): a command line parsed and checked where it
//! would run, decided against the bot's rules segment by segment, then run
//! by the command runner. Deciding and running are separate, so a line the
//! rules ask about can wait for your answer before it starts.

pub mod browser;
mod deciding;
pub mod given;
mod running;

pub use deciding::{Check, check, refusing_rule, tainted_check};
pub use given::Given;
pub use running::{Context, ran, run};

use super::CommandArgs;
use super::files::FileMemory;
use crate::runner;
use crate::workspace::Workspace;
use forge_core::browser::BrowserLine;
use forge_core::command::{CommandLine, RedirectKind, hides_program, parse, sets_variable};
use forge_core::redact::Redactor;
use std::path::PathBuf;

/// A command line that can run: parsed, its folder found inside the
/// workspace and every redirect target allowed.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub line: CommandLine,
    pub cwd: PathBuf,
    /// The secrets its commands are given; none until its bot's grants are
    /// read.
    pub given: Given,
    /// The line as the bot wrote it, as you're shown it and may edit it:
    /// `line` may hold a screenshot's path as a `>` target too.
    pub shown: String,
}

/// Parse a command and check where it would run and write; with the
/// `forge browser` command it is, which forged runs itself. The error is
/// what the model is told; nothing ran. A line that can't be shown without
/// `secrets` is refused first ([`check_shown`]): what's said of it later
/// may quote a part of it.
pub fn prepare(
    args: &CommandArgs,
    ws: &Workspace,
    secrets: &Redactor,
) -> Result<(Prepared, Option<BrowserLine>), String> {
    let mut line = parse(&args.command).map_err(|e| format!("The command can't be run: {e}."))?;
    // Run, the word would be a program's name: one in a folder `NAME=…`.
    let mut programs = line.segments.iter().filter_map(|seg| seg.command().first());
    if programs.any(|word| sets_variable(word)) {
        return Err(
            "The command can't be run: no shell reads it, so nothing sets a variable before a \
             command. Write `env NAME=value command`, or `./` before a program whose path has a \
             `=`. Nothing was run."
                .into(),
        );
    }
    check_shown(&line, secrets)?;
    let shown = line.to_string();
    let browser = browser::builtin(&mut line)?;
    let cwd = match args.cwd.as_deref() {
        None | Some("" | ".") => ws.root().to_path_buf(),
        Some(dir) => match ws.open_read(dir) {
            Ok((file, real)) if file.metadata().is_ok_and(|m| m.is_dir()) => real,
            Ok(_) => return Err(format!("`{dir}` isn't a folder.")),
            Err(e) => return Err(format!("{e}.")),
        },
    };
    runner::check_line(ws, &line, &cwd).map_err(|e| format!("{e}; nothing was run."))?;
    let prepared = Prepared {
        line,
        cwd,
        given: Given::default(),
        shown,
    };
    Ok((prepared, browser))
}

/// Refuse a line that couldn't be shown as it runs: one with a secret that
/// runs across its commands, redirects or a program's name
/// ([`CommandLine::crosses_secret`]),
/// or one whose program's name would tell a part of a secret that starts
/// before it (see [`hides_program`]). Operators, redirects' signs and
/// programs are always shown, so it isn't run.
pub fn check_shown(line: &CommandLine, secrets: &Redactor) -> Result<(), String> {
    let into_program = |seg: &forge_core::command::Segment| hides_program(&seg.words, secrets);
    if line.segments.iter().any(into_program) {
        return Err(
            "The command can't be run: a secret goes on into the name of the program `env` \
             starts, which is always shown. Quote the variable's value. Nothing was run."
                .into(),
        );
    }
    if line.crosses_secret(secrets) {
        return Err(
            "The command can't be run: a secret goes on across `;`, `|`, `&&`, `||`, a \
             redirect or a program's name, which are always shown. Quote it. Nothing was run."
                .into(),
        );
    }
    Ok(())
}

/// Refuse a line that sets a variable a command of it is given as a
/// secret: Forge gives the secret, and the bot's value would be lost.
pub fn check_variables(line: &CommandLine, given: &Given) -> Result<(), String> {
    let each = line.segments.iter().zip(given.by_segment());
    for (seg, names) in each {
        let set = seg.variables().map(|(name, _)| name);
        if let Some(name) = set
            .into_iter()
            .find(|name| names.iter().any(|n| n.as_str() == *name))
        {
            return Err(format!(
                "The command can't be run: it sets `{name}`, a secret Forge gives it. Nothing \
                 was run."
            ));
        }
    }
    Ok(())
}

/// A `>` or `>>` changes a file like `write_file` does, so the same
/// stale-write check applies: an existing file must be as the bot last read
/// it. Refused before any ask.
pub fn check_redirect_writes(
    prepared: &Prepared,
    ws: &Workspace,
    memory: &FileMemory,
) -> Result<(), String> {
    let from = ws.starting_at(&prepared.cwd);
    let writes = prepared
        .line
        .segments
        .iter()
        .flat_map(|seg| &seg.redirects)
        .filter(|r| {
            matches!(
                r.kind,
                RedirectKind::Out
                    | RedirectKind::Append
                    | RedirectKind::Err
                    | RedirectKind::ErrAppend
            )
        });
    for r in writes {
        super::files::check_write(&from, memory, &r.target)
            .map_err(|why| format!("`> {}`: {why} Nothing was run.", r.target))?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::deciding::tests::rules;
    use super::*;
    use crate::tools::Outcome;
    use forge_core::permissions::Hooks;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;

    pub fn fixture() -> (tempfile::TempDir, Workspace) {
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

    /// Prepare, check and run a line the way the agent does, refusing what
    /// the rules don't allow.
    async fn go(ws: &Workspace, command: &str, cwd: Option<&str>) -> Outcome {
        let args = CommandArgs {
            command: command.into(),
            reason: None,
            cwd: cwd.map(String::from),
        };
        let prepared = match prepare(&args, ws, &Redactor::default()) {
            Ok((p, _)) => p,
            Err(why) => return Outcome::refused(why),
        };
        match check(&prepared.line, &rules()).0 {
            Check::Allow => {}
            Check::Deny(why) => return Outcome::refused(why),
            Check::Ask(asking) => return Outcome::refused(format!("ask: {}", asking.join(", "))),
        }
        let cx = Context {
            workspace: ws,
            env: vec![("PATH".into(), "/usr/bin:/bin".into())],
            sandbox: None,
            timeout: Duration::from_secs(20),
            stop: CancellationToken::new(),
            hooks: Hooks::Off,
            snapshot_prefix: "t".into(),
            secrets: Redactor::default(),
            granted: Vec::new(),
        };
        run(&prepared, cx).await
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
        let out = go(&ws, "echo hi > x.txt ; ls ; cat a ; ls -l", None).await;
        assert_eq!(
            out.text, "ask: ls, ls -l, > x.txt",
            "only what isn't allowed is asked: the redirect's write too"
        );
        let out = go(&ws, "ls && rm -rf sub", None).await;
        assert!(
            out.text.starts_with("`rm -rf sub` is never allowed"),
            "a `never` refuses the line without asking: {}",
            out.text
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
        let out = go(&ws, "ls > ../x", None).await;
        assert!(
            out.text.ends_with("nothing was run."),
            "a redirect outside is refused before any ask: {}",
            out.text
        );
        assert!(!go(&ws, "echo x", Some("../")).await.ok);
        assert!(!go(&ws, "echo x", Some("missing")).await.ok);
        std::fs::write(ws.root().join("a.txt"), "x").unwrap();
        let out = go(&ws, "echo x", Some("a.txt")).await;
        assert_eq!(out.text, "`a.txt` isn't a folder.");
        assert!(!out.ok);
        let out = go(&ws, "cat missing.txt", Some("sub")).await;
        assert!(out.text.ends_with("[exit code 1]"), "{}", out.text);
        assert!(!out.ok);
    }

    /// Before any ask, a redirect's file is the one in the folder the
    /// command runs in: refused if it may not be touched, or if it isn't as
    /// the bot last saw it, whatever the bot saw of its namesake elsewhere.
    #[test]
    fn a_redirect_is_checked_where_the_command_runs() {
        use crate::tools::files::{self, WriteArgs};
        let (dir, ws) = fixture();
        std::os::unix::fs::symlink(dir.path(), ws.root().join("away")).unwrap();
        std::os::unix::fs::symlink(dir.path(), ws.root().join("sub/away")).unwrap();
        let checked = |command: &str, cwd: Option<&str>, memory: &FileMemory| {
            let args = CommandArgs {
                command: command.into(),
                cwd: cwd.map(String::from),
                reason: None,
            };
            let (prepared, _) = prepare(&args, &ws, &Redactor::default())?;
            check_redirect_writes(&prepared, &ws, memory)
        };
        let places = [(None, "a.txt"), (Some("sub"), "sub/a.txt")];
        for (cwd, _) in places {
            for file in ["../x", "/tmp/x", "away/x", ".git/x"] {
                let told = checked(&format!("echo x > {file}"), cwd, &FileMemory::default());
                let told = told.expect_err(file);
                assert!(told.ends_with("nothing was run."), "{file}: {told}");
            }
        }
        for (n, (cwd, mine)) in places.into_iter().enumerate() {
            let (_, other) = places[1 - n];
            for path in [mine, other] {
                std::fs::write(ws.root().join(path), "was").unwrap();
            }
            // Written by the bot, so seen as it is now.
            let mut memory = FileMemory::default();
            let mut see = |path: &str| {
                let _ = std::fs::remove_file(ws.root().join(path));
                let args = WriteArgs {
                    path: path.into(),
                    content: "seen".into(),
                };
                let change = files::write(&ws, &memory, &args).change;
                memory.remember(&change.expect("written"));
                memory.clone()
            };
            let seen_other = see(other);
            let seen_both = see(mine);
            for sign in [">", ">>", "2>", "2>>"] {
                let line = format!("echo x {sign} a.txt");
                let told = checked(&line, cwd, &seen_other).expect_err(&line);
                let unread = format!("`{mine}` exists and you haven't read it");
                assert!(told.contains(&unread), "{line}: {told}");
                assert_eq!(checked(&line, cwd, &seen_both), Ok(()), "{line}");
            }
            std::fs::write(ws.root().join(mine), "changed").unwrap();
            let told = checked("echo x > a.txt", cwd, &seen_both).unwrap_err();
            let changed = format!("`{mine}` changed since you last read it");
            assert!(told.contains(&changed), "{told}");
        }
    }

    /// A line is refused when it's prepared, before any rule is asked or
    /// anything shown, if a secret runs across what's always shown of it;
    /// the same words quoted, so the secret is one word, are prepared.
    #[test]
    fn a_line_that_cant_be_shown_without_a_secret_isnt_prepared() {
        let (_dir, ws) = fixture();
        let secrets = Redactor::new([
            "abc;def12345".to_string(),
            "correct horse battery".to_string(),
        ]);
        let prepared = |command: &str| {
            let args = CommandArgs {
                command: command.into(),
                cwd: None,
                reason: None,
            };
            prepare(&args, &ws, &secrets).map(drop)
        };
        for (command, why) in [
            ("echo abc;def12345", "a secret goes on across"),
            (
                "env PASS=correct horse battery ./login",
                "a secret goes on into the name of the program",
            ),
        ] {
            let told = prepared(command).expect_err(command);
            assert!(told.contains(why), "{command}: {told}");
            assert!(told.ends_with("Nothing was run."), "{told}");
            assert!(
                !told.contains("def12345") && !told.contains("horse"),
                "{told}"
            );
        }
        for command in [
            "echo 'abc;def12345'",
            "env PASS='correct horse battery' ./login",
        ] {
            prepared(command).expect(command);
        }
    }

    /// The bot's value for a variable would be lost where Forge gives the
    /// command a secret of that name: the line is refused, by the command
    /// that's given it only.
    #[test]
    fn a_line_that_sets_a_secret_its_command_is_given_is_refused() {
        use forge_core::secret::{SecretGrantToml, SecretGrants, SecretName};
        let grants = SecretGrants::parse(&[SecretGrantToml {
            name: SecretName::new("STRIPE_TEST_KEY").unwrap(),
            commands: vec!["npm test".into()],
        }])
        .unwrap();
        let checked = |command: &str| {
            let line = parse(command).unwrap();
            check_variables(&line, &Given::new(&grants, &line))
        };
        let told = checked("env STRIPE_TEST_KEY=mine npm test").unwrap_err();
        assert!(told.contains("it sets `STRIPE_TEST_KEY`"), "{told}");
        assert!(told.ends_with("Nothing was run."), "{told}");
        assert!(!told.contains("mine"), "{told}");
        for allowed in [
            "npm test",
            "env OTHER=1 npm test",
            // Not the command that's given it.
            "env STRIPE_TEST_KEY=mine npm run lint && npm test",
        ] {
            assert_eq!(checked(allowed), Ok(()), "{allowed}");
        }
    }
}
