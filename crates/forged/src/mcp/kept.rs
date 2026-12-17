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
use std::sync::{Mutex, PoisonError};
use tokio_util::sync::CancellationToken;

/// What's kept for a server.
#[derive(Serialize, Deserialize)]
struct Kept {
    /// Where it was given for: see [`bound`].
    bound: String,
    given: Given,
}

/// What a server is given.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Given {
    /// A remote server's bearer token.
    Token(String),
    /// A local server's variables.
    Values(BTreeMap<String, String>),
    /// An OAuth sign-in, as the SDK keeps it.
    OAuth(String),
}

impl std::fmt::Debug for Given {
    /// Without what's secret: the variables' names, no values.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Token(_) => f.write_str("Token([set])"),
            Self::Values(values) => f.debug_tuple("Values").field(&values.keys()).finish(),
            Self::OAuth(_) => f.write_str("OAuth([set])"),
        }
    }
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
    Ok(match store.get(account)? {
        Some(text) => found(store, &text, server),
        None => Found::Nothing,
    })
}

fn found(store: &Store, text: &str, server: &McpServer) -> Found {
    // Kept by forged in this form; anything else is as good as nothing.
    let Ok(kept) = serde_json::from_str::<Kept>(text) else {
        return Found::Nothing;
    };
    if kept.bound != bound(server) {
        return Found::Moved { was: kept.bound };
    }
    remember(store, &kept.given);
    Found::Given(kept.given)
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
            let tokens = &kept["token_response"];
            for value in [
                &tokens["access_token"],
                &tokens["refresh_token"],
                &kept["client_secret"],
            ] {
                if let Some(value) = value.as_str() {
                    store.remember(value);
                }
            }
        }
    }
}

/// What an OAuth sign-in is kept for, which decides what saving it does.
#[derive(Debug)]
pub enum Keeping {
    /// You're signing in: what comes is kept, unless the sign-in was given
    /// up by then (the token), by `/disconnect` or another `/connect`.
    SignIn(CancellationToken),
    /// It's used, and refreshed as it runs out: what comes only replaces,
    /// or removes, the sign-in it was read from, so a refresh that runs into
    /// `/disconnect` keeps nothing, and whatever `/connect` keeps meanwhile
    /// stays.
    Refresh(Read),
}

/// The sign-in last read, as it's kept.
#[derive(Default)]
pub struct Read(Mutex<Option<String>>);

impl std::fmt::Debug for Read {
    /// Without the sign-in.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Read").finish_non_exhaustive()
    }
}

impl Read {
    fn now(&self, text: Option<String>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = text;
    }

    fn last(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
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
        let kept = self
            .store
            .get(&self.account)
            .map_err(|e| e.to_string())?
            .and_then(|text| match found(&self.store, &text, &self.server) {
                Found::Given(Given::OAuth(sign_in)) => Some((text, sign_in)),
                Found::Given(_) | Found::Nothing | Found::Moved { .. } => None,
            });
        let (text, sign_in) = kept.unzip();
        if let Keeping::Refresh(read) = &self.keeping {
            read.now(text);
        }
        Ok(sign_in)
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
            Keeping::Refresh(read) => (
                read.last().map_or(Ok(false), |was| {
                    self.store.replace(&self.account, &was, &text)
                }),
                "it was disconnected, or connected again",
            ),
        };
        match kept {
            Ok(true) => Ok(()),
            Ok(false) => Err(gone.into()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn clear(&self) -> Result<(), String> {
        match &self.keeping {
            // What's there isn't this sign-in's.
            Keeping::SignIn(_) => Ok(()),
            Keeping::Refresh(read) => read
                .last()
                .map_or(Ok(()), |was| self.store.delete_if(&self.account, &was))
                .map_err(|e| e.to_string()),
        }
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
        let sign_in = r#"{"client_id":"c","client_secret":"cs_kept_1","token_response":{"access_token":"at_kept_1","token_type":"bearer","refresh_token":"rt_kept_1"}}"#;
        kept.save(sign_in).expect("saved");
        assert_eq!(kept.load().expect("loaded").as_deref(), Some(sign_in));
        for value in ["at_kept_1", "rt_kept_1", "cs_kept_1"] {
            assert!(store.seen().contains(&value.to_string()), "{value}");
        }
        let moved = OAuthKept {
            server: server("https://other.example/mcp"),
            ..kept
        };
        assert_eq!(moved.load().expect("loaded"), None);
    }

    /// Nothing kept is in what's logged of it.
    #[test]
    fn what_a_server_is_given_isnt_in_its_debug_text() {
        let home = tempfile::tempdir().expect("a home");
        let here = server("https://docs.example/mcp");
        let read = Read::default();
        read.now(Some("tok_kept_for_docs".into()));
        let kept = OAuthKept {
            store: Store::files(home.path()),
            account: account("acme", &here),
            server: here,
            keeping: Keeping::Refresh(read),
        };
        let values = BTreeMap::from([("KEY".to_string(), "tok_kept_for_docs".to_string())]);
        let token = || "tok_kept_for_docs".to_string();
        let given = [
            Given::Token(token()),
            Given::Values(values),
            Given::OAuth(token()),
        ];
        let text = format!("{kept:?} {given:?}");
        assert!(text.contains("KEY"), "{text}");
        assert!(!text.contains("tok_kept_for_docs"), "{text}");
    }

    /// A refresh replaces the sign-in it read, and the SDK takes back one
    /// made where the server no longer signs you in; once `/disconnect` or
    /// `/connect` came between, neither does anything.
    #[test]
    fn a_refresh_after_a_disconnect_or_another_connect_changes_nothing() {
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
        let refreshing = kept(Keeping::Refresh(Read::default()));
        let token = |n: u8| {
            format!(
                r#"{{"client_id":"c","token_response":{{"access_token":"at_refresh_{n}","token_type":"bearer"}}}}"#
            )
        };
        let refused = refreshing.save(&token(1)).expect_err("nothing to refresh");
        assert_eq!(refused, "it was disconnected, or connected again");
        assert_eq!(refreshing.load().expect("loaded"), None);
        signing_in.save(&token(2)).expect("signed in");
        refreshing.save(&token(3)).expect_err("not the one it read");
        assert_eq!(refreshing.load().expect("loaded"), Some(token(2)));
        refreshing.save(&token(3)).expect("refreshed");
        assert_eq!(refreshing.load().expect("loaded"), Some(token(3)));
        store.delete(&account).expect("disconnected");
        refreshing.save(&token(4)).expect_err("disconnected");
        assert_eq!(read(&store, &account, &here).expect("read"), Found::Nothing);

        for since in [Given::OAuth(token(6)), Given::Token("tok_since".into())] {
            signing_in.save(&token(5)).expect("signed in");
            refreshing.load().expect("loaded");
            write(&store, &account, &here, since.clone()).expect("connected again");
            refreshing.save(&token(7)).expect_err("connected again");
            refreshing.clear().expect("nothing of its own to take back");
            assert_eq!(
                read(&store, &account, &here).expect("read"),
                Found::Given(since)
            );
        }
        signing_in.save(&token(8)).expect("signed in");
        refreshing.load().expect("loaded");
        refreshing.clear().expect("taken back");
        assert_eq!(read(&store, &account, &here).expect("read"), Found::Nothing);
    }
}
