//! The Mac's two keys (docs/spec-relay.md §4.1): the one its phones know it
//! by, and the one that opens its place at a relay.
//!
//! They're in the secret store, as every secret forged holds, from the first
//! pairing until the last phone is removed. The relay's pass isn't here: you
//! type it. The store blocks, so call this off the async runtime.

use super::paired::Phone;
use crate::platform::secrets::{Store, StoreError};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use forge_phone::keys::{KeyError, MacKey};
use forge_phone::relay::{Hex, PlaceKey};

/// Where the Mac's key is kept, as base64 of its PKCS#8. A bot's secret is
/// `<factory>/<NAME>` and its name has no `-`, so none is this one or the
/// next, even for a factory `phone` where files don't tell case apart.
const MAC: &str = "phone/mac-key";
/// Where the place key is kept, as hex.
const PLACE: &str = "phone/place-key";

/// Why the Mac's keys can't be used. What the store holds is never in it, as
/// it goes to the log.
#[derive(Debug, thiserror::Error)]
pub(super) enum Unusable {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("the secret `{0}` is gone; remove every phone and pair them again")]
    Missing(&'static str),
    #[error("the secret `{0}` isn't a key; remove every phone and pair them again")]
    Malformed(&'static str),
    #[error(transparent)]
    NotMade(#[from] KeyError),
}

/// What this Mac proves itself with, to its phones and to its relay.
#[derive(Debug, Clone)]
pub(super) struct Keys {
    pub(super) mac: MacKey,
    pub(super) place: PlaceKey,
}

impl Keys {
    /// The keys the paired phones know. None is ever made in place of one
    /// that's gone: the phones would take this Mac for another.
    pub(super) fn read(store: &Store) -> Result<Self, Unusable> {
        let kept = |account| store.get(account)?.ok_or(Unusable::Missing(account));
        let (mac, place) = (kept(MAC)?, kept(PLACE)?);
        let mac = STANDARD.decode(mac).ok();
        let mac = mac.and_then(|der| MacKey::from_pkcs8(&der).ok());
        let place = Hex::parse(&place).map(PlaceKey);
        Ok(Self {
            mac: mac.ok_or(Unusable::Malformed(MAC))?,
            place: place.ok_or(Unusable::Malformed(PLACE))?,
        })
    }

    /// The keys to pair a phone with: those the `paired` ones know or, when
    /// there's none, new ones in place of any that were left (§4.7).
    pub(super) fn for_pairing(store: &Store, paired: &[Phone]) -> Result<Self, Unusable> {
        if !paired.is_empty() {
            return Self::read(store);
        }
        let keys = Self {
            mac: MacKey::generate()?,
            place: PlaceKey::generate()?,
        };
        // Not written over: a file keeps the mode it has.
        forget(store)?;
        store.set(MAC, &STANDARD.encode(keys.mac.to_pkcs8()?))?;
        store.set(PLACE, &keys.place.0.to_string())?;
        Ok(keys)
    }
}

/// Delete the keys if no phone is paired any more; while one is, they stay.
pub(super) fn forget_unused(store: &Store, paired: &[Phone]) -> Result<(), StoreError> {
    if paired.is_empty() {
        forget(store)?;
    }
    Ok(())
}

/// Both, also when one of them can't be.
fn forget(store: &Store) -> Result<(), StoreError> {
    let (mac, place) = (store.delete(MAC), store.delete(PLACE));
    mac.and(place)
}

/// Every store here is of files in a temporary folder, and every key is made
/// for its test.
#[cfg(test)]
mod tests {
    use super::super::paired::{Name, NewPhone, Paired};
    use super::*;
    use crate::tools::command::given;
    use forge_core::ids::Slug;
    use forge_core::secret::SecretName;
    use forge_phone::keys::Signs as _;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;
    use tempfile::TempDir;

    struct Mac {
        home: TempDir,
        store: Store,
        paired: Paired,
    }

    impl Mac {
        fn new() -> Self {
            let home = tempfile::tempdir().unwrap();
            let store = Store::files(home.path());
            let paired = Paired::open(home.path()).unwrap();
            Self {
                home,
                store,
                paired,
            }
        }

        /// One with a phone, numbered 1, and the keys it was paired with.
        fn with_a_phone() -> (Self, Keys) {
            let mut mac = Self::new();
            let keys = mac.for_pairing().unwrap();
            let phone = NewPhone {
                name: Name::claimed("iPhone 15"),
                key: MacKey::generate().unwrap().public_key(),
                answer_key: None,
                door: Hex([1; 16]),
            };
            let now = "2026-12-24T10:20:00Z".parse().unwrap();
            let relay = "relay.example".parse().unwrap();
            assert_eq!(mac.paired.add(&relay, phone, now).unwrap(), 1);
            (mac, keys)
        }

        fn for_pairing(&self) -> Result<Keys, Unusable> {
            Keys::for_pairing(&self.store, self.paired.phones())
        }

        fn file(&self, account: &str) -> PathBuf {
            self.home.path().join("secrets").join(account)
        }

        fn kept(&self) -> [Option<String>; 2] {
            [MAC, PLACE].map(|account| self.store.get(account).unwrap())
        }
    }

    fn same(a: &Keys, b: &Keys) -> bool {
        a.mac.public_key() == b.mac.public_key() && a.place == b.place
    }

    #[test]
    fn the_first_pairing_makes_keys_that_later_ones_use() {
        let (mac, keys) = Mac::with_a_phone();
        assert!(same(&keys, &Keys::read(&mac.store).unwrap()));
        assert!(same(&keys, &mac.for_pairing().unwrap()));
        let after_a_restart = Store::files(mac.home.path());
        assert!(same(&keys, &Keys::read(&after_a_restart).unwrap()));
    }

    #[test]
    fn a_mac_that_never_paired_has_no_keys_and_reading_makes_none() {
        let mac = Mac::new();
        let refused = Keys::read(&mac.store);
        assert!(matches!(refused, Err(Unusable::Missing(MAC))));
        assert_eq!(mac.kept(), [None, None]);
    }

    /// New ones would lock every paired phone out, and hide that the old
    /// ones went.
    #[test]
    fn a_key_thats_gone_isnt_made_again_while_a_phone_is_paired() {
        for gone in [MAC, PLACE] {
            let (mac, _) = Mac::with_a_phone();
            mac.store.delete(gone).unwrap();
            let before = mac.kept();
            for refused in [mac.for_pairing(), Keys::read(&mac.store)] {
                assert!(matches!(refused, Err(Unusable::Missing(it)) if it == gone));
            }
            assert_eq!(mac.kept(), before, "{gone}");
        }
    }

    #[test]
    fn what_isnt_a_key_is_refused_and_left_as_it_is() {
        let (mac, keys) = Mac::with_a_phone();
        let [good_mac, good_place] = mac.kept().map(Option::unwrap);
        let public = STANDARD.encode(keys.mac.public_key().as_der());
        for (account, good, bad) in [
            (MAC, &good_mac, "not base64"),
            (MAC, &good_mac, &good_mac[..good_mac.len() / 2]),
            (MAC, &good_mac, &public),
            (MAC, &good_mac, &good_place),
            (PLACE, &good_place, &good_place[..62]),
            (PLACE, &good_place, &"AB".repeat(32)),
            (PLACE, &good_place, &good_mac),
        ] {
            mac.store.set(account, bad).unwrap();
            for refused in [mac.for_pairing(), Keys::read(&mac.store)] {
                assert!(matches!(refused, Err(Unusable::Malformed(it)) if it == account));
            }
            assert_eq!(mac.store.get(account).unwrap().as_deref(), Some(bad));
            mac.store.set(account, good).unwrap();
        }
        assert!(same(&keys, &Keys::read(&mac.store).unwrap()));
    }

    #[test]
    fn a_store_that_cant_be_read_isnt_one_without_keys() {
        let (mac, _) = Mac::with_a_phone();
        std::fs::remove_file(mac.file(PLACE)).unwrap();
        std::fs::create_dir(mac.file(PLACE)).unwrap();
        let refused = mac.for_pairing();
        assert!(matches!(refused, Err(Unusable::Store(_))));
    }

    /// §4.7: with no phone paired, the next pairing is of a new Mac.
    #[test]
    fn keys_that_were_left_are_never_used_for_a_new_first_phone() {
        let mac = Mac::new();
        let left = mac.for_pairing().unwrap();
        let open = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(mac.file(MAC), open).unwrap();
        let new = mac.for_pairing().unwrap();
        assert_ne!(new.mac.public_key(), left.mac.public_key());
        assert_ne!(new.place, left.place);
        assert!(same(&new, &Keys::read(&mac.store).unwrap()));
        for account in [MAC, PLACE] {
            let is = std::fs::metadata(mac.file(account)).unwrap();
            assert_eq!(is.permissions().mode() & 0o777, 0o600, "{account}");
        }
    }

    #[test]
    fn the_keys_go_with_the_last_phone_and_not_before() {
        let (mut mac, keys) = Mac::with_a_phone();
        forget_unused(&mac.store, mac.paired.phones()).unwrap();
        assert!(same(&keys, &Keys::read(&mac.store).unwrap()));
        mac.paired.remove(1).unwrap();
        forget_unused(&mac.store, mac.paired.phones()).unwrap();
        assert_eq!(mac.kept(), [None, None]);
        forget_unused(&mac.store, mac.paired.phones()).unwrap();
    }

    #[test]
    fn a_key_that_cant_be_deleted_is_said_and_doesnt_keep_the_other() {
        for (stuck, other) in [(MAC, PLACE), (PLACE, MAC)] {
            let (mut mac, _) = Mac::with_a_phone();
            mac.paired.remove(1).unwrap();
            std::fs::remove_file(mac.file(stuck)).unwrap();
            std::fs::create_dir(mac.file(stuck)).unwrap();
            forget_unused(&mac.store, mac.paired.phones()).unwrap_err();
            assert_eq!(mac.store.get(other).unwrap(), None, "{other}");
        }
    }

    /// A factory may be called `phone`, and a Mac's files don't tell `KEY`
    /// from `key`.
    #[test]
    fn no_secret_of_a_bot_is_one_of_the_keys() {
        let (mac, keys) = Mac::with_a_phone();
        let factory = Slug::new("phone").unwrap();
        for account in [MAC, PLACE] {
            let (_, name) = account.split_once('/').unwrap();
            SecretName::new(name.to_uppercase()).unwrap_err();
        }
        for name in ["KEY", "PLACE", "MAC_KEY", "PLACE_KEY"] {
            let its = given::account(&factory, &SecretName::new(name).unwrap());
            assert_eq!(mac.store.get(&its).unwrap(), None, "{its}");
            mac.store.set(&its, "a bot's own value").unwrap();
        }
        assert!(same(&keys, &Keys::read(&mac.store).unwrap()));
    }

    #[test]
    fn the_keys_are_in_no_log() {
        let (mac, keys) = Mac::with_a_phone();
        let kept = mac.kept().map(Option::unwrap);
        // As forged starts again: it has only read them.
        let store = Store::files(mac.home.path());
        Keys::read(&store).unwrap();
        for value in &kept {
            assert!(!store.redacted(&format!("it was {value}")).contains(value));
        }
        assert_eq!(
            format!("{keys:?}"),
            "Keys { mac: MacKey, place: PlaceKey(Hex<32>) }"
        );
        let cut = &kept[0][..40];
        mac.store.set(MAC, cut).unwrap();
        let refused = Keys::read(&mac.store).unwrap_err();
        assert!(!format!("{refused:?} {refused}").contains(cut));
    }
}
