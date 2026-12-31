//! Identifiers and the injected clock (spec §15.1, §18).

use serde::{Deserialize, Serialize};
use std::fmt;

/// A validated identifier for factories, bots, projects and skills.
///
/// Lowercase ASCII letters, digits and `-`; starts with a letter, doesn't end
/// with `-`, at most 63 characters. Bot ids are stable: renaming a bot changes
/// only its display name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Slug(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "`{0}` is not a valid id: use lowercase letters, digits and '-', start with a letter, at most 63 characters"
)]
pub struct InvalidSlug(pub String);

impl Slug {
    pub fn new(s: impl Into<String>) -> Result<Self, InvalidSlug> {
        let s = s.into();
        let starts_with_letter = s.chars().next().is_some_and(|c| c.is_ascii_lowercase());
        let allowed = s
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if starts_with_letter && allowed && s.len() <= 63 && !s.ends_with('-') {
            Ok(Self(s))
        } else {
            Err(InvalidSlug(s))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Slug {
    type Error = InvalidSlug;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Slug::new(s)
    }
}

impl From<Slug> for String {
    fn from(s: Slug) -> String {
        s.0
    }
}

// Lets maps keyed by `Slug` be looked up with a `&str`. Sound because `Slug`
// orders and hashes exactly like its string.
impl std::borrow::Borrow<str> for Slug {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Slug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Run ids are UUIDv7, so they sort by creation time. People see the run's
/// number (`run #152`), which comes from a counter in the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RunId(pub uuid::Uuid);

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Whether `text` is a UUID in the one way Forge writes them: 36 characters,
/// lowercase.
pub fn is_uuid(text: &str) -> bool {
    uuid::Uuid::parse_str(text).is_ok_and(|id| id.to_string() == text)
}

/// Time source. Core code never reads the system clock; the daemon injects
/// one, and tests use a fixed or stepping clock.
pub trait Clock: Send + Sync + std::fmt::Debug {
    /// Milliseconds since the Unix epoch, UTC.
    fn now_ms(&self) -> i64;
}

/// Id source, injected for the same reason as [`Clock`].
pub trait IdGen: Send + Sync + std::fmt::Debug {
    fn new_uuid(&self) -> uuid::Uuid;

    fn new_run_id(&self) -> RunId {
        RunId(self.new_uuid())
    }
}

/// The real clock, for the daemon.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
    }
}

/// Real UUIDv7 ids, for the daemon.
#[derive(Debug, Clone, Copy, Default)]
pub struct UuidV7;

impl IdGen for UuidV7 {
    fn new_uuid(&self) -> uuid::Uuid {
        uuid::Uuid::now_v7()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_good_slugs() {
        for s in ["qa", "domain-expert", "retro-bot", "a1", "x"] {
            assert!(Slug::new(s).is_ok(), "{s}");
        }
    }

    #[test]
    fn rejects_bad_slugs() {
        let long = "a".repeat(64);
        for s in [
            "",
            "QA",
            "1bot",
            "-qa",
            "qa-",
            "q a",
            "q_a",
            "../x",
            long.as_str(),
        ] {
            assert!(Slug::new(s).is_err(), "{s}");
        }
    }

    #[test]
    fn a_uuid_is_written_in_one_way() {
        let good = "01a2c9fe-9d8c-75bf-a11d-6065e1ad2198";
        assert!(is_uuid(good));
        let bad = [
            good.to_uppercase(),
            good.replace('-', ""),
            format!("{{{good}}}"),
            format!("urn:uuid:{good}"),
            format!(" {good}"),
            good.replace('f', "g"),
            String::new(),
        ];
        for text in bad {
            assert!(!is_uuid(&text), "{text}");
        }
    }

    #[test]
    fn slug_round_trips_through_serde() {
        #[derive(Deserialize)]
        struct T {
            id: Slug,
        }
        let t: T = toml::from_str("id = \"developer\"").unwrap();
        assert_eq!(t.id.as_str(), "developer");
        assert!(toml::from_str::<T>("id = \"Developer\"").is_err());
    }
}
