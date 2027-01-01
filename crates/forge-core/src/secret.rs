//! Secrets a bot's commands are given (spec §16.2, ADR 8).
//!
//! `bot.toml` grants a secret by name to some of the bot's command rules;
//! forged puts its value in those commands' environment, never anywhere
//! the bot sees.

use crate::browser::is_forge;
use crate::command::CommandLine;
use crate::permissions::{CommandRule, Mode, RuleError, RuleSource};
use serde::{Deserialize, Serialize};

/// The longest name a secret may have.
pub const MAX_NAME: usize = 64;

/// A secret's name, as the commands granted it find it in their
/// environment: `STRIPE_TEST_KEY`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SecretName(String);

/// Why a name can't be a secret's.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BadName {
    #[error(
        "`{0}` isn't a secret name: capital letters, digits and `_`, starting with a letter, \
         at most 64"
    )]
    Form(String),
    #[error("`{0}` is set by Forge for every command, so it can't be a secret")]
    Forges(String),
    #[error("`{0}` is one of git's own settings (`GIT_…`), so it can't be a secret")]
    Gits(String),
}

impl SecretName {
    pub fn new(name: impl Into<String>) -> Result<Self, BadName> {
        let name = name.into();
        let mut chars = name.chars();
        let form = chars.next().is_some_and(|c| c.is_ascii_uppercase())
            && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            && name.len() <= MAX_NAME;
        if !form {
            Err(BadName::Form(name))
        } else if name == "CI" {
            Err(BadName::Forges(name))
        } else if name.starts_with("GIT_") {
            // Forge's git settings for bots are `GIT_…` variables
            // (`git::safe_env`); a secret must never replace one.
            Err(BadName::Gits(name))
        } else {
            Ok(Self(name))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SecretName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for SecretName {
    type Error = BadName;

    fn try_from(name: String) -> Result<Self, BadName> {
        Self::new(name)
    }
}

impl From<SecretName> for String {
    fn from(name: SecretName) -> Self {
        name.0
    }
}

/// `{ name = "STRIPE_TEST_KEY", commands = ["npm test"] }` in a bot's
/// `[permissions] secrets`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretGrantToml {
    pub name: SecretName,
    /// Command rules, written like the bot's own: exact words, or a prefix
    /// ending in `…`.
    pub commands: Vec<String>,
}

/// One secret granted to some of a bot's commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretGrant {
    pub name: SecretName,
    pub commands: Vec<CommandRule>,
}

/// The secrets granted to a bot's commands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SecretGrants(Vec<SecretGrant>);

impl SecretGrants {
    /// The grants as `bot.toml` writes them. A rule matches a command like
    /// an `always` rule: its exact words, or a prefix ending in `…`.
    pub fn parse(grants: &[SecretGrantToml]) -> Result<Self, RuleError> {
        grants
            .iter()
            .map(|g| {
                Ok(SecretGrant {
                    name: g.name.clone(),
                    commands: g
                        .commands
                        .iter()
                        .map(|rule| CommandRule::parse(rule, Mode::Always, RuleSource::Bot))
                        .collect::<Result<_, _>>()?,
                })
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }

    /// The secrets the command `argv` is given, each once.
    pub fn for_command(&self, argv: &[String]) -> Vec<SecretName> {
        self.0
            .iter()
            .filter(|g| g.commands.iter().any(|r| r.matches(argv)))
            .map(|g| g.name.clone())
            .collect()
    }

    /// The secrets given to any of the commands `rule` covers. Forge's own
    /// commands are given none: forged runs them itself.
    pub fn under(&self, rule: &CommandRule) -> impl Iterator<Item = &SecretName> {
        let forges = is_forge(&rule.words);
        self.0
            .iter()
            .filter(move |g| !forges && g.commands.iter().any(|c| c.narrower(rule).is_some()))
            .map(|g| &g.name)
    }

    /// What's granted both here and in `other`: each secret to the commands
    /// both give it to.
    #[must_use]
    pub fn both(&self, other: &Self) -> Self {
        let shared = self.0.iter().filter_map(|mine| {
            let theirs = other.0.iter().filter(|g| g.name == mine.name);
            let commands: Vec<CommandRule> = theirs
                .flat_map(|g| &g.commands)
                .flat_map(|c| mine.commands.iter().filter_map(|m| m.narrower(c)))
                .cloned()
                .collect();
            (!commands.is_empty()).then(|| SecretGrant {
                name: mine.name.clone(),
                commands,
            })
        });
        Self(shared.collect())
    }

    /// The secrets each command of `line` is given, in its order.
    pub fn for_line(&self, line: &CommandLine) -> Vec<Vec<SecretName>> {
        line.segments
            .iter()
            .map(|seg| self.for_command(seg.command()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::parse;

    #[test]
    fn a_secret_is_named_like_a_variable_forge_doesnt_set() {
        for good in ["STRIPE_TEST_KEY", "DATABASE_URL", "A", "K2", "GITHUB_TOKEN"] {
            assert_eq!(SecretName::new(good).unwrap().as_str(), good);
        }
        for bad in ["", "stripe", "1KEY", "_KEY", "KEY-1", "KEY 1", "KÉY", "K=V"] {
            assert_eq!(
                SecretName::new(bad),
                Err(BadName::Form(bad.into())),
                "{bad}"
            );
        }
        assert!(matches!(
            SecretName::new("K".repeat(MAX_NAME + 1)),
            Err(BadName::Form(_))
        ));
        assert_eq!(SecretName::new("CI"), Err(BadName::Forges("CI".into())));
        for git in ["GIT_CONFIG_COUNT", "GIT_SSH_COMMAND", "GIT_DIR"] {
            assert_eq!(SecretName::new(git), Err(BadName::Gits(git.into())));
        }
    }

    fn grants(toml: &[(&str, &[&str])]) -> SecretGrants {
        let written: Vec<SecretGrantToml> = toml
            .iter()
            .map(|(name, commands)| SecretGrantToml {
                name: SecretName::new(*name).unwrap(),
                commands: commands.iter().map(ToString::to_string).collect(),
            })
            .collect();
        SecretGrants::parse(&written).unwrap()
    }

    fn names(given: &[Vec<SecretName>]) -> Vec<Vec<String>> {
        given
            .iter()
            .map(|s| s.iter().map(ToString::to_string).collect())
            .collect()
    }

    #[test]
    fn only_the_commands_a_secret_is_granted_to_get_it() {
        let g = grants(&[
            ("STRIPE_TEST_KEY", &["npm test", "npx playwright test …"]),
            ("DATABASE_URL", &["npm test"]),
        ]);
        let given = |line: &str| names(&g.for_line(&parse(line).unwrap()));
        assert_eq!(
            given("npm test && env | grep KEY"),
            vec![vec!["STRIPE_TEST_KEY", "DATABASE_URL"], vec![], vec![]]
        );
        assert_eq!(
            given("npx playwright test e2e"),
            vec![vec!["STRIPE_TEST_KEY"]]
        );
        // Exact words, like an `always` rule: not another program by the
        // same name, not more words, not another case.
        for not in [
            "npm test --watch",
            "./npm test",
            "/usr/bin/npm test",
            "NPM test",
            "npm",
            "npx playwright",
            "sh -c npm test",
        ] {
            assert!(given(not).iter().all(Vec::is_empty), "{not}");
        }
    }

    /// A rule you keep may cover more than the command you were asked about.
    #[test]
    fn a_rule_reaches_the_secrets_of_every_command_it_covers() {
        let g = grants(&[
            ("STRIPE_TEST_KEY", &["npm test", "npx playwright test …"]),
            ("DATABASE_URL", &["npm run migrate"]),
        ]);
        let under = |rule: &str| {
            let rule = CommandRule::parse(rule, Mode::Always, RuleSource::RunGrant).unwrap();
            g.under(&rule).map(ToString::to_string).collect::<Vec<_>>()
        };
        assert_eq!(under("npm test …"), ["STRIPE_TEST_KEY"]);
        assert_eq!(under("npm …"), ["STRIPE_TEST_KEY", "DATABASE_URL"]);
        assert_eq!(under("npx playwright test e2e"), ["STRIPE_TEST_KEY"]);
        assert_eq!(under("npm test --watch"), [""; 0]);
        assert_eq!(under("env"), [""; 0]);
    }

    /// Against every command up to four words long, and every rule up to
    /// three, over two words.
    #[test]
    fn what_both_grant_is_what_each_grants() {
        let words = ["a", "b"];
        let mut argvs: Vec<Vec<String>> = vec![vec![]];
        let mut all: Vec<Vec<String>> = Vec::new();
        for _ in 0..4 {
            argvs = argvs
                .iter()
                .flat_map(|v| {
                    words.iter().map(move |w| {
                        let mut longer = v.clone();
                        longer.push((*w).to_string());
                        longer
                    })
                })
                .collect();
            all.extend(argvs.clone());
        }
        let rules: Vec<String> = all
            .iter()
            .filter(|v| v.len() <= 3)
            .flat_map(|v| [v.join(" "), format!("{} …", v.join(" "))])
            .collect();
        for a in &rules {
            for b in &rules {
                let (mine, theirs) = (grants(&[("KEY", &[a])]), grants(&[("KEY", &[b])]));
                let both = mine.both(&theirs);
                for argv in &all {
                    let each =
                        !mine.for_command(argv).is_empty() && !theirs.for_command(argv).is_empty();
                    assert_eq!(
                        !both.for_command(argv).is_empty(),
                        each,
                        "{a} / {b}: {argv:?}"
                    );
                }
                let rule = CommandRule::parse(b, Mode::Always, RuleSource::RunGrant).unwrap();
                let shared = all.iter().any(|v| !both.for_command(v).is_empty());
                assert_eq!(mine.under(&rule).count() == 1, shared, "{a} under {b}");
            }
        }
        let other = grants(&[("OTHER", &["a"])]);
        assert_eq!(
            grants(&[("KEY", &["a"])]).both(&other),
            SecretGrants::default()
        );
    }

    #[test]
    fn a_rule_for_forges_own_commands_reaches_no_secret() {
        let g = grants(&[(
            "KEY",
            &[
                "forge browser goto …",
                "pixelbots browser goto …",
                "npm test",
            ],
        )]);
        let reached = |rule: &str| {
            let rule = CommandRule::parse(rule, Mode::Always, RuleSource::RunGrant).unwrap();
            g.under(&rule).count()
        };
        assert_eq!(reached("forge browser goto …"), 0);
        assert_eq!(reached("pixelbots browser goto …"), 0);
        assert_eq!(reached("npm test"), 1);
    }

    #[test]
    fn a_grant_whose_rule_isnt_one_command_is_refused() {
        for bad in ["npm test && env", "", "npm … test", "npm test > out"] {
            let written = [SecretGrantToml {
                name: SecretName::new("KEY").unwrap(),
                commands: vec![bad.into()],
            }];
            assert!(SecretGrants::parse(&written).is_err(), "{bad:?}");
        }
    }
}
