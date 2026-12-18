//! The GitHub repository of a project, and what happened to its pull
//! requests between two looks.

use crate::automation::PullEvent;
use serde::{Deserialize, Serialize};

/// A repository on GitHub, `owner/name`.
///
/// Both go into the addresses forged asks, so they hold nothing but what
/// GitHub lets a name have.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Repo {
    owner: String,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` isn't a GitHub repository; write `owner/name`")]
pub struct NotARepo(String);

impl Repo {
    /// `owner/name`, as you'd write it.
    pub fn parse(text: &str) -> Result<Self, NotARepo> {
        let wrong = || NotARepo(text.chars().take(80).collect());
        let (owner, name) = text.split_once('/').ok_or_else(wrong)?;
        let plain = |s: &str, also: &str, most: usize| {
            (1..=most).contains(&s.len())
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || also.contains(c))
        };
        // A name of dots alone would be a folder in an address.
        let named = plain(name, "-_.", 100) && !name.chars().all(|c| c == '.');
        if !plain(owner, "-_", 39) || !named {
            return Err(wrong());
        }
        Ok(Self {
            owner: owner.into(),
            name: name.into(),
        })
    }

    /// The repository a Git remote's address names, if it's one on GitHub.
    pub fn of_remote(address: &str) -> Option<Self> {
        let address = address.trim();
        let path = [
            "https://github.com/",
            "ssh://git@github.com/",
            "git@github.com:",
        ]
        .into_iter()
        .find_map(|start| address.strip_prefix(start))?;
        let path = path.trim_end_matches('/');
        Self::parse(path.strip_suffix(".git").unwrap_or(path)).ok()
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

impl std::fmt::Display for Repo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

impl TryFrom<String> for Repo {
    type Error = NotARepo;

    fn try_from(text: String) -> Result<Self, NotARepo> {
        Self::parse(&text)
    }
}

impl From<Repo> for String {
    fn from(repo: Repo) -> Self {
        repo.to_string()
    }
}

str_enum!(
    /// Where a pull request stands.
    PullState {
        Open => "open",
        Closed => "closed",
        Merged => "merged",
    }
);

/// The reviews of a pull request, as forged last read them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reviews {
    /// They weren't read.
    Unread,
    /// None was given.
    None,
    /// The one given last: GitHub's number for it, and when it was given.
    /// GitHub numbers a review when it's begun, not when it's given, so
    /// the time says which is newer.
    Last { id: u64, at: jiff::Timestamp },
}

/// What forged saw of a pull request when it last looked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    /// The commit its branch was at.
    pub head: String,
    pub state: PullState,
    pub reviews: Reviews,
    /// When GitHub last changed it, as GitHub writes the time: one listed
    /// again with the same is as it was.
    pub updated: Option<String>,
}

impl Watched {
    /// After when a review given is new: any is, of one never seen or none
    /// of whose reviews was given; then one given after the last read, or
    /// after it last changed if they weren't read.
    fn reviews_new_after(before: Option<&Self>) -> Option<jiff::Timestamp> {
        let Some(before) = before else {
            return Some(jiff::Timestamp::MIN);
        };
        match before.reviews {
            Reviews::None => Some(jiff::Timestamp::MIN),
            Reviews::Last { at, .. } => Some(at),
            Reviews::Unread => before.updated.as_deref().and_then(|u| u.parse().ok()),
        }
    }
}

/// What happened to a pull request between two looks.
///
/// From what was seen `before` (`None` if it never was) and what is seen
/// `now`. One reopened is opened again. A review is new if it was given
/// after the newest read before, or, if none was, after the pull request
/// was last seen to change.
pub fn happened(before: Option<&Watched>, now: &Watched) -> Vec<PullEvent> {
    let mut events = Vec::new();
    let was = before.map(|b| b.state);
    let reopened = was.is_some_and(|was| was != PullState::Open) && now.state == PullState::Open;
    if was.is_none() || reopened {
        events.push(PullEvent::Opened);
    }
    if before.is_some_and(|b| b.head != now.head) {
        events.push(PullEvent::Updated);
    }
    if let Reviews::Last { at, .. } = now.reviews
        && Watched::reviews_new_after(before).is_some_and(|after| at > after)
    {
        events.push(PullEvent::Reviewed);
    }
    if was != Some(now.state) {
        match now.state {
            PullState::Merged => events.push(PullEvent::Merged),
            PullState::Closed => events.push(PullEvent::Closed),
            PullState::Open => {}
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_is_an_owner_and_a_name() {
        for named in ["acme/shop", "a/b", "Acme-1/shop.js_2", "acme/.github"] {
            assert_eq!(Repo::parse(named).expect(named).to_string(), named);
        }
        for not in [
            "",
            "shop",
            "/shop",
            "acme/",
            "acme/..",
            "acme/.",
            "acme/shop/pulls",
            "acme/shop?x=1",
            "acme/shop#1",
            "acme/sh op",
            "acme/sh%2fop",
            "ac.me/shop",
            "acme/shöp",
            "acme\n/shop",
        ] {
            Repo::parse(not).expect_err(not);
        }
    }

    #[test]
    fn each_change_between_two_looks_is_an_event() {
        use PullEvent::{Closed, Merged, Opened, Reviewed, Updated};
        let at = |second: i64| jiff::Timestamp::from_second(second).expect("a time");
        let pull = |head: &str, state, reviews| Watched {
            head: head.into(),
            state,
            reviews,
            updated: None,
        };
        let last = |id, second| Reviews::Last { id, at: at(second) };
        // Seen to change last at `second`, its reviews unread.
        let changed_at = |second: i64| Watched {
            updated: Some(at(second).to_string()),
            ..pull("a", PullState::Open, Reviews::Unread)
        };
        let open = pull("a", PullState::Open, Reviews::None);
        let unread = pull("a", PullState::Open, Reviews::Unread);
        let reviewed = |id, second| pull("a", PullState::Open, last(id, second));
        let cases = [
            (None, open.clone(), vec![Opened]),
            (None, unread.clone(), vec![Opened]),
            (
                None,
                pull("a", PullState::Merged, last(1, 10)),
                vec![Opened, Reviewed, Merged],
            ),
            (Some(open.clone()), open.clone(), vec![]),
            (
                Some(open.clone()),
                pull("b", PullState::Open, Reviews::None),
                vec![Updated],
            ),
            (Some(open.clone()), reviewed(4, 10), vec![Reviewed]),
            (Some(open.clone()), unread.clone(), vec![]),
            (Some(reviewed(4, 10)), reviewed(4, 10), vec![]),
            // Another, of the same commit.
            (Some(reviewed(4, 10)), reviewed(5, 20), vec![Reviewed]),
            // Begun before another given, given after it.
            (Some(reviewed(101, 10)), reviewed(100, 20), vec![Reviewed]),
            // Read for the first time: one given since it last changed, as
            // seen, is new; one given before isn't, nor one when it can't
            // be told.
            (Some(changed_at(5)), reviewed(4, 10), vec![Reviewed]),
            (Some(changed_at(20)), reviewed(4, 10), vec![]),
            (Some(unread.clone()), reviewed(4, 10), vec![]),
            (
                Some(open.clone()),
                pull("b", PullState::Merged, Reviews::None),
                vec![Updated, Merged],
            ),
            (
                Some(open.clone()),
                pull("a", PullState::Closed, Reviews::None),
                vec![Closed],
            ),
            (
                Some(pull("a", PullState::Closed, Reviews::None)),
                open.clone(),
                vec![Opened],
            ),
            (
                Some(pull("a", PullState::Closed, Reviews::None)),
                pull("a", PullState::Closed, Reviews::None),
                vec![],
            ),
        ];
        for (before, now, events) in cases {
            assert_eq!(
                happened(before.as_ref(), &now),
                events,
                "{before:?} {now:?}"
            );
        }
    }

    #[test]
    fn a_remote_names_one_only_on_github() {
        let shop = Repo::parse("acme/shop").ok();
        for address in [
            "https://github.com/acme/shop.git",
            "https://github.com/acme/shop",
            "https://github.com/acme/shop/",
            "git@github.com:acme/shop.git",
            "ssh://git@github.com/acme/shop.git\n",
        ] {
            assert_eq!(Repo::of_remote(address), shop, "{address}");
        }
        for address in [
            "https://github.com.evil.example/acme/shop.git",
            "https://evil.example/github.com/acme/shop.git",
            "https://user:pass@github.com/acme/shop.git",
            "http://github.com/acme/shop.git",
            "git@gitlab.com:acme/shop.git",
            "/tmp/acme/shop.git",
            "https://github.com/acme",
        ] {
            assert_eq!(Repo::of_remote(address), None, "{address}");
        }
    }
}
