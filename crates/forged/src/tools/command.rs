//! `run_command` (spec §8.2): a command line parsed and checked where it
//! would run, decided against the bot's rules segment by segment, then run
//! by the command runner. Deciding and running are separate, so a line the
//! rules ask about can wait for your answer before it starts.

pub mod browser;
pub mod given;

pub use given::Given;

use super::files::FileMemory;
use super::{CommandArgs, Outcome};
use crate::platform::sandbox::{Sandbox, walled};
use crate::runner::{self, Ending, Job, RunError};
use crate::workspace::Workspace;
use forge_core::browser::{BrowserLine, Sites};
use forge_core::command::{CommandLine, RedirectKind, hides_program, parse, sets_variable};
use forge_core::permissions::{
    CommandDecision, Hooks, RedirectDecision, RuleSet, RuleSource, Verdict,
};
use forge_core::redact::Redactor;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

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

/// What the rules say about a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    Allow,
    /// Never allowed; the text says which rule.
    Deny(String),
    /// Some commands in it need your answer; each as Forge shows it.
    Ask(Vec<String>),
}

/// Decide a line: every command in it must be allowed, and one `never`
/// refuses the whole line without asking.
pub fn check(line: &CommandLine, rules: &RuleSet) -> (Check, CommandDecision) {
    let decision = rules.decide_command(line);
    let check = match decision.verdict {
        Verdict::Allow => Check::Allow,
        Verdict::Deny => Check::Deny(format!("{}; nothing was run.", refusal(&decision))),
        Verdict::Ask => Check::Ask(
            decision
                .segments
                .iter()
                .filter(|s| s.verdict == Verdict::Ask)
                .map(|s| s.words.join(" "))
                .chain(
                    decision
                        .redirects
                        .iter()
                        .filter(|r| r.verdict == Verdict::Ask)
                        .map(RedirectDecision::shown),
                )
                .collect(),
        ),
    };
    (check, decision)
}

/// The commands in `line` that may send something outside your Mac: git
/// commands that talk to another repository, the only ones Forge can tell
/// (spec §16.1).
pub fn sends_outside(line: &CommandLine) -> Vec<String> {
    line.segments
        .iter()
        .filter(|s| {
            forge_core::git::is_git(s.command())
                && forge_core::git::classify(s.command()).is_ok_and(|c| c.reaches_out)
        })
        .map(|s| s.words.join(" "))
        .collect()
}

/// A tainted run's check of `line` (spec §16.1), the `browser` command if
/// it's one: it can't send anything outside, give a command a secret, or
/// open a page outside this Mac, without asking, whatever its rules allow,
/// except in your Chrome on one of the `sites` you switched on (ADR 43).
/// A `never` still refuses.
pub fn tainted_check(
    check: Check,
    line: &CommandLine,
    given: &Given,
    browser: Option<(&BrowserLine, &Sites)>,
) -> Check {
    let mut outside = sends_outside(line);
    outside.extend(browser.and_then(|(asked, sites)| browser::opens_outside(asked, sites, line)));
    for command in given.commands(line) {
        if !outside.contains(&command) {
            outside.push(command);
        }
    }
    match check {
        Check::Deny(_) => check,
        Check::Allow if outside.is_empty() => Check::Allow,
        Check::Allow => Check::Ask(outside),
        Check::Ask(mut asking) => {
            for command in outside {
                if !asking.contains(&command) {
                    asking.push(command);
                }
            }
            Check::Ask(asking)
        }
    }
}

/// Which rule refuses a line, and where it's set, without a word of the
/// line: for you, to whom the line is shown only as [`CommandLine::shown`]
/// has it.
pub fn refusing_rule(decision: &CommandDecision) -> String {
    let redirect = decision
        .redirects
        .iter()
        .find(|r| r.verdict == Verdict::Deny);
    if let Some(r) = redirect {
        return format!(
            "this bot may never {} files (set in {})",
            r.op,
            r.source.map_or("its rules", RuleSource::place)
        );
    }
    let seg = decision
        .segments
        .iter()
        .find(|s| s.verdict == Verdict::Deny);
    match seg {
        Some(seg) if seg.refused.is_none() => format!(
            "rule `{}` in {} never allows it",
            seg.rule.as_deref().unwrap_or("never"),
            seg.source.map_or("its rules", RuleSource::place)
        ),
        _ => "this bot's rules never allow it".into(),
    }
}

