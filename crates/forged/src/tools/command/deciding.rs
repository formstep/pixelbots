//! What a bot's rules say about a command line: whether it runs, is asked
//! about or is refused, and which rule refuses it. In a run that read
//! untrusted content, whatever may leave this Mac is asked about.

use super::{Given, browser};
use forge_core::browser::{BrowserLine, Sites};
use forge_core::command::CommandLine;
use forge_core::permissions::{CommandDecision, RedirectDecision, RuleSet, RuleSource, Verdict};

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
fn sends_outside(line: &CommandLine) -> Vec<String> {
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
fn refusal(decision: &CommandDecision) -> String {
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
#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use forge_core::command::parse;
    use forge_core::permissions::{CommandRule, Mode};

    /// A bot that may do most things, and never `rm`.
    pub fn rules() -> RuleSet {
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
}
