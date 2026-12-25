//! Where something is written (ADR 46): one type for the names messages and
//! runs are stored under, so what kind of place a name is is asked once.
//! Whether there is such a place is the factory's to say, and for a card the
//! board's.

use crate::Slug;
use std::fmt;

/// A place to write in, by its name: `all`, `#80` or `@qa`.
///
/// The three can't be taken for each other: a channel's name is a [`Slug`],
/// which starts with a letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place<'a> {
    /// A channel, `all` among them.
    Channel(&'a str),
    /// A card, by its number.
    Card(i64),
    /// A bot's own chat.
    Bot(&'a str),
}

/// The most digits a card's number has; more is no card's.
pub(super) const CARD_DIGITS: usize = 12;

impl<'a> Place<'a> {
    /// The place `name` names; `None` for one that names none. A card's is
    /// read only as it's printed, so no two names are one place.
    pub fn read(name: &'a str) -> Option<Self> {
        let slug = |name: &str| Slug::new(name).is_ok();
        if let Some(bot) = name.strip_prefix('@') {
            return slug(bot).then_some(Self::Bot(bot));
        }
        if let Some(card) = name.strip_prefix('#') {
            let digits = card.bytes().all(|b| b.is_ascii_digit());
            let printed = digits && !card.starts_with('0') && card.len() <= CARD_DIGITS;
            return card.parse().ok().filter(|_| printed).map(Self::Card);
        }
        slug(name).then_some(Self::Channel(name))
    }

    /// The card `name` is the place of, if it's a card's.
    pub fn card_of(name: &str) -> Option<i64> {
        match Place::read(name)? {
            Place::Card(number) => Some(number),
            Place::Channel(_) | Place::Bot(_) => None,
        }
    }
}

impl fmt::Display for Place<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Channel(name) => f.write_str(name),
            Self::Card(number) => write!(f, "#{number}"),
            Self::Bot(bot) => write!(f, "@{bot}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_read_as_it_is_printed() {
        for (name, place) in [
            ("all", Place::Channel("all")),
            ("csv-export", Place::Channel("csv-export")),
            ("c80", Place::Channel("c80")),
            ("#80", Place::Card(80)),
            ("#999999999999", Place::Card(999_999_999_999)),
            ("@qa", Place::Bot("qa")),
        ] {
            assert_eq!(Place::read(name), Some(place));
            assert_eq!(place.to_string(), name);
        }
    }

    /// A project named like a card is none: a name starts with a letter.
    #[test]
    fn a_name_that_is_no_place_is_none() {
        for name in [
            "",
            "#",
            "@",
            "#0",
            "#080",
            "#+80",
            "#-80",
            "#80x",
            "#80 ",
            " #80",
            "# 80",
            "##80",
            "#1234567890123",
            "#all",
            "#qa",
            "80",
            "@80",
            "@@qa",
            "@#80",
            "@QA",
            "All",
            "all\n",
            "../x",
        ] {
            assert_eq!(Place::read(name), None, "{name:?}");
        }
    }
}
