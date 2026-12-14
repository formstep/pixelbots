//! Permission rules and how they combine (spec §8).
//!
//! Allows add up across team rules, personal grants and run grants; a `never`
//! from anywhere (factory policy, the bot, a grant) always wins; anything not
//! covered is `ask`. Approving a run never adds a permission.

use crate::command::{CommandLine, ParseError, parse};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Always,
    #[default]
    Ask,
    Never,
}

/// Where a rule came from. Used for display and audit; precedence is the same
/// for all sources except that `never` always wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleSource {
    /// `policies/` in the factory repo.
    FactoryPolicy,
    /// `bots/<id>/bot.toml` (team rule).
    Bot,
    /// Your grant on this Mac (`local.toml`).
    PersonalGrant,
    /// A grant for one run.
    RunGrant,
}

/// A command rule: exact words, or a prefix ending in `…` (or `...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRule {
    pub words: Vec<String>,
    pub prefix: bool,
    pub mode: Mode,
    pub source: RuleSource,
    /// The rule as written, for display.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuleError {
    #[error("rule `{0}` is empty")]
    Empty(String),
    #[error("rule `{0}` must be one command, without operators or redirects")]
    NotSingle(String),
    #[error("rule `{0}`: `…` may only be the last word")]
    MisplacedEllipsis(String),
    #[error("rule `{rule}`: {reason}")]
    Parse { rule: String, reason: ParseError },
}

fn is_ellipsis(w: &str) -> bool {
    w == "…" || w == "..."
}

impl CommandRule {
    pub fn parse(text: &str, mode: Mode, source: RuleSource) -> Result<Self, RuleError> {
        let line = match parse(text) {
            Ok(line) => line,
            Err(ParseError::Empty) => return Err(RuleError::Empty(text.to_string())),
            Err(reason) => {
                return Err(RuleError::Parse {
                    rule: text.to_string(),
                    reason,
                });
            }
        };
        let [segment] = line.segments.as_slice() else {
            return Err(RuleError::NotSingle(text.to_string()));
        };
        if !segment.redirects.is_empty() {
            return Err(RuleError::NotSingle(text.to_string()));
        }
        let mut words = segment.argv.clone();
        let prefix = words.last().is_some_and(|w| is_ellipsis(w));
        if prefix {
            words.pop();
        }
        if words.iter().any(|w| is_ellipsis(w)) {
            return Err(RuleError::MisplacedEllipsis(text.to_string()));
        }
        if words.is_empty() {
            return Err(RuleError::Empty(text.to_string()));
        }
        Ok(Self {
            words,
            prefix,
            mode,
            source,
            text: text.to_string(),
        })
    }

