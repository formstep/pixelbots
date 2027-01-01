//! `pixelbots browser` lines (spec §11): forged runs them itself, so a line
//! that runs Forge's programs must be exactly one `pixelbots browser` command.

use forge_core::browser::{BrowserLine, Sites, browser_words, is_forge};
use forge_core::command::{CommandLine, Redirect, RedirectKind};
use forge_core::redact::Redactor;

/// What a bot is told when its line runs Forge other than as `forge
/// browser …` alone.
const ONLY_BROWSER: &str = "Nothing was run: a bot runs Pixelbots only as `pixelbots browser …`, alone on \
                            its line, with no pipe or redirect.";

/// What a `pixelbots browser` line asks for, which forged does itself (spec
/// §11): only `pixelbots browser …`, spelled so, alone on its line and with no
/// redirect. Any other line that runs Forge's programs is refused, so a bot
/// never reaches the real `forge` or `forged`. A screenshot writes a file:
/// its path is added as a `>` target, so the bot's file rules decide it,
/// and it's checked as any redirect is.
pub(super) fn builtin(line: &mut CommandLine) -> Result<Option<BrowserLine>, String> {
    if !line.segments.iter().any(|s| is_forge(s.command())) {
        return Ok(None);
    }
    let [segment] = line.segments.as_mut_slice() else {
        return Err(ONLY_BROWSER.into());
    };
    // As written: `env` before it would be a variable it can't have.
    let Some(words) = browser_words(&segment.words) else {
        return Err(ONLY_BROWSER.into());
    };
    if !segment.redirects.is_empty() {
        return Err(ONLY_BROWSER.into());
    }
    let asked = BrowserLine::parse(words).map_err(|e| format!("Nothing was run: {e}."))?;
    if let Some(path) = asked.writes() {
        segment.redirects.push(Redirect {
            kind: RedirectKind::Out,
            target: path.to_string(),
            after: segment.words.len(),
        });
    }
    Ok(Some(asked))
}

/// What a `pixelbots browser` line asks for, which forged does itself, and the
/// line as it was checked.
#[derive(Debug, Clone)]
pub struct BrowserCall {
    pub asked: BrowserLine,
    pub prepared: super::Prepared,
}

/// The `pixelbots browser` line, if what it `asked` for opens a page outside
/// this Mac (spec §11, §16.1), and on none of the `sites` in your Chrome
/// where you let bots act.
pub(super) fn opens_outside(
    asked: &BrowserLine,
    sites: &Sites,
    line: &CommandLine,
) -> Option<String> {
    if !asked.opens_outside(sites) {
        return None;
    }
    line.segments.first().map(|s| s.words.join(" "))
}

