//! Where something is written (ADR 46): one type for the names messages and
//! runs are stored under, so what kind of place a name is is asked once.
//! Whether there is such a place is the factory's to say of a bot, and the
//! store's of a project and a card.

use super::LEAD_CHAT;
use crate::Slug;
use std::fmt;

/// A place where something is written, by its name: `all`, `csv-export`,
/// `#80` or, of before, `@qa`.
///
/// The four can't be taken for each other: a project's name is a [`Slug`],
/// which starts with a letter, and none is called `all`
/// ([`crate::project::name`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place<'a> {
    /// The lead's chat, the one outside the projects, where every bot is
    /// (ADR 50).
    Lead,
    /// A project's chat.
    Project(&'a str),
    /// A card, by its number.
    Card(i64),
    /// The chat you had with this bot alone, from before such chats were
    /// over (ADR 51): what was said there is kept, and nothing new is
    /// written in one. The lead's id here names [`Place::Lead`], which is
    /// [`Team::place`](crate::config::Team::place)'s to say.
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
        if name == LEAD_CHAT {
            return Some(Self::Lead);
        }
        slug(name).then_some(Self::Project(name))
    }

    /// The card `name` is the place of, if it's a card's.
    pub fn card_of(name: &str) -> Option<i64> {
        match Place::read(name)? {
            Place::Card(number) => Some(number),
            Place::Lead | Place::Project(_) | Place::Bot(_) => None,
        }
    }
}

impl fmt::Display for Place<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lead => f.write_str(LEAD_CHAT),
            Self::Project(name) => f.write_str(name),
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
            ("all", Place::Lead),
            ("csv-export", Place::Project("csv-export")),
            ("c80", Place::Project("c80")),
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
