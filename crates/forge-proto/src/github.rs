//! GitHub (spec §9, §16.2): `github.connect` and `github.disconnect`.
//!
//! Your token comes in and never goes out: no reply, event or notification
//! carries it. Yours alone; a bot's session can't call them.

use serde::{Deserialize, Serialize};

/// `github.connect`: check `token` can read the folder's repository on
/// GitHub, and keep both on this Mac.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GithubConnectParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// A folder linked on this Mac; the main project's if none.
    #[serde(default)]
    pub folder: Option<String>,
    /// `owner/name`; the one its `origin` remote names on GitHub if none.
    #[serde(default)]
    pub repo: Option<String>,
    pub token: String,
}

/// What `github.connect` connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GithubConnected {
    pub folder: String,
    pub repo: String,
    pub default_branch: String,
}

/// `github.disconnect`: forget the factory's token and its folders'
/// repositories on this Mac.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GithubDisconnectParams {
    #[serde(default)]
    pub factory: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connect_round_trips_and_takes_nothing_unknown() {
        let p = GithubConnectParams {
            factory: None,
            folder: Some("shop".into()),
            repo: Some("acme/shop".into()),
            token: "ghp_x".into(),
        };
        let text = serde_json::to_string(&p).expect("encoded");
        assert_eq!(
            serde_json::from_str::<GithubConnectParams>(&text).ok(),
            Some(p)
        );
        let extra = r#"{"token":"t","api":"https://evil.example"}"#;
        serde_json::from_str::<GithubConnectParams>(extra).expect_err("an address isn't taken");
    }
}