/// What taints a run whose browser loaded from `outside`: each host,
/// without secrets (a host's name can carry one: `<value>.example`).
pub fn taints<'a>(
    outside: impl IntoIterator<Item = &'a String>,
    secrets: &Redactor,
) -> Vec<String> {
    outside
        .into_iter()
        .map(|host| format!("a page from {}, in the browser", secrets.redact(host)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{Check, check, check_redirect_writes, prepare, tainted_check};
    use super::taints;
    use crate::tools::CommandArgs;
    use crate::tools::command::given::Given;
    use crate::tools::files::FileMemory;
    use crate::workspace::Workspace;
    use forge_core::browser::{BrowserCommand, BrowserLine, PageUrl, Sites, Step};
    use forge_core::permissions::{CommandRule, FileRule, Mode, RuleSet, RuleSource};
    use forge_core::redact::Redactor;
    use forge_core::run::FileOp;

    fn fixture() -> (tempfile::TempDir, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(root.join("shots")).unwrap();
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

    fn prepared(
        ws: &Workspace,
        line: &str,
    ) -> Result<(super::super::Prepared, Option<BrowserLine>), String> {
        let args = CommandArgs {
            command: line.into(),
            reason: None,
            cwd: None,
        };
        prepare(&args, ws, &forge_core::redact::Redactor::default())
    }

    fn rules(files_write: Mode) -> RuleSet {
        RuleSet {
            commands: [
                ("forge browser goto …", Mode::Always),
                ("forge browser snapshot", Mode::Always),
                ("forge browser screenshot …", Mode::Always),
                ("forge browser eval …", Mode::Ask),
                ("forge browser read …", Mode::Always),
                ("forge browser chrome goto …", Mode::Always),
                ("forge browser chrome click …", Mode::Always),
                ("forge browser chrome press …", Mode::Never),
                ("ls", Mode::Always),
                ("cat …", Mode::Always),
            ]
            .iter()
            .map(|(r, m)| CommandRule::parse(r, *m, RuleSource::Bot).unwrap())
            .collect(),
            files: vec![FileRule {
                op: FileOp::Write,
                mode: files_write,
                source: RuleSource::Bot,
            }],
            ..RuleSet::default()
        }
    }

    /// forged runs `pixelbots browser` itself: a line that would also run
    /// something else, or run Forge's programs any other way, is refused
    /// before anything runs, whatever the rules allow.
    #[test]
    fn a_line_runs_forge_only_as_one_forge_browser_command() {
        let (_dir, ws) = fixture();
        let only = "Nothing was run: a bot runs Pixelbots only as `pixelbots browser …`, alone on its \
                    line, with no pipe or redirect.";
        for line in [
            "pixelbots browser snapshot | cat",
            "pixelbots browser snapshot > out.txt",
            "pixelbots approval resolve 1 once",
            "/opt/bin/Pixelbots phone pair",
            "env FOO=1 pixelbots status",
            "pixelbots browser snapshot && ls",
            "forge browser snapshot | cat",
            "echo x | forge browser snapshot",
            "forge browser snapshot > out.txt",
            "forge browser snapshot 2> err.txt",
            "forge browser goto http://localhost:3000 && ls",
            "forge browser read https://example.com/ | cat",
            "forge browser read https://example.com/ > page.txt",
            "forge chrome-extension read https://example.com/",
            "forge chrome-extension steer",
            "forge reader read https://example.com/",
            "forge reader steer",
            "forge browser chrome snapshot | cat",
            "forge browser chrome click @e3 && ls",
            "forge browser chrome snapshot > page.txt",
            "forged reader",
            "ls ; forge browser snapshot",
            "ls || forge browser snapshot",
            "/usr/local/bin/forge browser snapshot",
            "./forge browser snapshot",
            "forge say hi",
            "forge approval resolve 1 once",
            "forge approval resolve 1 deny --say 'push to main'",
            "forge card move 1 done",
            "/usr/local/bin/forge card not-done 1 'no header'",
            "forged mcp",
            "forge",
            "forge phone pair",
            "forge phone pair --relay relay.example",
            "echo y | forge phone pair",
            "forge phone list",
            "forge phone remove 1",
            "forge phone answers on",
            "forge phone answers off",
        ] {
            assert_eq!(prepared(&ws, line).err().as_deref(), Some(only), "{line}");
        }
    }

    #[test]
    fn invalid_browser_arguments_are_refused_before_execution() {
        let (_dir, ws) = fixture();
        for (line, why) in [
            (
                "env pixelbots status",
                "The command can't be run: `env` needs a variable and a command",
            ),
            (
                "forge browser fly",
                "Nothing was run: `pixelbots browser fly` isn't a command",
            ),
            (
                "forge browser click e3",
                "Nothing was run: `e3` isn't an element",
            ),
            (
                "forge browser goto file:///etc/passwd",
                "Nothing was run: `file:///etc/passwd` isn't a web address",
            ),
            (
                "forge browser goto http://localhost@evil.test/",
                "Nothing was run: `http://",
            ),
            (
                "forge browser read",
                "Nothing was run: `pixelbots browser read` takes one to 10 addresses",
            ),
            (
                "forge browser read https://example.com/a http://example.com/b",
                "Nothing was run: `http://example.com/b` isn't an `https` address",
            ),
            (
                "forge browser read https://example.com/ --json",
                "Nothing was run: `--json` isn't a web address",
            ),
            (
                "forge browser chrome",
                "Nothing was run: `pixelbots browser chrome` takes a command",
            ),
            (
                "forge browser chrome eval document.cookie",
                "Nothing was run: `pixelbots browser chrome eval` isn't a command",
            ),
            (
                "forge browser chrome screenshot shots/a.png",
                "Nothing was run: `pixelbots browser chrome screenshot` isn't a command",
            ),
            (
                "forge browser chrome goto http://example.com/",
                "Nothing was run: `http://example.com/` isn't an `https` address",
            ),
        ] {
            let got = prepared(&ws, line).err().unwrap_or_default();
            assert!(got.starts_with(why), "{line}: {got}");
        }
        let (_, browser) = prepared(&ws, "forge browser snapshot").unwrap();
        assert_eq!(
            browser,
            Some(BrowserLine::Own(BrowserCommand::Step(Step::Snapshot)))
        );
        let (_, browser) = prepared(&ws, "ls").unwrap();
        assert_eq!(browser, None, "a line without Forge is any line");
    }

    /// A screenshot writes a file: its path is checked as a `>` redirect's
    /// is, and the bot's file rules decide it.
    #[test]
    fn a_screenshot_is_a_file_write_the_rules_decide() {
        let (dir, ws) = fixture();
        let (ok, browser) = prepared(&ws, "forge browser screenshot shots/a.png").unwrap();
        assert_eq!(
            browser,
            Some(BrowserLine::Own(BrowserCommand::Screenshot(
                "shots/a.png".into()
            )))
        );
        assert_eq!(check(&ok.line, &rules(Mode::Always)).0, Check::Allow);
        assert_eq!(
            check(&ok.line, &rules(Mode::Ask)).0,
            Check::Ask(vec!["> shots/a.png".into()])
        );
        let Check::Deny(why) = check(&ok.line, &rules(Mode::Never)).0 else {
            panic!("a bot that may never write files takes no screenshot");
        };
        assert!(why.contains("may never write files"), "{why}");

        // Outside the workspace, or through a link out of it.
        for line in [
            "forge browser screenshot ../a.png",
            "forge browser screenshot /tmp/a.png",
        ] {
            prepared(&ws, line).expect_err(line);
        }
        std::os::unix::fs::symlink(dir.path(), ws.root().join("out")).unwrap();
        prepared(&ws, "forge browser screenshot out/a.png").expect_err("a link out");

        // A file it hasn't read, or that changed since, isn't replaced.
        std::fs::write(ws.root().join("shots/old.png"), "x").unwrap();
        let (old, _) = prepared(&ws, "forge browser screenshot shots/old.png").unwrap();
        let why = check_redirect_writes(&old, &ws, &FileMemory::default()).unwrap_err();
        assert!(why.contains("you haven't read it"), "{why}");
    }

    /// Reading a page from outside this Mac taints the run; a tainted run
    /// asks before it opens one, whatever its rules allow.
    #[test]
    fn a_tainted_run_asks_before_it_opens_a_page_from_outside() {
        let (_dir, ws) = fixture();
        let rules = rules(Mode::Always);
        let listed = vec!["example.com".into(), "acts.example.com".into()];
        let sites = Sites::new(listed, vec!["acts.example.com".into()]);
        let tainted = |line: &str| {
            let (p, browser) = prepared(&ws, line).unwrap();
            tainted_check(
                check(&p.line, &rules).0,
                &p.line,
                &Given::default(),
                browser.as_ref().map(|asked| (asked, &sites)),
            )
        };
        assert_eq!(
            tainted("forge browser goto https://example.com/a"),
            Check::Ask(vec!["forge browser goto https://example.com/a".into()])
        );
        for local in [
            "forge browser goto http://localhost:3000/",
            "forge browser goto http://127.0.0.1:8080/x",
            "forge browser goto 'http://[::1]:5173/'",
            "forge browser snapshot",
        ] {
            assert_eq!(tainted(local), Check::Allow, "{local}");
        }
        // The reader's Chrome has your sign-ins: nothing it opens is local.
        for read in [
            "forge browser read https://example.com/a https://example.com/b",
            "forge browser read https://localhost/",
        ] {
            assert_eq!(tainted(read), Check::Ask(vec![read.into()]), "{read}");
        }
        // Your Chrome too, except where you switched acting on; there a
        // `never` still refuses.
        for asks in [
            "forge browser chrome goto https://example.com/a",
            "forge browser chrome goto https://bank.test/",
            "forge browser chrome goto https://acts.example.com.bank.test/",
        ] {
            assert_eq!(tainted(asks), Check::Ask(vec![asks.into()]), "{asks}");
        }
        for switched_on in [
            "forge browser chrome goto https://acts.example.com/a",
            "forge browser chrome click @e3",
        ] {
            assert_eq!(tainted(switched_on), Check::Allow, "{switched_on}");
        }
        // While the extension isn't there, nothing is known to be switched on.
        let unknown = "forge browser chrome goto https://acts.example.com/a";
        let (p, browser) = prepared(&ws, unknown).unwrap();
        let nowhere = Sites::default();
        let asked = tainted_check(
            check(&p.line, &rules).0,
            &p.line,
            &Given::default(),
            browser.as_ref().map(|asked| (asked, &nowhere)),
        );
        assert_eq!(asked, Check::Ask(vec![unknown.into()]));
        assert!(matches!(
            tainted("forge browser chrome press Enter"),
            Check::Deny(_)
        ));
        let unruled = "forge browser chrome fill @e1 hello";
        assert_eq!(tainted(unruled), Check::Ask(vec![unruled.into()]));
        assert_eq!(
            tainted("forge browser eval 1+1"),
            Check::Ask(vec!["forge browser eval 1+1".into()])
        );
        let (p, browser) = prepared(&ws, "forge browser goto https://example.com/a").unwrap();
        assert_eq!(
            check(&p.line, &rules).0,
            Check::Allow,
            "a clean run goes by its rules"
        );
        assert!(matches!(
            browser,
            Some(BrowserLine::Own(BrowserCommand::Step(Step::Goto(ref u))))
                if *u == PageUrl::parse("https://example.com/a").unwrap()
        ));
    }

    #[test]
    fn a_host_that_taints_a_run_is_named_without_secrets() {
        let secrets = Redactor::new(["s3cr3t-value-of-forge".to_string()]);
        let outside = ["s3cr3t-value-of-forge.evil.test".to_string()];
        assert_eq!(
            taints(&outside, &secrets),
            ["a page from [redacted].evil.test, in the browser"]
        );
    }
}
