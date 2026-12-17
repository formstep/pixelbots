//! What `/connect` gives a server, kept on this Mac: in the Keychain for
//! your installed Forge, one item a server (`<factory>/mcp/<server>`).
//!
//! It's bound to where the server was when you gave it: its address, or
//! its command line. A server whose entry in `mcp/servers.toml` now says
//! something else gets nothing until you connect it again, so an edited
//! entry can't send your token somewhere new.

use crate::platform::secrets::{Store, StoreError};
use forge_core::config::{McpServer, Reach};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tokio_util::sync::CancellationToken;

/// What's kept for a server.
#[derive(Debug, Serialize, Deserialize)]
struct Kept {
    /// Where it was given for: see [`bound`].
    bound: String,
    given: Given,
}

/// What a server is given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Given {
    /// A remote server's bearer token.
    Token(String),
    /// A local server's variables.
    Values(BTreeMap<String, String>),
    /// An OAuth sign-in, as the SDK keeps it.
    OAuth(String),
}

/// What's kept for a server, as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Given(Given),
    /// Nothing is kept for it.
    Nothing,
    /// It was given for where the server was then, and it's elsewhere now.
    Moved {
        was: String,
    },
}

/// The Keychain item a server's connection is kept in.
pub fn account(factory: &str, server: &McpServer) -> String {
    format!("{factory}/mcp/{}", server.id)
}

/// Where a server is, as what it's given is bound to.
fn bound(server: &McpServer) -> String {
    match &server.reach {
        Reach::Command { command, .. } => command.join(" "),
        Reach::Url { url, .. } => url.clone(),
    }
}

/// What's kept for `server`, if it's still where it was.
pub fn read(store: &Store, account: &str, server: &McpServer) -> Result<Found, StoreError> {
    let Some(text) = store.get(account)? else {
        return Ok(Found::Nothing);
    };
    // Kept by forged in this form; anything else is as good as nothing.
    let Ok(kept) = serde_json::from_str::<Kept>(&text) else {
        return Ok(Found::Nothing);
    };
    if kept.bound != bound(server) {
        return Ok(Found::Moved { was: kept.bound });
    }
    remember(store, &kept.given);
    Ok(Found::Given(kept.given))
}

fn text(server: &McpServer, given: Given) -> Result<String, StoreError> {
    let kept = Kept {
        bound: bound(server),
        given,
    };
    serde_json::to_string(&kept).map_err(|e| StoreError::File(e.into()))
}

/// Keep `given` for `server`, where it is now.
pub fn write(
    store: &Store,
    account: &str,
    server: &McpServer,
    given: Given,
) -> Result<(), StoreError> {
    remember(store, &given);
    store.set(account, &text(server, given)?)
}

/// Each value a server is given is redacted like any secret (spec §16.2):
/// what a server says back is shown to bots.
fn remember(store: &Store, given: &Given) {
    match given {
        Given::Token(token) => store.remember(token),
        Given::Values(values) => values.values().for_each(|v| store.remember(v)),
        Given::OAuth(text) => {
            let kept: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
            for token in ["access_token", "refresh_token"] {
                if let Some(value) = kept["token_response"][token].as_str() {
                    store.remember(value);
                }
            }
        }
    }
}

/// What an OAuth sign-in is kept for, which decides what saving it does.
#[derive(Debug, Clone)]
pub enum Keeping {
    /// You're signing in: what comes is kept, unless the sign-in was given
    /// up by then (the token), by `/disconnect` or another `/connect`.
    SignIn(CancellationToken),
    /// It's used, and refreshed as it runs out: what comes only replaces
    /// what's kept, so a refresh that runs into `/disconnect` keeps
    /// nothing.
    Refresh,
}

/// A server's OAuth sign-in, as forge-mcp keeps and refreshes it: bound to
/// the server's address like the rest.
#[derive(Debug)]
pub struct OAuthKept {
    pub store: Store,
    pub account: String,
    pub server: McpServer,
    pub keeping: Keeping,
}

impl forge_mcp::Credentials for OAuthKept {
    fn key(&self) -> &str {
        &self.account
    }

    fn load(&self) -> Result<Option<String>, String> {
        match read(&self.store, &self.account, &self.server).map_err(|e| e.to_string())? {
            Found::Given(Given::OAuth(text)) => Ok(Some(text)),
            Found::Given(_) | Found::Nothing | Found::Moved { .. } => Ok(None),
        }
    }

