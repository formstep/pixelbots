//! Your GitHub token for a factory (spec §16.2).
//!
//! It's kept in the secrets store as `<factory>/github-token`. A secret a
//! bot is granted is named in capitals, digits and `_`, so none is this one,
//! even where the store doesn't tell case apart: on APFS, the files store's
//! `acme/GITHUB` is `acme/github`.
//!
//! It's kept bound to the address it was given for, and goes to no other.

use crate::platform::secrets::{Store, StoreError};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    api: String,
    token: String,
}

/// The item the token of `factory` is kept in.
pub fn account(factory: &str) -> String {
    format!("{factory}/github-token")
}

/// The token kept for `factory`, if it was given for `api`.
pub fn read(store: &Store, factory: &str, api: &str) -> Result<Option<String>, StoreError> {
    let Some(text) = store.get(&account(factory))? else {
        return Ok(None);
    };
    // Kept by forged in this form; anything else is as good as nothing.
    let Ok(kept) = serde_json::from_str::<Kept>(&text) else {
        return Ok(None);
    };
    store.remember(&kept.token);
    Ok((kept.api == api).then_some(kept.token))
}

/// Keep `token` for `factory`, given for `api`.
pub fn write(store: &Store, factory: &str, api: &str, token: &str) -> Result<(), StoreError> {
    store.remember(token);
    let kept = Kept {
        api: api.into(),
        token: token.into(),
    };
    let text = serde_json::to_string(&kept).map_err(|e| StoreError::File(e.into()))?;
    store.set(&account(factory), &text)
}

pub fn delete(store: &Store, factory: &str) -> Result<(), StoreError> {
    store.delete(&account(factory))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_goes_only_where_it_was_given_for() {
        let home = tempfile::tempdir().expect("a home");
        let store = Store::files(home.path());
        let token = "ghp_kept_0123456789";
        assert_eq!(
            read(&store, "acme", "https://api.github.com").ok(),
            Some(None)
        );
        write(&store, "acme", "https://api.github.com", token).expect("kept");
        let read_at = |api| read(&store, "acme", api).expect("read");
        assert_eq!(read_at("https://api.github.com").as_deref(), Some(token));
        assert_eq!(read_at("https://github.example.com/api/v3"), None);
        assert_eq!(
            read(&store, "other", "https://api.github.com").ok(),
            Some(None)
        );
        assert!(!store.redacted(&format!("it was {token}")).contains(token));
        // A bot's secret of any name reads none of it, though the store's
        // folder may not tell case apart.
        for name in ["GITHUB", "GITHUB_TOKEN", "GITHUB_"] {
            assert!(forge_core::secret::SecretName::new(name).is_ok(), "{name}");
            let bots = store.get(&format!("acme/{name}")).expect("read");
            assert_eq!(bots, None, "{name}");
            store.set(&format!("acme/{name}"), "a bot's").expect("set");
        }
        assert_eq!(read_at("https://api.github.com").as_deref(), Some(token));
        delete(&store, "acme").expect("deleted");
        assert_eq!(read_at("https://api.github.com"), None);
    }
}
