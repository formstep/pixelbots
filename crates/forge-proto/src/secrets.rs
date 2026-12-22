//! Secrets (spec §16.2): `secret.list`, `secret.set` and `secret.delete`,
//! for the secrets a factory's files name. Values come in and never go
//! out: no reply, event or notification carries one.

use serde::{Deserialize, Serialize};

/// `secret.set`: keep a value for one of the factory's secrets on this Mac,
/// replacing the one there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretSetParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// e.g. `STRIPE_TEST_KEY`
    pub name: String,
    pub value: String,
}

/// `secret.delete`: remove this Mac's value for one of the factory's
/// secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretNameParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub name: String,
}

/// A secret the factory's files name, never its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretInfo {
    pub name: String,
    /// Whether a value is set on this Mac.
    pub set: bool,
    /// Where this Mac keeps values: `keychain`, or `file` for a daemon
    /// with a home of its own.
    pub store: String,
    /// The bots whose commands are given it, each with those commands'
    /// rules.
    pub used_by: Vec<SecretUse>,
    /// When a command was last given it.
    pub last_used_ms: Option<i64>,
}

/// A bot's commands that are given a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretUse {
    pub bot: String,
    /// Command rules: exact words, or a prefix ending in `…`.
    pub commands: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use serde_json::json;

    #[test]
    fn a_secret_is_set_by_name_and_listed_without_its_value() {
        on_the_wire(
            &SecretSetParams {
                factory: Some("acme".into()),
                name: "NPM_TOKEN".into(),
                value: "s3cret".into(),
            },
            &json!({ "factory": "acme", "name": "NPM_TOKEN", "value": "s3cret" }),
        );
        on_the_wire(
            &SecretNameParams {
                factory: None,
                name: "NPM_TOKEN".into(),
            },
            &json!({ "factory": null, "name": "NPM_TOKEN" }),
        );
        refused::<SecretSetParams>(json!({ "name": "NPM_TOKEN" }));
        refused::<SecretSetParams>(json!({ "name": "A", "value": "b", "store": "file" }));
        refused::<SecretNameParams>(json!({ "name": "A", "value": "b" }));
        let listed = SecretInfo {
            name: "NPM_TOKEN".into(),
            set: true,
            store: "the login keychain".into(),
            used_by: vec![SecretUse {
                bot: "developer".into(),
                commands: vec!["npm publish".into()],
            }],
            last_used_ms: Some(9),
        };
        let wire = json!({
            "name": "NPM_TOKEN", "set": true, "store": "the login keychain",
            "used_by": [{ "bot": "developer", "commands": ["npm publish"] }],
            "last_used_ms": 9,
        });
        on_the_wire(&listed, &wire);
        // A reply that carried a value wouldn't read: there's no field for one.
        let mut leaking = wire;
        leaking["value"] = json!("s3cret");
        refused::<SecretInfo>(leaking);
    }
}
