//! The secrets an ask told you its commands would be given (spec §16.2):
//! your answer gives each command those and no others.

use crate::tools::command::Given;
use forge_core::approval::AskTarget;
use forge_core::command::{CommandLine, parse};
use forge_core::permissions::{CommandRule, Mode, RuleError, RuleSource, suggest_rule};
use forge_core::secret::{SecretGrants, SecretName};

/// The commands of an asked line, each with the secrets the ask named for
/// it. A name told for one says nothing of the next.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told(Vec<(Vec<String>, Vec<SecretName>)>);

impl Told {
    /// For `line`, whose commands are `given` these, in their order.
    pub fn new(line: &CommandLine, given: &[Vec<SecretName>]) -> Self {
        let each = line.segments.iter().enumerate().map(|(i, seg)| {
            let names = given.get(i).cloned().unwrap_or_default();
            (seg.words.clone(), names)
        });
        Self(each.collect())
    }

    /// By an ask as it's stored. One that isn't about a command, or whose
    /// line can't be read, told of none.
    pub fn by(target: &AskTarget) -> Self {
        let AskTarget::Command { line, given, .. } = target else {
            return Self::default();
        };
        parse(line).map_or_else(
            |_unreadable| Self::default(),
            |line| Self::new(&line, given),
        )
    }

    /// The commands that are given a secret, each with its place in the
    /// line and its names.
    pub fn given(&self) -> impl Iterator<Item = (usize, &[String], &[SecretName])> {
        let given = self.0.iter().enumerate();
        let given = given.filter(|(_, (_, names))| !names.is_empty());
        given.map(|(i, (argv, names))| (i, argv.as_slice(), names.as_slice()))
    }

    /// Whether the line is one command.
    pub fn is_one_command(&self) -> bool {
        self.0.len() == 1
    }

    /// A secret that a command of `line` is `given` and that you weren't
    /// told of for that very command, if there's one.
    pub fn leaves_out(&self, line: &CommandLine, given: &Given) -> Option<SecretName> {
        given.each(line).find_map(|(argv, names)| {
            let told = self.0.iter().find(|(asked, _)| asked == argv);
            let told = told.map_or(&[][..], |(_, names)| names);
            names.iter().find(|name| !told.contains(name)).cloned()
        })
    }
}

/// The secrets a bot's commands are granted, and the ones an ask told you
/// of: no rule is kept that would give another to a later command without
/// asking.
#[derive(Debug, Clone, Copy)]
pub struct Gives<'a> {
    pub grants: &'a SecretGrants,
    pub told: &'a Told,
}

