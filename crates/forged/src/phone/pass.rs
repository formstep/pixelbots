//! The relay's pass in the secret store (docs/spec-relay.md §3.8, §4.1):
//! what you typed to let this Mac open its place at a relay.
//!
//! It's kept with the address it was typed for and given for no other, so
//! that naming another relay never hands it this one's pass. When to ask for
//! it, and what a relay says to it, is for the pairing and the link. The
//! store blocks, so call this off the async runtime.

use crate::platform::secrets::{Store, StoreError};
use forge_phone::relay::{Hex, Pass, RelayAddress};

/// Where it's kept, as `<relay> <pass>`. The `-` keeps it apart from a bot's
/// secret, as for the Mac's keys.
const PASS: &str = "phone/relay-pass";

/// What was typed is no pass. It isn't repeated, as it may nearly be one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a relay's pass is 64 characters, each 0 to 9 or a to f")]
pub(super) struct NotAPass;

/// Why the kept pass can't be used. What the store holds is never in it, as
/// it goes to the log.
#[derive(Debug, thiserror::Error)]
pub(super) enum Unusable {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("the secret `{PASS}` isn't a relay's pass; type the pass again")]
    Malformed,
}

/// The pass in what you typed or pasted. The relay knows it by its
/// characters, so it's taken in the one spelling it's given out in.
pub(super) fn typed(text: &str) -> Result<Pass, NotAPass> {
    Hex::parse(text.trim()).map(Pass).ok_or(NotAPass)
}

/// Keep `pass` for `relay`, in place of the one that was there.
pub(super) fn keep(store: &Store, relay: &RelayAddress, pass: &Pass) -> Result<(), StoreError> {
    let pass = pass.0.to_string();
    // What's kept has the address too, and the pass alone is the secret.
    store.remember(&pass);
    // Not written over: a file keeps the mode it has.
    forget(store)?;
    store.set(PASS, &format!("{relay} {pass}"))
}

/// The pass kept for `relay`. `None`: you have to type it.
pub(super) fn read(store: &Store, relay: &RelayAddress) -> Result<Option<Pass>, Unusable> {
    let Some(kept) = store.get(PASS)? else {
        return Ok(None);
    };
    let (its, pass) = kept.split_once(' ').ok_or(Unusable::Malformed)?;
    store.remember(pass);
    let its: RelayAddress = its.parse().map_err(|_no_address| Unusable::Malformed)?;
    let pass = Hex::parse(pass).map(Pass).ok_or(Unusable::Malformed)?;
    Ok((its == *relay).then_some(pass))
}

/// Delete it, whichever relay it's for.
pub(super) fn forget(store: &Store) -> Result<(), StoreError> {
    store.delete(PASS)
}

