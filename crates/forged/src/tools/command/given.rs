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
        if line.segments.iter().any(|seg| is_forge(&seg.argv)) {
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

    /// The first secret given that isn't among `named`, the ones an ask
    /// named: your answer to that ask doesn't give it.
    pub fn unnamed(&self, named: &[String]) -> Option<SecretName> {
        let mut given = self.names().into_iter();
        given.find(|name| !named.iter().any(|n| n == name.as_str()))
    }

    /// The commands of `line` that are given a secret, as an ask shows them.
    pub fn commands(&self, line: &CommandLine) -> Vec<String> {
        line.segments
            .iter()
            .zip(&self.0)
            .filter(|(_, names)| !names.is_empty())
            .map(|(seg, _)| seg.argv.join(" "))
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
                let command = seg.argv.join(" ");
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
    fn a_secret_its_ask_didnt_name_is_found_beside_one_it_did() {
        let both = ["DATABASE_URL", "STRIPE_TEST_KEY"].map(|name| SecretGrantToml {
            name: SecretName::new(name).unwrap(),
            commands: vec!["npm test".into()],
        });
        let grants = SecretGrants::parse(&both).unwrap();
        let given = Given::new(&grants, &parse("npm test").unwrap());
        let unnamed = |named: &[&str]| {
            let named: Vec<String> = named.iter().map(ToString::to_string).collect();
            given.unnamed(&named).map(|name| name.to_string())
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
        assert_eq!(Given::default().unnamed(&[]), None);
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
