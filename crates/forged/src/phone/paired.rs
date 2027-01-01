//! `phone.toml` in forged's folder: the relay, the switch for signed
//! answers and the paired phones (docs/spec-relay.md §5.1).
//!
//! It holds no secret key: those are the secret store's. Who may be paired,
//! and what a removal ends besides, is for the pairing and the link. All of
//! it blocks on the disk, so call it off the async runtime.

use crate::platform::realpath;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use forge_core::text::hides;
use forge_phone::keys::PublicKey;
use forge_phone::relay::{DOORS, Id, RelayAddress};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use toml::value::Datetime;

/// The file, in forged's folder.
const FILE: &str = "phone.toml";
/// Phones paired with one Mac: the relay opens a door for each, and one more
/// for a pairing (§3.2).
const MOST: usize = DOORS - 1;

/// Why `phone.toml` can't be used. forged then serves no phone and goes on
/// with everything else. What the file holds is never in it, as it goes to
/// the log.
#[derive(Debug, thiserror::Error)]
pub(super) enum Unusable {
    #[error("phone.toml can't be read: {0}")]
    Io(#[from] io::Error),
    #[error("phone.toml isn't a file only you can read and write")]
    NotPrivate,
    #[error("phone.toml doesn't read{}", .line.map(|n| format!(" at line {n}")).unwrap_or_default())]
    Malformed { line: Option<usize> },
    #[error("phone.toml can't be right: {0}")]
    Inconsistent(&'static str),
}

/// Why the paired phones stay as they were.
#[derive(Debug, thiserror::Error)]
pub(super) enum Refused {
    #[error("{MOST} phones are paired; remove one first")]
    Full,
    #[error("the paired phones use another relay; remove them first")]
    OtherRelay,
    #[error("this phone's keys or its door are already used")]
    Used,
    #[error("there's no number left for another phone")]
    NoNumber,
    #[error("phone {0} isn't paired")]
    NotPaired(u32),
    /// As `pixelbots phone list` says it.
    #[error("No phone is paired. Pair one with pixelbots phone pair.")]
    NonePaired,
    #[error("phone.toml can't be written: {0}")]
    Io(#[from] io::Error),
}

/// A phone's own claim of its name: at most 40 characters, none of them one
/// you wouldn't see (§4.5). It's only shown, so one in the file that these
/// rules would write differently is cleaned as it's read, not refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", from = "String")]
pub(super) struct Name(String);

impl Name {
    const MOST: usize = 40;

    pub(super) fn claimed(text: &str) -> Self {
        let seen = text.chars().filter(|c| !c.is_control() && !hides(*c));
        let seen: String = seen.collect();
        let name: String = seen.trim().chars().take(Self::MOST).collect();
        let name = name.trim_end();
        Self(if name.is_empty() { "a phone" } else { name }.to_string())
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<Name> for String {
    fn from(name: Name) -> Self {
        name.0
    }
}

impl From<String> for Name {
    fn from(text: String) -> Self {
        Self::claimed(&text)
    }
}

/// A public key as the file has it: base64 of its DER.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub(super) struct Key(pub(super) PublicKey);

impl From<Key> for String {
    fn from(key: Key) -> Self {
        STANDARD.encode(key.0.as_der())
    }
}

impl TryFrom<String> for Key {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let der = STANDARD.decode(text).ok();
        der.and_then(|der| PublicKey::from_der(&der).ok())
            .map(Self)
            .ok_or("not a P-256 public key in base64")
    }
}

/// A time as the file has it: TOML's own, to the second, and one that can
/// be written back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "Datetime", try_from = "Datetime")]
pub(super) struct At(Timestamp);

impl At {
    fn second_of(now: Timestamp) -> Self {
        let second = Timestamp::from_second(now.as_second());
        Self(second.expect("a time's second is a time"))
    }

    pub(super) fn as_millisecond(self) -> i64 {
        self.0.as_millisecond()
    }

    /// `None` for a year before 0, which TOML can't write.
    fn written(self) -> Option<Datetime> {
        self.0.to_string().parse().ok()
    }
}

impl From<At> for Datetime {
    fn from(at: At) -> Self {
        at.written().expect("a time that was read or is now")
    }
}

impl TryFrom<Datetime> for At {
    type Error = &'static str;

    fn try_from(at: Datetime) -> Result<Self, Self::Error> {
        // A time near the year 0 may be before it in UTC.
        let at = at.to_string().parse().ok().map(Self);
        at.filter(|at| at.written().is_some())
            .ok_or("not a time forged can keep")
    }
}

/// What a pairing found out about a phone.
#[derive(Debug, Clone)]
pub(super) struct NewPhone {
    pub(super) name: Name,
    /// Its connection key.
    pub(super) key: PublicKey,
    /// `None`: it can't sign an answer.
    pub(super) answer_key: Option<PublicKey>,
    pub(super) door: Id,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Phone {
    pub(super) number: u32,
    pub(super) name: Name,
    pub(super) key: Key,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) answer_key: Option<Key>,
    pub(super) door: Id,
    pub(super) paired: At,
    /// `None`: it hasn't come back by its own door yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) seen: Option<At>,
}

/// The file. A field it doesn't know was written by a newer forged, and
/// writing the file again would lose it, so it isn't read.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PhoneToml {
    relay: RelayAddress,
    signed_answers: bool,
    /// The next phone's number. It only grows.
    next: u32,
    #[serde(default, rename = "phone", skip_serializing_if = "Vec::is_empty")]
    phones: Vec<Phone>,
}

impl PhoneToml {
    fn read(text: &str) -> Result<Self, Unusable> {
        let held: Self = toml::from_str(text).map_err(|e| {
            // Only where: the error quotes the line, and so a door.
            let before = e.span().and_then(|at| text.get(..at.start));
            let line = before.map(|before| before.matches('\n').count() + 1);
            Unusable::Malformed { line }
        })?;
        if held.phones.len() > MOST {
            return Err(Unusable::Inconsistent(
                "it has more phones than can be paired",
            ));
        }
        let numbers: HashSet<u32> = held.phones.iter().map(|p| p.number).collect();
        if numbers.len() != held.phones.len() {
            return Err(Unusable::Inconsistent("two phones have one number"));
        }
        if held.next == 0 || numbers.iter().any(|n| !(1..held.next).contains(n)) {
            return Err(Unusable::Inconsistent(
                "a phone's number wasn't given out yet",
            ));
        }
        if held.shares_a_key_or_door() {
            return Err(Unusable::Inconsistent("a key or a door is there twice"));
        }
        Ok(held)
    }

    /// Whether a key or a door doesn't say which phone it is, or an answer
    /// key is one that signs without Face ID.
    fn shares_a_key_or_door(&self) -> bool {
        let (mut keys, mut doors) = (HashSet::new(), HashSet::new());
        self.phones.iter().any(|phone| {
            !keys.insert(phone.key)
                || phone.answer_key.is_some_and(|key| !keys.insert(key))
                || !doors.insert(phone.door)
        })
    }
}

/// The paired phones, as `phone.toml` holds them. forged alone writes it, by
/// one of these.
#[derive(Debug)]
pub(super) struct Paired {
    dir: PathBuf,
    /// `None` until the first phone is paired.
    held: Option<PhoneToml>,
}

impl Paired {
    /// Read `phone.toml` in `dir`. No file is no phones; one that can't be
    /// used is left as it is, for you to look at.
    pub(super) fn open(dir: &Path) -> Result<Self, Unusable> {
        let held = read_private(&dir.join(FILE))?
            .map(|text| PhoneToml::read(&text))
            .transpose()?;
        Ok(Self {
            dir: dir.to_path_buf(),
            held,
        })
    }

    pub(super) fn relay(&self) -> Option<&RelayAddress> {
        self.held.as_ref().map(|held| &held.relay)
    }

    /// Whether this Mac takes signed answers: yes, unless you turned it off.
    pub(super) fn signed_answers(&self) -> bool {
        self.held.as_ref().is_none_or(|held| held.signed_answers)
    }

    /// Take signed answers from now on, or none. There's nothing to keep it
    /// in before a phone was ever paired.
    pub(super) fn take_signed_answers(&mut self, are_taken: bool) -> Result<(), Refused> {
        let mut next = self.held.clone().ok_or(Refused::NonePaired)?;
        if next.signed_answers != are_taken {
            next.signed_answers = are_taken;
            self.keep(next)?;
        }
        Ok(())
    }

    pub(super) fn phones(&self) -> &[Phone] {
        self.held.as_ref().map_or(&[], |held| &held.phones)
    }

    /// Whether one more phone may be paired through `relay`.
    pub(super) fn room(&self, relay: &RelayAddress) -> Result<(), Refused> {
        if !self.phones().is_empty() && self.relay() != Some(relay) {
            return Err(Refused::OtherRelay);
        }
        if self.phones().len() >= MOST {
            return Err(Refused::Full);
        }
        Ok(())
    }

    /// Keep `new`, paired at `now` through `relay`, and give its number: one
    /// no phone had before.
    pub(super) fn add(
        &mut self,
        relay: &RelayAddress,
        new: NewPhone,
        now: Timestamp,
    ) -> Result<u32, Refused> {
        self.room(relay)?;
        let mut next = self.held.clone().unwrap_or_else(|| PhoneToml {
            relay: relay.clone(),
            signed_answers: true,
            next: 1,
            phones: Vec::new(),
        });
        // Another one than before only while no phone is paired.
        next.relay = relay.clone();
        let number = next.next;
        next.next = number.checked_add(1).ok_or(Refused::NoNumber)?;
        next.phones.push(Phone {
            number,
            name: new.name,
            key: Key(new.key),
            answer_key: new.answer_key.map(Key),
            door: new.door,
            paired: At::second_of(now),
            seen: None,
        });
        if next.shares_a_key_or_door() {
            return Err(Refused::Used);
        }
        self.keep(next)?;
        Ok(number)
    }

    /// Keep that phone `number` came in by its own door at `now`.
    pub(super) fn saw(&mut self, number: u32, now: Timestamp) -> Result<(), Refused> {
        let mut next = self.held.clone().ok_or(Refused::NotPaired(number))?;
        let mut phones = next.phones.iter_mut();
        let phone = phones.find(|phone| phone.number == number);
        phone.ok_or(Refused::NotPaired(number))?.seen = Some(At::second_of(now));
        self.keep(next)?;
        Ok(())
    }

    /// Forget phone `number`, and give what it was. Its number stays used.
    pub(super) fn remove(&mut self, number: u32) -> Result<Phone, Refused> {
        let not_paired = Refused::NotPaired(number);
        let Some(mut next) = self.held.clone() else {
            return Err(not_paired);
        };
        let Some(at) = next.phones.iter().position(|p| p.number == number) else {
            return Err(not_paired);
        };
        let phone = next.phones.remove(at);
        self.keep(next)?;
        Ok(phone)
    }

    /// Write `next` beside the file and put it in its place. An error means
    /// that nothing changed, here or on the disk.
    fn keep(&mut self, next: PhoneToml) -> io::Result<()> {
        let text = toml::to_string(&next).map_err(io::Error::other)?;
        let dir = File::open(&self.dir)?;
        // Made with mode 0600.
        let mut file = tempfile::Builder::new()
            .prefix(".phone.toml.")
            .tempfile_in(&self.dir)?;
        file.write_all(text.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(self.dir.join(FILE)).map_err(|e| e.error)?;
        self.held = Some(next);
        // The change holds from here on: only a power cut could undo it.
        if let Err(e) = dir.sync_all() {
            tracing::warn!("phone.toml's folder didn't reach the disk: {e}");
        }
        Ok(())
    }
}

/// The text of the file at `path`, if there is one: a file itself, not a
/// link to one, that nobody else may read or write.
fn read_private(path: &Path) -> Result<Option<String>, Unusable> {
    let mut file = match realpath::open_read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        // A pipe, a socket or a device.
        Err(e) if e.kind() == io::ErrorKind::InvalidInput => return Err(Unusable::NotPrivate),
        opened => opened?,
    };
    let is = file.metadata()?;
    if !is.is_file() || is.mode() & 0o077 != 0 {
        return Err(Unusable::NotPrivate);
    }
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(Some(text))
}

#[cfg(test)]
mod tests;