    fn save(&self, value: &str) -> Result<(), String> {
        let given = Given::OAuth(value.to_string());
        remember(&self.store, &given);
        let text = text(&self.server, given).map_err(|e| e.to_string())?;
        let (kept, gone) = match &self.keeping {
            Keeping::SignIn(given_up) => (
                self.store
                    .set_if(&self.account, &text, || Ok(!given_up.is_cancelled())),
                "the sign-in was given up",
            ),
            Keeping::Refresh => (
                self.store.replace(&self.account, &text),
                "it was disconnected",
            ),
        };
        match kept {
            Ok(true) => Ok(()),
            Ok(false) => Err(gone.into()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn clear(&self) -> Result<(), String> {
        self.store.delete(&self.account).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::config::{Auth, Instances};
    use forge_core::ids::Slug;
    use forge_mcp::Credentials as _;

    fn server(url: &str) -> McpServer {
        McpServer {
            id: Slug::new("docs").expect("a slug"),
            reach: Reach::Url {
                url: url.into(),
                auth: Auth::OAuth,
            },
            env: Vec::new(),
            instances: Instances::Shared,
        }
    }

    #[test]
    fn what_a_server_is_given_is_kept_for_where_it_is() {
        let home = tempfile::tempdir().expect("a home");
        let store = Store::files(home.path());
        let here = server("https://docs.example/mcp");
        let account = account("acme", &here);
        assert_eq!(account, "acme/mcp/docs");
        assert_eq!(read(&store, &account, &here).expect("read"), Found::Nothing);
        let token = Given::Token("tok_kept_for_docs".into());
        write(&store, &account, &here, token.clone()).expect("kept");
        assert_eq!(
            read(&store, &account, &here).expect("read"),
            Found::Given(token)
        );
        let elsewhere = server("https://docs.example.evil/mcp");
        assert_eq!(
            read(&store, &account, &elsewhere).expect("read"),
            Found::Moved {
                was: "https://docs.example/mcp".into()
            }
        );
        assert!(store.seen().contains(&"tok_kept_for_docs".to_string()));
    }

    #[test]
    fn an_oauth_sign_in_is_given_only_where_it_was_made() {
        let home = tempfile::tempdir().expect("a home");
        let store = Store::files(home.path());
        let here = server("https://docs.example/mcp");
        let kept = OAuthKept {
            store: store.clone(),
            account: account("acme", &here),
            server: here,
            keeping: Keeping::SignIn(CancellationToken::new()),
        };
        let sign_in = r#"{"client_id":"c","token_response":{"access_token":"at_kept_1","token_type":"bearer","refresh_token":"rt_kept_1"}}"#;
        kept.save(sign_in).expect("saved");
        assert_eq!(kept.load().expect("loaded").as_deref(), Some(sign_in));
        for value in ["at_kept_1", "rt_kept_1"] {
            assert!(store.seen().contains(&value.to_string()), "{value}");
        }
        let moved = OAuthKept {
            server: server("https://other.example/mcp"),
            ..kept
        };
        assert_eq!(moved.load().expect("loaded"), None);
        moved.clear().expect("cleared");
        assert_eq!(
            read(&store, &moved.account, &moved.server).expect("read"),
            Found::Nothing
        );
    }

    /// A refresh replaces the sign-in that's kept; once `/disconnect`
    /// forgot it, a refresh under way keeps nothing.
    #[test]
    fn a_refresh_after_a_disconnect_keeps_nothing() {
        let home = tempfile::tempdir().expect("a home");
        let store = Store::files(home.path());
        let here = server("https://docs.example/mcp");
        let account = account("acme", &here);
        let kept = |keeping| OAuthKept {
            store: store.clone(),
            account: account.clone(),
            server: here.clone(),
            keeping,
        };
        let signing_in = kept(Keeping::SignIn(CancellationToken::new()));
        let refreshing = kept(Keeping::Refresh);
        let token = |n: u8| {
            format!(
                r#"{{"client_id":"c","token_response":{{"access_token":"at_refresh_{n}","token_type":"bearer"}}}}"#
            )
        };
        let refused = refreshing.save(&token(1)).expect_err("nothing to refresh");
        assert_eq!(refused, "it was disconnected");
        assert_eq!(refreshing.load().expect("loaded"), None);
        signing_in.save(&token(2)).expect("signed in");
        refreshing.save(&token(3)).expect("refreshed");
        assert_eq!(refreshing.load().expect("loaded"), Some(token(3)));
        store.delete(&account).expect("disconnected");
        refreshing.save(&token(4)).expect_err("disconnected");
        assert_eq!(read(&store, &account, &here).expect("read"), Found::Nothing);
    }
}