/// Every store here is of files in a temporary folder, and every pass is
/// made up.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::command::given;
    use forge_core::ids::Slug;
    use forge_core::secret::SecretName;
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;
    use tempfile::TempDir;

    const ONE: Pass = Pass(Hex([0xa1; 32]));
    const OTHER: Pass = Pass(Hex([0xb2; 32]));

    fn relay() -> RelayAddress {
        "relay.example".parse().unwrap()
    }

    fn store() -> (TempDir, Store) {
        let home = tempfile::tempdir().unwrap();
        let store = Store::files(home.path());
        (home, store)
    }

    fn file(home: &TempDir) -> PathBuf {
        home.path().join("secrets").join(PASS)
    }

    #[test]
    fn a_pass_is_kept_read_replaced_and_deleted() {
        let (home, store) = store();
        assert_eq!(read(&store, &relay()).unwrap(), None);
        for pass in [ONE, OTHER] {
            keep(&store, &relay(), &pass).unwrap();
            let after_a_restart = Store::files(home.path());
            assert_eq!(read(&after_a_restart, &relay()).unwrap(), Some(pass));
        }
        forget(&store).unwrap();
        assert_eq!(read(&store, &relay()).unwrap(), None);
        assert!(!file(&home).exists());
        forget(&store).unwrap();
    }

    /// Whoever runs the other one would have it.
    #[test]
    fn a_pass_is_never_given_for_another_relay() {
        let (_home, store) = store();
        keep(&store, &relay(), &ONE).unwrap();
        for other in ["other.example", "relay.example:8443", "a.relay.example"] {
            let other: RelayAddress = other.parse().unwrap();
            assert_eq!(read(&store, &other).unwrap(), None, "{other}");
        }
        assert_eq!(read(&store, &relay()).unwrap(), Some(ONE), "and it's kept");
        let other = "other.example".parse().unwrap();
        keep(&store, &other, &OTHER).unwrap();
        assert_eq!(read(&store, &relay()).unwrap(), None);
        assert_eq!(read(&store, &other).unwrap(), Some(OTHER));
    }

    #[test]
    fn what_was_typed_is_a_pass_in_its_one_spelling() {
        let good = ONE.0.to_string();
        assert_eq!(typed(&format!("  {good}\n")), Ok(ONE));
        for bad in [
            "",
            &good[..63],
            &format!("{good}a"),
            &good.to_uppercase(),
            &good.replacen('a', "g", 1),
            &format!("{} {}", &good[..32], &good[32..]),
            &format!("Bearer {good}"),
        ] {
            assert_eq!(typed(bad), Err(NotAPass), "{bad:?}");
        }
    }

    #[test]
    fn what_isnt_a_pass_is_refused_and_left_as_it_is() {
        let (_home, store) = store();
        let pass = ONE.0.to_string();
        for bad in [
            pass.clone(),
            format!("relay.example {}", &pass[..63]),
            format!("relay.example {}", pass.to_uppercase()),
            format!("relay.example  {pass}"),
            format!("relay.example {pass} {pass}"),
            format!("https://relay.example {pass}"),
        ] {
            store.set(PASS, &bad).unwrap();
            let refused = read(&store, &relay()).unwrap_err();
            assert!(matches!(refused, Unusable::Malformed), "{bad}");
            assert!(!format!("{refused:?} {refused}").contains(&pass[..32]));
            assert_eq!(store.get(PASS).unwrap(), Some(bad));
        }
        keep(&store, &relay(), &ONE).unwrap();
        assert_eq!(read(&store, &relay()).unwrap(), Some(ONE), "typed again");
    }

    #[test]
    fn a_store_that_cant_be_read_isnt_one_without_a_pass() {
        let (home, store) = store();
        std::fs::create_dir_all(file(&home)).unwrap();
        let refused = read(&store, &relay());
        assert!(matches!(refused, Err(Unusable::Store(_))));
        forget(&store).unwrap_err();
        keep(&store, &relay(), &ONE).unwrap_err();
    }

    #[test]
    fn its_file_is_private_also_in_place_of_one_that_wasnt() {
        let (home, store) = store();
        for pass in [ONE, OTHER] {
            keep(&store, &relay(), &pass).unwrap();
            let is = std::fs::metadata(file(&home)).unwrap();
            assert_eq!(is.permissions().mode() & 0o777, 0o600);
            std::fs::set_permissions(file(&home), Permissions::from_mode(0o644)).unwrap();
        }
    }

    /// A factory may be called `phone`, and a Mac's files don't tell `PASS`
    /// from `pass`.
    #[test]
    fn no_secret_of_a_bot_is_the_pass() {
        let (_home, store) = store();
        keep(&store, &relay(), &ONE).unwrap();
        let (factory, name) = PASS.split_once('/').unwrap();
        SecretName::new(name.to_uppercase()).unwrap_err();
        let factory = Slug::new(factory).unwrap();
        for name in ["PASS", "RELAY_PASS"] {
            let its = given::account(&factory, &SecretName::new(name).unwrap());
            assert_eq!(store.get(&its).unwrap(), None, "{its}");
            store.set(&its, "a bot's own value").unwrap();
        }
        assert_eq!(read(&store, &relay()).unwrap(), Some(ONE));
    }

    /// The pass by itself, as a relay's answer or a header would quote it;
    /// the address stays, as the log names it.
    #[test]
    fn the_pass_is_in_no_log() {
        let (home, store) = store();
        let header = format!("relay.example: {}", ONE.0);
        let hidden = |store: &Store| {
            let shown = store.redacted(&header);
            assert!(!shown.contains(&ONE.0.to_string()), "{shown}");
            assert!(shown.starts_with("relay.example: "), "{shown}");
        };
        keep(&store, &relay(), &ONE).unwrap();
        hidden(&store);
        let after_a_restart = Store::files(home.path());
        read(&after_a_restart, &relay()).unwrap();
        hidden(&after_a_restart);
        // Also when it was read for a relay it isn't for.
        let after_a_restart = Store::files(home.path());
        let other = "other.example".parse().unwrap();
        assert_eq!(read(&after_a_restart, &other).unwrap(), None);
        hidden(&after_a_restart);
    }
}
