//! The secrets a command line is given (spec §16.2, ADR 8): each command
//! gets the secrets its bot's `bot.toml` grants to it, in its own
//! environment, and no other command of the line does. The bot sees their
//! names, never their values.

use crate::platform::secrets::Store;
use forge_core::browser::is_forge;
use forge_core::command::CommandLine;
use forge_core::ids::Slug;
use forge_core::secret::{SecretGrants, SecretName};
use std::collections::BTreeSet;

/// For each command of a line, in order, the secrets it's given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Given(Vec<Vec<SecretName>>);

/// What a command is given: each secret's name and value, for its
/// environment.
pub type Values = Vec<Vec<(String, String)>>;

/// Where a factory's secret is kept: `acme/STRIPE_TEST_KEY`.
pub fn account(factory: &Slug, name: &SecretName) -> String {
    format!("{factory}/{name}")
}

impl Given {
    /// What `grants` gives the commands of `line`. A `forge browser` line
    /// is given nothing: forged runs it itself.
    pub fn new(grants: &SecretGrants, line: &CommandLine) -> Self {
        if line.segments.iter().any(|seg| is_forge(seg.command())) {
            return Self::default();
        }
        Self(grants.for_line(line))
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Vec::is_empty)
    }

    /// Every secret given, each once, by name.
    pub fn names(&self) -> Vec<SecretName> {
        let all: BTreeSet<&SecretName> = self.0.iter().flatten().collect();
        all.into_iter().cloned().collect()
    }

    /// The secrets of each command, in their order; none at all if no
    /// command is given one.
    pub fn by_command(&self) -> Vec<Vec<SecretName>> {
        if self.is_empty() {
            return Vec::new();
        }
        self.0.clone()
    }

    /// The secrets of each command, in their order, one for each command
    /// of the line it was made for.
    pub fn by_segment(&self) -> impl Iterator<Item = &[SecretName]> {
        self.0.iter().map(Vec::as_slice)
    }

    /// The commands of `line`, each with its secrets: its words as written.
    pub fn each<'a>(
        &'a self,
        line: &'a CommandLine,
    ) -> impl Iterator<Item = (&'a [String], &'a [SecretName])> {
        let commands = line.segments.iter().zip(&self.0);
        commands.map(|(seg, names)| (seg.words.as_slice(), names.as_slice()))
    }

    /// The commands of `line` that are given a secret, as an ask shows them.
    pub fn commands(&self, line: &CommandLine) -> Vec<String> {
        self.each(line)
            .filter(|(_, names)| !names.is_empty())
            .map(|(argv, _)| argv.join(" "))
            .collect()
    }

    /// The values to give, read from `store` now. A secret that isn't set
    /// here, or can't be read, stops the line: the error is what the bot is
    /// told, by name.
    pub fn values(
        &self,
        store: &Store,
        factory: &Slug,
        line: &CommandLine,
    ) -> Result<Values, String> {
        let mut values = Vec::with_capacity(self.0.len());
        for (seg, names) in line.segments.iter().zip(&self.0) {
            let mut vars = Vec::with_capacity(names.len());
            for name in names {
                let command = seg.words.join(" ");
                match store.get(&account(factory, name)) {
                    Ok(Some(value)) => vars.push((name.to_string(), value)),
                    Ok(None) => {
                        return Err(format!(
                            "Nothing was run: `{command}` is given the secret `{name}`, which \
                             isn't set on this Mac. Ask for it to be set on the Secrets page \
                             (/secrets)."
                        ));
                    }
                    Err(e) => {
                        return Err(format!(
                            "Nothing was run: `{command}` is given the secret `{name}`, which \
                             can't be read here ({e})."
                        ));
                    }
                }
            }
            values.push(vars);
        }
        Ok(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::command::parse;
    use forge_core::secret::SecretGrantToml;

    fn grants() -> SecretGrants {
        SecretGrants::parse(&[SecretGrantToml {
            name: SecretName::new("STRIPE_TEST_KEY").unwrap(),
            commands: vec!["npm test".into()],
        }])
        .unwrap()
    }

    #[test]
    fn only_the_granted_command_gets_the_value_and_a_missing_one_stops_the_line() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::files(home.path());
        let acme = Slug::new("acme").unwrap();
        let line = parse("npm test && env").unwrap();
        let given = Given::new(&grants(), &line);
        assert_eq!(given.commands(&line), vec!["npm test"]);
        assert_eq!(
            given.names(),
            vec![SecretName::new("STRIPE_TEST_KEY").unwrap()]
        );
        let missing = given.values(&store, &acme, &line).unwrap_err();
        assert!(
            missing.contains("`STRIPE_TEST_KEY`, which isn't set on this Mac"),
            "{missing}"
        );
        assert!(!missing.contains("sk_test"), "{missing}");
        store.set("acme/STRIPE_TEST_KEY", "sk_test_123").unwrap();
        assert_eq!(
            given.values(&store, &acme, &line).unwrap(),
            vec![
                vec![("STRIPE_TEST_KEY".to_string(), "sk_test_123".to_string())],
                vec![]
            ]
        );
        // Another factory's secret of the same name isn't this one.
        let other = Slug::new("other").unwrap();
        given.values(&store, &other, &line).unwrap_err();
        let none = Given::new(&grants(), &parse("env").unwrap());
        assert!(none.is_empty());
    }

    #[test]
    fn a_browser_command_is_given_nothing_whatever_is_granted() {
        let granted = [SecretGrantToml {
            name: SecretName::new("STRIPE_TEST_KEY").unwrap(),
            commands: vec!["forge browser goto …".into()],
        }];
        let grants = SecretGrants::parse(&granted).unwrap();
        let line = parse("forge browser goto http://localhost:3000").unwrap();
        assert!(Given::new(&grants, &line).is_empty());
    }

    #[test]
    fn a_secret_that_cant_be_read_stops_the_line() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::files(home.path());
        // A folder where its value would be: there, but not a value.
        std::fs::create_dir_all(home.path().join("secrets/acme/STRIPE_TEST_KEY")).unwrap();
        let acme = Slug::new("acme").unwrap();
        let line = parse("npm test").unwrap();
        let refused = Given::new(&grants(), &line)
            .values(&store, &acme, &line)
            .unwrap_err();
        assert!(
            refused.starts_with(
                "Nothing was run: `npm test` is given the secret `STRIPE_TEST_KEY`, which can't \
                 be read here"
            ),
            "{refused}"
        );
    }
}