/// Why a refused line is refused, for the bot that wrote it: which command
/// and which rule.
pub fn refusal(decision: &CommandDecision) -> String {
    let redirect = decision
        .redirects
        .iter()
        .find(|r| r.verdict == Verdict::Deny);
    if let Some(r) = redirect {
        return format!(
            "`{}` {}s a file, and this bot may never {} files (set in {})",
            r.shown(),
            r.op,
            r.op,
            r.source.map_or("its rules", RuleSource::place)
        );
    }
    let seg = decision
        .segments
        .iter()
        .find(|s| s.verdict == Verdict::Deny);
    seg.map_or_else(
        || "This command is never allowed for this bot".into(),
        |seg| match &seg.refused {
            Some(why) => why.clone(),
            None => format!(
                "`{}` is never allowed for this bot (rule `{}` in {})",
                seg.words.join(" "),
                seg.rule.as_deref().unwrap_or("never"),
                seg.source.map_or("its rules", RuleSource::place)
            ),
        },
    )
}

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
    let printed = super::files::read::shorten(&cx_secrets.redact(&finished.output));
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
            change: None,
            snapshots: finished.snapshots,
            moves: finished.moves,
            write: None,
            taints: Vec::new(),
            image: None,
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
    use super::*;
    use forge_core::permissions::{CommandRule, Mode};

    fn rules() -> RuleSet {
        RuleSet {
            commands: [
                ("echo …", Mode::Always),
                ("cat …", Mode::Always),
                ("rm …", Mode::Never),
                ("git …", Mode::Always),
                ("cargo test …", Mode::Always),
            ]
            .iter()
            .map(|(r, m)| CommandRule::parse(r, *m, RuleSource::Bot).unwrap())
            .collect(),
            ..RuleSet::default()
        }
    }

    /// You're told which rule refuses a line, not its words: one of them
    /// may be a part of a secret, which only the line as it's shown hides.
    #[test]
    fn the_rule_refusing_a_line_is_told_without_its_words() {
        let rules = rules();
        for (line, said) in [
            (
                "rm abcde fgh12",
                "rule `rm …` in the bot's bot.toml never allows it",
            ),
            ("echo abcde fgh12 > /x", "this bot's rules never allow it"),
        ] {
            let (_, decision) = check(&parse(line).unwrap(), &rules);
            let told = refusing_rule(&decision);
            assert!(!told.contains("abcde") && !told.contains("fgh12"), "{told}");
            assert_eq!(told, said, "{line}");
        }
        // A redirect a `never` refuses names the rule, not the file.
        let mut rules = rules;
        rules.files.push(forge_core::permissions::FileRule {
            op: forge_core::run::FileOp::Write,
            mode: Mode::Never,
            source: RuleSource::Bot,
        });
        let (_, decision) = check(&parse("echo hi > abcde-fgh12.txt").unwrap(), &rules);
        assert_eq!(
            refusing_rule(&decision),
            "this bot may never write files (set in the bot's bot.toml)"
        );
    }

    #[test]
    fn a_tainted_run_asks_before_a_push_whatever_its_rules_say() {
        let mut rules = rules();
        rules
            .commands
            .push(CommandRule::parse("curl …", Mode::Ask, RuleSource::Bot).unwrap());
        let tainted = |cmd: &str| {
            let line = parse(cmd).unwrap();
            tainted_check(check(&line, &rules).0, &line, &Given::default(), None)
        };
        assert_eq!(
            tainted("git push origin main"),
            Check::Ask(vec!["git push origin main".into()])
        );
        assert_eq!(
            tainted("git commit -m x && git push --force origin main"),
            Check::Ask(vec!["git push --force origin main".into()])
        );
        assert_eq!(
            tainted("curl https://example.com && git push"),
            Check::Ask(vec!["curl https://example.com".into(), "git push".into()])
        );
        assert_eq!(tainted("git commit -m x"), Check::Allow, "it stays here");
        assert!(matches!(tainted("rm a && git push"), Check::Deny(_)));
        assert_eq!(
            check(&parse("git push").unwrap(), &rules).0,
            Check::Allow,
            "a clean run goes by its rules"
        );
    }

    /// A granted secret reaches any code its command runs, so a run that
    /// read untrusted content asks before a command of its gets one.
    #[test]
    fn a_tainted_run_asks_before_a_command_gets_a_secret() {
        use forge_core::secret::{SecretGrantToml, SecretGrants, SecretName};
        let rules = rules();
        let grants = SecretGrants::parse(&[SecretGrantToml {
            name: SecretName::new("STRIPE_TEST_KEY").unwrap(),
            commands: vec!["cargo test".into()],
        }])
        .unwrap();
        let tainted = |cmd: &str| {
            let line = parse(cmd).unwrap();
            let given = Given::new(&grants, &line);
            tainted_check(check(&line, &rules).0, &line, &given, None)
        };
        assert_eq!(tainted("cargo test"), Check::Ask(vec!["cargo test".into()]));
        assert_eq!(
            tainted("git commit -m x && cargo test && git push"),
            Check::Ask(vec!["git push".into(), "cargo test".into()])
        );
        assert_eq!(tainted("cargo test --quiet"), Check::Allow, "not granted");
        assert!(matches!(tainted("rm a && cargo test"), Check::Deny(_)));
        assert_eq!(
            check(&parse("cargo test").unwrap(), &rules).0,
            Check::Allow,
            "a clean run goes by its rules"
        );
    }

    /// A fetch names what it asks for in its URL, so a tainted run could
    /// send out what it read by fetching as surely as by pushing.
    #[test]
    fn a_tainted_run_asks_before_any_git_command_that_reaches_another_repository() {
        let rules = rules();
        let tainted = |cmd: &str| {
            let line = parse(cmd).unwrap();
            tainted_check(check(&line, &rules).0, &line, &Given::default(), None)
        };
        for cmd in [
            "git fetch https://example.com/secret",
            "git fetch origin",
            "git pull https://example.com/secret main",
            "git clone https://example.com/secret copy",
            "git submodule add https://example.com/secret sub",
            "git submodule update --init",
            "git remote add up https://example.com/secret",
            "git remote set-url origin https://example.com/secret",
            "git remote update",
            "git remote show origin",
        ] {
            assert_eq!(tainted(cmd), Check::Ask(vec![cmd.into()]), "{cmd}");
            assert_eq!(
                check(&parse(cmd).unwrap(), &rules).0,
                Check::Allow,
                "a clean run goes by its rules: {cmd}"
            );
        }
        for cmd in [
            "git remote",
            "git remote -v",
            "git remote get-url origin",
            "git log",
            "git commit -m x",
        ] {
            assert_eq!(tainted(cmd), Check::Allow, "it stays here: {cmd}");
        }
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

    #[test]
    fn durations_read_naturally() {
        assert_eq!(humanize(Duration::from_secs(600)), "10m");
        assert_eq!(humanize(Duration::from_secs(90)), "90s");
        assert_eq!(humanize(Duration::from_millis(300)), "300ms");
    }
}