impl Gives<'_> {
    /// A secret that `rule` would give to a command it covers, and that
    /// you weren't told of for each command the rule is kept for, if
    /// there's one. Another command of the line may be covered too, and
    /// given it: the rule isn't kept for that one.
    pub fn unnamed_under(&self, rule: &str) -> Result<Option<SecretName>, RuleError> {
        let covers = CommandRule::parse(rule, Mode::Always, RuleSource::RunGrant)?;
        let kept_for: Vec<&[SecretName]> = self
            .told
            .0
            .iter()
            .filter(|(argv, _)| suggest_rule(argv).as_deref() == Some(rule))
            .map(|(_, names)| names.as_slice())
            .collect();
        let told = |name: &SecretName| {
            !kept_for.is_empty() && kept_for.iter().all(|names| names.contains(name))
        };
        let mut given = self.grants.under(&covers);
        Ok(given.find(|name| !told(name)).cloned())
    }

    /// Why `rules` can't be kept for `line`, if they would give a secret
    /// the ask didn't name: in Forge's words, with the factory's name of it.
    pub(super) fn refuses(&self, line: &CommandLine, rules: &[String]) -> Option<String> {
        let given = Given::new(self.grants, line);
        if let Some(name) = self.told.leaves_out(line, &given) {
            return Some(format!(
                "the command would now be given the secret `{name}`, which the card didn't name"
            ));
        }
        rules
            .iter()
            .find_map(|rule| match self.unnamed_under(rule) {
                Ok(None) => None,
                Ok(Some(name)) => Some(format!(
                    "a rule for it would also let commands run with the secret `{name}`, which \
                     this one isn't given"
                )),
                Err(_unreadable) => Some("no rule can say it".into()),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::secret::SecretGrantToml;

    /// `KEY` for `commands`.
    fn key(commands: &[&str]) -> SecretGrants {
        SecretGrants::parse(&[SecretGrantToml {
            name: SecretName::new("KEY").unwrap(),
            commands: commands.iter().map(ToString::to_string).collect(),
        }])
        .unwrap()
    }

    /// What an ask about `line` tells you under `grants`.
    fn told(line: &str, grants: &SecretGrants) -> Told {
        let line = parse(line).unwrap();
        Told::new(&line, &Given::new(grants, &line).by_command())
    }

    #[test]
    fn a_secret_told_for_one_command_isnt_for_another() {
        let told = told("env && npm test", &key(&["env"]));
        let now = key(&["env", "npm test", "npm test -v"]);
        let left_out = |line: &str| {
            let line = parse(line).unwrap();
            told.leaves_out(&line, &Given::new(&now, &line)).is_some()
        };
        for fine in ["env", "env ; ls", "npm run build"] {
            assert!(!left_out(fine), "{fine}");
        }
        for not in [
            "env && npm test",
            "npm test",
            "npm test -v",
            "ls ; npm test",
        ] {
            assert!(left_out(not), "{not}");
        }
        let edited = parse("env").unwrap();
        let given = Given::new(&now, &edited);
        assert!(
            Told::default().leaves_out(&edited, &given).is_some(),
            "nothing was told"
        );
    }

    /// A prefix rule covers the plain command too: that one's secret, named
    /// beside it, isn't the one's the rule is kept for.
    #[test]
    fn a_rule_gives_only_what_each_command_its_kept_for_is_given() {
        let grants = key(&["npm test", "npm test --live"]);
        let unnamed = |line: &str, rule: &str| {
            let told = told(line, &grants);
            let gives = Gives {
                grants: &grants,
                told: &told,
            };
            gives.unnamed_under(rule).unwrap().is_some()
        };
        assert!(!unnamed("npm test", "npm test"));
        assert!(!unnamed("npm test --live", "npm test …"));
        assert!(!unnamed("npm run build", "npm run build"));
        for line in [
            "npm test --watch",
            "npm test && npm test --watch",
            "npm test --live && npm test --watch",
        ] {
            assert!(unnamed(line, "npm test …"), "{line}");
        }
        assert!(unnamed("npm test", "npm test …"), "kept for no command");
    }

    #[test]
    fn a_stored_ask_tells_what_its_commands_were_given() {
        let target = |line: &str| AskTarget::Command {
            line: line.into(),
            asking: Vec::new(),
            cwd: "/p".into(),
            given: vec![Vec::new(), vec![SecretName::new("KEY").unwrap()]],
        };
        let stored = Told::by(&target("ls ; env"));
        let given: Vec<_> = stored.given().map(|(_, argv, _)| argv.join(" ")).collect();
        assert_eq!(given, ["env"]);
        assert!(!stored.is_one_command());
        assert_eq!(Told::by(&target("env 'unclosed")), Told::default());
    }

    #[test]
    fn a_secret_its_ask_didnt_name_is_found_beside_one_it_did() {
        let both = ["DATABASE_URL", "STRIPE_TEST_KEY"].map(|name| SecretGrantToml {
            name: SecretName::new(name).unwrap(),
            commands: vec!["npm test".into()],
        });
        let line = parse("npm test").unwrap();
        let given = Given::new(&SecretGrants::parse(&both).unwrap(), &line);
        let unnamed = |named: &[&str]| {
            let named = named.iter().map(|n| SecretName::new(*n).unwrap());
            let told = Told::new(&line, &[named.collect()]);
            let left_out = told.leaves_out(&line, &given);
            left_out.map(|name| name.to_string())
        };
        assert_eq!(unnamed(&[]).as_deref(), Some("DATABASE_URL"));
        assert_eq!(
            unnamed(&["DATABASE_URL"]).as_deref(),
            Some("STRIPE_TEST_KEY")
        );
        assert_eq!(
            unnamed(&["STRIPE_TEST_KEY"]).as_deref(),
            Some("DATABASE_URL")
        );
        assert_eq!(unnamed(&["STRIPE_TEST_KEY", "DATABASE_URL"]), None);
        let nothing = Told::default().leaves_out(&line, &Given::default());
        assert_eq!(nothing, None);
    }
}
