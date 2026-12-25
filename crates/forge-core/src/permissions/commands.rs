//! Deciding a command line (spec §8.2, §8.6): each command in it by the
//! command rules (and a git command by its git action too, after the forms
//! Forge refuses), each redirect by the file rules; the line is denied if
//! any part is, asked about if any needs asking. A command `env` starts is
//! decided as itself, and asked about at least, as its variables can change
//! what it does. How rules combine is `permissions.rs`'s.

use super::{Mode, RuleSet, RuleSource, Verdict, combine};
use crate::command::{CommandLine, RedirectKind, Segment};
use crate::git;
use crate::run::FileOp;

/// The decision for one command inside a command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentDecision {
    /// The command's words as written (see [`Segment::words`]).
    pub words: Vec<String>,
    pub verdict: Verdict,
    /// The rule that decided it, if any.
    pub rule: Option<String>,
    /// Where that rule came from.
    pub source: Option<RuleSource>,
    /// Why it can never run, whatever the rules (a refused git form).
    pub refused: Option<String>,
}

impl SegmentDecision {
    /// A command that never runs, whatever the rules, and why.
    fn refused(words: Vec<String>, why: String) -> Self {
        Self {
            words,
            verdict: Verdict::Deny,
            rule: None,
            source: None,
            refused: Some(why),
        }
    }
}

/// The decision for a redirect: a file Forge opens for a command (`< in`,
/// `> out`), decided by the bot's file rules like the file tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedirectDecision {
    pub op: FileOp,
    /// The file as written.
    pub target: String,
    pub verdict: Verdict,
    /// Where the deciding rule came from.
    pub source: Option<RuleSource>,
}