    pub fn matches(&self, argv: &[String]) -> bool {
        if self.prefix {
            argv.len() >= self.words.len() && argv[..self.words.len()] == self.words[..]
        } else {
            argv == self.words.as_slice()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Allow,
    Ask,
    Deny,
}

/// The decision for one command inside a command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentDecision {
    pub argv: Vec<String>,
    pub verdict: Verdict,
    /// The rule that decided it, if any.
    pub rule: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandDecision {
    /// `Deny` if any command is denied, else `Ask` if any needs asking, else `Allow`.
    pub verdict: Verdict,
    pub segments: Vec<SegmentDecision>,
}

/// Combine modes from every applicable rule: `never` wins, then `always`,
/// otherwise `ask`.
pub fn combine(modes: impl IntoIterator<Item = Mode>) -> Verdict {
    let mut verdict = Verdict::Ask;
    for mode in modes {
        match mode {
            Mode::Never => return Verdict::Deny,
            Mode::Always => verdict = Verdict::Allow,
            Mode::Ask => {}
        }
    }
    verdict
}

/// Decide a parsed command line against the rules in force for a run (team
/// rules, personal grants, run grants and factory policy together).
pub fn decide_command(line: &CommandLine, rules: &[CommandRule]) -> CommandDecision {
    let segments: Vec<SegmentDecision> = line
        .segments
        .iter()
        .map(|seg| {
            let matching: Vec<&CommandRule> =
                rules.iter().filter(|r| r.matches(&seg.argv)).collect();
            let verdict = combine(matching.iter().map(|r| r.mode));
            let rule = match verdict {
                Verdict::Deny => matching.iter().find(|r| r.mode == Mode::Never),
                Verdict::Allow => matching.iter().find(|r| r.mode == Mode::Always),
                Verdict::Ask => matching.first(),
            }
            .map(|r| r.text.clone());
            SegmentDecision {
                argv: seg.argv.clone(),
                verdict,
                rule,
            }
        })
        .collect();

    let verdict = if segments.iter().any(|s| s.verdict == Verdict::Deny) {
        Verdict::Deny
    } else if segments.iter().any(|s| s.verdict == Verdict::Ask) {
        Verdict::Ask
    } else {
        Verdict::Allow
    };
    CommandDecision { verdict, segments }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(text: &str, mode: Mode) -> CommandRule {
        CommandRule::parse(text, mode, RuleSource::Bot).unwrap()
    }

    fn decide(cmd: &str, rules: &[CommandRule]) -> Verdict {
        decide_command(&parse(cmd).unwrap(), rules).verdict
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
        let d = decide_command(&parse("npm test && rm -rf x").unwrap(), &rules);
        assert_eq!(d.verdict, Verdict::Ask);
        assert_eq!(d.segments[0].verdict, Verdict::Allow);
        assert_eq!(d.segments[1].verdict, Verdict::Ask);
    }

    #[test]
    fn never_always_wins() {
        let rules = [
            rule("git …", Mode::Always),
            CommandRule::parse("git push --force …", Mode::Never, RuleSource::FactoryPolicy)
                .unwrap(),
            CommandRule::parse(
                "git push --force …",
                Mode::Always,
                RuleSource::PersonalGrant,
            )
            .unwrap(),
        ];
        assert_eq!(decide("git status", &rules), Verdict::Allow);
        let d = decide_command(&parse("git push --force origin main").unwrap(), &rules);
        assert_eq!(d.verdict, Verdict::Deny);
        assert_eq!(d.segments[0].rule.as_deref(), Some("git push --force …"));
    }

    #[test]
    fn grants_add_up() {
        let rules = [
            rule("cargo test …", Mode::Ask),
            CommandRule::parse("cargo test …", Mode::Always, RuleSource::RunGrant).unwrap(),
        ];
        assert_eq!(decide("cargo test --test orders", &rules), Verdict::Allow);
    }

    #[test]
    fn three_dots_also_mean_prefix() {
        let r = rule("cargo ...", Mode::Always);
        assert!(r.prefix);
        assert_eq!(r.words, vec!["cargo"]);
    }

    #[test]
    fn bad_rules_are_rejected() {
        assert!(matches!(
            CommandRule::parse("", Mode::Always, RuleSource::Bot),
            Err(RuleError::Empty(_))
        ));
        assert!(matches!(
            CommandRule::parse("…", Mode::Always, RuleSource::Bot),
            Err(RuleError::Empty(_))
        ));
        assert!(matches!(
            CommandRule::parse("a && b", Mode::Always, RuleSource::Bot),
            Err(RuleError::NotSingle(_))
        ));
        assert!(matches!(
            CommandRule::parse("cargo test > x", Mode::Always, RuleSource::Bot),
            Err(RuleError::NotSingle(_))
        ));
        assert!(matches!(
            CommandRule::parse("cargo … test", Mode::Always, RuleSource::Bot),
            Err(RuleError::MisplacedEllipsis(_))
        ));
        assert!(matches!(
            CommandRule::parse("echo $HOME", Mode::Always, RuleSource::Bot),
            Err(RuleError::Parse { .. })
        ));
    }

    #[test]
    fn combine_modes() {
        assert_eq!(combine([]), Verdict::Ask);
        assert_eq!(combine([Mode::Ask, Mode::Always]), Verdict::Allow);
        assert_eq!(combine([Mode::Always, Mode::Never]), Verdict::Deny);
    }
}
