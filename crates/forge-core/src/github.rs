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

/// What forged saw of a pull request when it last looked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    /// The commit its branch was at.
    pub head: String,
    pub state: PullState,
    /// The newest review given, by GitHub's number for it: `Some(0)` if
    /// none was, `None` if its reviews weren't read.
    pub review: Option<u64>,
    /// When GitHub last changed it, as GitHub writes the time: one listed
    /// again with the same is as it was.
    pub updated: Option<String>,
}

/// What happened to a pull request between two looks.
///
/// From what was seen `before` (`None` if it never was) and what is seen
/// `now`. One reopened is opened again. A review is new only against
/// reviews read before: the first time they're read of one seen before,
/// what's there is old.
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
    let read = before.map_or(Some(0), |b| b.review);
    if read.is_some() && now.review > read {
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
        let pull = |head: &str, state, review| Watched {
            head: head.into(),
            state,
            review,
            updated: None,
        };
        let open = pull("a", PullState::Open, Some(0));
        let unread = pull("a", PullState::Open, None);
        let cases = [
            (None, open.clone(), vec![Opened]),
            (None, unread.clone(), vec![Opened]),
            (
                None,
                pull("a", PullState::Merged, Some(1)),
                vec![Opened, Reviewed, Merged],
            ),
            (Some(open.clone()), open.clone(), vec![]),
            (
                Some(open.clone()),
                pull("b", PullState::Open, Some(0)),
                vec![Updated],
            ),
            (
                Some(open.clone()),
                pull("a", PullState::Open, Some(4)),
                vec![Reviewed],
            ),
            (
                Some(unread.clone()),
                pull("a", PullState::Open, Some(4)),
                vec![],
            ),
            (Some(open.clone()), unread.clone(), vec![]),
            (
                Some(pull("a", PullState::Open, Some(4))),
                pull("a", PullState::Open, Some(4)),
                vec![],
            ),
            (
                Some(open.clone()),
                pull("b", PullState::Merged, Some(0)),
                vec![Updated, Merged],
            ),
            (
                Some(open.clone()),
                pull("a", PullState::Closed, Some(0)),
                vec![Closed],
            ),
            (
                Some(pull("a", PullState::Closed, Some(0))),
                open.clone(),
                vec![Opened],
            ),
            (
                Some(pull("a", PullState::Closed, Some(0))),
                pull("a", PullState::Closed, Some(0)),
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