impl RedirectDecision {
    /// How the redirect reads, e.g. `> out.txt`.
    pub fn shown(&self) -> String {
        let arrow = if self.op == FileOp::Read { "<" } else { ">" };
        format!("{arrow} {}", self.target)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandDecision {
    /// `Deny` if any command or redirect is denied, else `Ask` if any needs
    /// asking, else `Allow`.
    pub verdict: Verdict,
    pub segments: Vec<SegmentDecision>,
    pub redirects: Vec<RedirectDecision>,
}

/// A command line is denied if any command or redirect is, asked about if
/// any needs asking, and allowed otherwise.
fn overall(segments: Vec<SegmentDecision>, redirects: Vec<RedirectDecision>) -> CommandDecision {
    let verdicts = || {
        segments
            .iter()
            .map(|s| s.verdict)
            .chain(redirects.iter().map(|r| r.verdict))
    };
    let verdict = if verdicts().any(|v| v == Verdict::Deny) {
        Verdict::Deny
    } else if verdicts().any(|v| v == Verdict::Ask) {
        Verdict::Ask
    } else {
        Verdict::Allow
    };
    CommandDecision {
        verdict,
        segments,
        redirects,
    }
}

impl RuleSet {
    /// Decide a command line. A program named in letters besides ASCII is
    /// refused: a Mac's disk takes some of them for ASCII ones (`ß` for
    /// `ss`, `ﬁ` for `fi`, `ſ` for `s`), so `ßh` runs `ssh` and no rule
    /// could tell. A git command is checked for the forms Forge refuses
    /// (spec §8.6), then decided by its command rules and the bot's rule
    /// for its git action together: allows add up and a `never` wins, as
    /// everywhere. A git option Forge doesn't know is asked about unless a
    /// command rule allows it. A command that sets variables is decided as
    /// the command `env` starts, and no rule allows it: a variable can change
    /// what any program does.
    pub fn decide_command(&self, line: &CommandLine) -> CommandDecision {
        let segments = line.segments.iter().map(|seg| self.decide_segment(seg));
        overall(segments.collect(), self.decide_redirects(line))
    }

    fn decide_segment(&self, seg: &Segment) -> SegmentDecision {
        let (words, command) = (seg.words.clone(), seg.command());
        if let Some(program) = command.first().filter(|p| !p.is_ascii()) {
            let why = format!(
                "`{program}` is refused: Forge never runs a program whose name isn't ASCII, \
                 since a Mac's disk takes some other letters for ASCII ones (`ß` for `ss`)"
            );
            return SegmentDecision::refused(words, why);
        }
        let mut modes: Vec<(Mode, RuleSource, String)> = self
            .commands
            .iter()
            .filter(|r| r.matches(command))
            .map(|r| (r.mode, r.source, r.text.clone()))
            .collect();
        if git::is_git(command) {
            match git::classify_on(command, self.own_branch.as_deref()) {
                Err(why) => return SegmentDecision::refused(words, why.to_string()),
                // With an option Forge doesn't know, the bot's git rule
                // can't allow it: only a command rule can.
                Ok(cmd) => modes.extend(
                    self.git
                        .iter()
                        .filter(|r| r.action == cmd.action)
                        .filter(|r| cmd.unknown.is_none() || r.mode != Mode::Always)
                        .map(|r| (r.mode, r.source, format!("git.{}", r.action))),
                ),
            }
        }
        let pairs: Vec<(Mode, RuleSource)> = modes.iter().map(|m| (m.0, m.1)).collect();
        let (verdict, by) = combine(&pairs);
        let (verdict, by) = match verdict {
            Verdict::Allow if seg.sets_variables() => (Verdict::Ask, None),
            _ => (verdict, by),
        };
        SegmentDecision {
            words,
            verdict,
            rule: by.map(|i| modes[i].2.clone()),
            source: by.map(|i| modes[i].1),
            refused: None,
        }
    }

    /// The line's redirects, each decided by the file rules: `<` reads,
    /// `>` and `>>` (of either stream) write. `2>&1` opens no file.
    pub fn decide_redirects(&self, line: &CommandLine) -> Vec<RedirectDecision> {
        line.segments
            .iter()
            .flat_map(|seg| &seg.redirects)
            .filter_map(|r| {
                let op = match r.kind {
                    RedirectKind::In => FileOp::Read,
                    RedirectKind::Out
                    | RedirectKind::Append
                    | RedirectKind::Err
                    | RedirectKind::ErrAppend => FileOp::Write,
                    RedirectKind::ErrToOut => return None,
                };
                let decided = self.decide(super::Action::File(op));
                Some(RedirectDecision {
                    op,
                    target: r.target.clone(),
                    verdict: decided.verdict,
                    source: decided.source,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{decide, decide_line, rule, sourced};
    use super::*;
    use crate::command::parse;
    use crate::git::GitAction;
    use crate::permissions::{FileRule, GitRule};

    fn git_rules(read: Mode, write: Mode, push: Mode) -> RuleSet {
        RuleSet {
            git: [
                (GitAction::Read, read),
                (GitAction::Write, write),
                (GitAction::Push, push),
            ]
            .into_iter()
            .map(|(action, mode)| GitRule {
                action,
                mode,
                source: RuleSource::Bot,
            })
            .collect(),
            ..RuleSet::default()
        }
    }

    #[test]
    fn exact_and_prefix_rules() {
        let rules = [
            rule("cargo test", Mode::Always),
            rule("npx playwright test …", Mode::Always),
        ];
        assert_eq!(decide("cargo test", &rules), Verdict::Allow);
        assert_eq!(decide("cargo test --test orders", &rules), Verdict::Ask);
        assert_eq!(
            decide("npx playwright test web/tests/orders.spec.ts", &rules),
            Verdict::Allow
        );
        assert_eq!(decide("npx playwright show-report", &rules), Verdict::Ask);
    }

    #[test]
    fn every_part_of_a_chain_must_be_allowed() {
        let rules = [rule("npm test", Mode::Always)];
        let d = decide_line("npm test && rm -rf x", &rules);
        assert_eq!(d.verdict, Verdict::Ask);
        assert_eq!(d.segments[0].verdict, Verdict::Allow);
        assert_eq!(d.segments[1].verdict, Verdict::Ask);
    }

    #[test]
    fn git_is_decided_by_its_action_and_its_refused_forms_never_run() {
        let rules = git_rules(Mode::Always, Mode::Always, Mode::Ask);
        let verdict = |cmd: &str| rules.decide_command(&parse(cmd).unwrap());
        assert_eq!(verdict("git status").verdict, Verdict::Allow);
        assert_eq!(verdict("git commit -m fix").verdict, Verdict::Allow);
        let push = verdict("git push origin main");
        assert_eq!(
            (push.verdict, push.segments[0].rule.as_deref()),
            (Verdict::Ask, Some("git.push"))
        );
        for refused in [
            "git config user.name x",
            "git -c core.hooksPath=x commit",
            "git co main",
            "git rebase --exec make main",
            "git filter-branch --tree-filter x",
            "git status && git config a b",
        ] {
            let d = verdict(refused);
            assert_eq!(d.verdict, Verdict::Deny, "{refused}");
            assert!(d.segments.iter().any(|s| s.refused.is_some()), "{refused}");
        }
        // Even an `always` for every command can't let a refused form run.
        let mut open = rules.clone();
        open.commands
            .push(sourced("git …", Mode::Always, RuleSource::PersonalGrant));
        assert_eq!(
            open.decide_command(&parse("git config a b").unwrap())
                .verdict,
            Verdict::Deny
        );
        assert_eq!(
            open.decide_command(&parse("git push origin main").unwrap())
                .verdict,
            Verdict::Allow,
            "allows add up"
        );
        // A `never` from either side wins.
        let mut closed = git_rules(Mode::Always, Mode::Never, Mode::Always);
        assert_eq!(
            closed
                .decide_command(&parse("git reset --hard").unwrap())
                .verdict,
            Verdict::Deny
        );
        closed.git = git_rules(Mode::Always, Mode::Always, Mode::Always).git;
        closed
            .commands
            .push(sourced("git push …", Mode::Never, RuleSource::Bot));
        assert_eq!(
            closed
                .decide_command(&parse("git push origin main").unwrap())
                .verdict,
            Verdict::Deny
        );
    }

    /// No rule of the bot's or yours lets a run in a card's copy write what
    /// all copies share.
    #[test]
    fn from_a_cards_copy_no_rule_allows_another_branch_or_the_stash() {
        let mut rules = git_rules(Mode::Always, Mode::Always, Mode::Always);
        rules
            .commands
            .push(sourced("git …", Mode::Always, RuleSource::PersonalGrant));
        let verdict =
            |rules: &RuleSet, cmd: &str| rules.decide_command(&parse(cmd).unwrap()).verdict;
        let shared = [
            "git stash",
            "git branch topic",
            "git commit -m x && git push origin main",
        ];
        for cmd in shared {
            assert_eq!(verdict(&rules, cmd), Verdict::Allow, "{cmd}");
        }
        rules.own_branch = Some("forge/card-80".into());
        for cmd in shared {
            assert_eq!(verdict(&rules, cmd), Verdict::Deny, "{cmd}");
        }
        assert_eq!(verdict(&rules, "git commit -m x"), Verdict::Allow);
    }

    #[test]
    fn a_git_option_forge_doesnt_know_is_asked_about() {
        let rules = git_rules(Mode::Always, Mode::Always, Mode::Always);
        let verdict =
            |rules: &RuleSet, cmd: &str| rules.decide_command(&parse(cmd).unwrap()).verdict;
        for cmd in [
            "git commit --frobnicate",
            "git status --no-such-thing",
            "git commit --a",
            "git push --frobnicate origin main",
        ] {
            assert_eq!(verdict(&rules, cmd), Verdict::Ask, "{cmd}");
        }
        // A command rule can allow it; a `never` still refuses it.
        let mut open = rules.clone();
        open.commands.push(sourced(
            "git commit --frobnicate",
            Mode::Always,
            RuleSource::PersonalGrant,
        ));
        assert_eq!(verdict(&open, "git commit --frobnicate"), Verdict::Allow);
        let closed = git_rules(Mode::Always, Mode::Never, Mode::Always);
        assert_eq!(verdict(&closed, "git commit --frobnicate"), Verdict::Deny);
    }

    #[test]
    fn a_redirect_is_decided_by_the_file_rules() {
        let rules = |read: Mode, write: Mode| RuleSet {
            commands: vec![sourced("echo …", Mode::Always, RuleSource::Bot)],
            files: vec![
                FileRule {
                    op: FileOp::Read,
                    mode: read,
                    source: RuleSource::Bot,
                },
                FileRule {
                    op: FileOp::Write,
                    mode: write,
                    source: RuleSource::Bot,
                },
            ],
            ..RuleSet::default()
        };
        let decide = |rules: &RuleSet, cmd: &str| rules.decide_command(&parse(cmd).unwrap());
        let never = rules(Mode::Always, Mode::Never);
        for written in [
            "echo x > src/lib.rs",
            "echo x >> src/lib.rs",
            "echo x 2> log",
            "echo x 2>> log",
        ] {
            let d = decide(&never, written);
            assert_eq!(d.verdict, Verdict::Deny, "{written}");
            assert_eq!(d.redirects[0].op, FileOp::Write, "{written}");
        }
        assert_eq!(decide(&never, "echo x < in.txt").verdict, Verdict::Allow);
        assert_eq!(decide(&never, "echo x 2>&1").verdict, Verdict::Allow);
        let ask = rules(Mode::Ask, Mode::Always);
        let d = decide(&ask, "echo x < in.txt > out.txt");
        assert_eq!(d.verdict, Verdict::Ask);
        assert_eq!(d.redirects[0].shown(), "< in.txt");
        assert_eq!(d.redirects[1].verdict, Verdict::Allow);
        assert_eq!(decide(&ask, "echo x").verdict, Verdict::Allow);
    }

    /// A command `env` starts with a variable set is decided as itself and
    /// asked about at least: never looser than the command alone, refused
    /// and capped as it is, with no rule to keep.
    #[test]
    fn a_command_env_starts_is_held_as_itself() {
        let mut rules = git_rules(Mode::Always, Mode::Always, Mode::Never);
        rules.commands = vec![
            rule("rm …", Mode::Never),
            rule("cargo test", Mode::Always),
            rule("cat .env", Mode::Never),
            sourced("curl …", Mode::Ask, RuleSource::FactoryPolicy),
        ];
        let strict = |v: Verdict| match v {
            Verdict::Allow => 0,
            Verdict::Ask => 1,
            Verdict::Deny => 2,
        };
        for cmd in [
            "rm -rf x",
            "RM -rf x",
            "/bin/rm -rf x",
            "cargo test",
            "cat .env",
            "curl https://x",
            "sh x.sh",
            "ßh x",
        ] {
            let (alone, set) = (
                parse(cmd).unwrap(),
                parse(&format!("env A=1 {cmd}")).unwrap(),
            );
            let (d, e) = (rules.decide_command(&alone), rules.decide_command(&set));
            let (command, words) = (&set.segments[0].command(), &set.segments[0].words);
            assert_eq!(*command, alone.segments[0].words.as_slice(), "{cmd}");
            assert!(
                strict(e.verdict) >= strict(d.verdict).max(1),
                "{cmd}: {e:?}"
            );
            assert_eq!(
                e.verdict == Verdict::Deny,
                d.verdict == Verdict::Deny,
                "{cmd}"
            );
            let refused = |d: &CommandDecision| d.segments[0].refused.is_some();
            assert_eq!(refused(&e), refused(&d), "{cmd}");
            assert_eq!(
                rules.capped_command(command),
                rules.capped_command(&alone.segments[0].words)
            );
            assert_eq!(e.segments[0].words, *words, "shown as written: {cmd}");
            let rule = crate::permissions::suggest_rule(words);
            assert_eq!(rule, None, "no rule says a variable: {cmd}");
        }
        // The bot's `never` holds for what `env` starts, by any path or case.
        let decided = |cmd: &str| rules.decide_command(&parse(cmd).unwrap());
        for cmd in ["env A=1 rm -rf x", "env A=1 /bin/RM x", "env A=1 cat .env"] {
            assert_eq!(decided(cmd).verdict, Verdict::Deny, "{cmd}");
        }
        assert_eq!(decided("env A=1 cargo test").verdict, Verdict::Ask);
        assert_eq!(decided("env A=1 cargo test").segments[0].rule, None);
    }
}
