//! `#80 is finished: done?` (spec §8.4, §10.1, ADR 46, 65): asked once a
//! card's work has ended by itself and nobody works on it, for forged knows
//! that it ended and not whether it's good.
//!
//! Your yes puts the card in Done, which can start the cards that waited
//! for it; the work of one with a branch comes in first
//! ([`crate::arrival`]). Your no has its bot work on, with what you write. The ask holds
//! all that a yes does, with the card's version, so an answer given to what
//! has changed since is told by comparing the two.

use super::{SetsOff, StartAsk};
use crate::Slug;
use crate::arrival::Missed;
use crate::diff::{FilesChanged, LineCount};
use serde::{Deserialize, Serialize};

/// A card whose work ended by itself. One is open per card at most.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoneAsk {
    pub card: i64,
    /// The version it was read at: never shown.
    pub version: i64,
    pub title: String,
    /// The workflow that has gone through, if it was one and not a run of
    /// its bot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<String>,
    /// What was said last on it since your last no, by whichever bot worked
    /// there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<LastSaid>,
    /// Any run on it since your last no had read untrusted content (spec
    /// §16.1).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tainted: bool,
    /// The files its work changed with the edit tools.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edited: Vec<EditedFile>,
    /// Where its work is, if it was done in a copy and is on a branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<DoneBranch>,
    /// What a yes does besides.
    pub after: AfterDone,
    /// What was different when you last answered, so that you're asked
    /// again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<DoneChanged>,
    /// Your last yes, if its branch has other work since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreed: Option<Agreed>,
    /// Why it didn't come in on your last yes, if its bot hasn't worked on
    /// since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missed: Option<Missed>,
}

/// A yes of yours to a card, at the commit its branch was at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agreed {
    pub tip: String,
    pub at_ms: i64,
}

/// The branch a card's work is on, which your yes brings in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoneBranch {
    pub name: String,
    /// The branch it goes back to.
    pub onto: String,
    /// The commit it's at: your yes is to that one. Empty in an ask from
    /// before a yes brought work in, which is asked anew.
    #[serde(default)]
    pub tip: String,
    /// Its workflow ends as a pull request, so a yes merges nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_pull_request: bool,
    /// How much it changed, if that's known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<FilesChanged>,
}

/// What a card's move to Done does, and who works on if it isn't done.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AfterDone {
    /// The work that starts at once. Always stored, also when it's none: an
    /// ask that doesn't say isn't taken for one that starts nothing.
    pub starts: Vec<StartAsk>,
    /// The cards that waited only for this one and don't start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stays: Vec<StaysAsk>,
    /// The routines it sets off.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets_off: Vec<SetsOff>,
    /// Who works on with what you write; `None` if nobody would.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub works_on: Option<Slug>,
}

/// A card in Ready that waited only for the one that's done, and stays
/// there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaysAsk {
    pub card: i64,
    /// Why it doesn't start, in Forge's words.
    pub why: String,
}

/// A bot's last message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastSaid {
    pub bot: String,
    /// The message, by id.
    pub message: String,
    pub at_ms: i64,
    /// What it says, whole.
    pub text: String,
}

/// A file changed with the edit tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditedFile {
    /// From the folder the work was done in.
    pub path: String,
    /// All its lines in and out; `None` if they aren't known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<LineCount>,
    /// Whether it was deleted in the end.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
}

str_enum!(
    /// What had changed when you answered whether a card is done.
    DoneChanged {
        /// The card itself.
        Card => "card",
        /// The commit its work is at.
        Commit => "commit",
        /// Only what its move to Done does.
        Starts => "starts",
    }
);

impl DoneAsk {
    /// What isn't as `self` asks, if the card is at `version` now, its work
    /// is on `branch` and a move to Done does `after`: then your answer isn't
    /// to what is so.
    pub fn changed_since(
        &self,
        version: i64,
        branch: Option<&DoneBranch>,
        after: &AfterDone,
    ) -> Option<DoneChanged> {
        if self.version != version {
            return Some(DoneChanged::Card);
        }
        // How much it changed is counted, and may be counted late.
        let what = |branch: &DoneBranch| (branch.tip.clone(), branch.by_pull_request);
        if self.branch.as_ref().map(what) != branch.map(what) {
            return Some(DoneChanged::Commit);
        }
        (self.after != *after).then_some(DoneChanged::Starts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn starts(card: i64) -> StartAsk {
        StartAsk {
            card,
            title: "Orders table".into(),
            bot: Slug::new("developer").expect("an id"),
            starts: "a run of developer".into(),
            after: Vec::new(),
        }
    }

    fn asked() -> DoneAsk {
        DoneAsk {
            card: 80,
            version: 3,
            title: "Export".into(),
            workflow: None,
            said: None,
            tainted: false,
            edited: Vec::new(),
            branch: Some(branch("aaa")),
            after: AfterDone {
                starts: vec![starts(83)],
                ..AfterDone::default()
            },
            changed: None,
            agreed: None,
            missed: None,
        }
    }

    fn branch(tip: &str) -> DoneBranch {
        DoneBranch {
            name: "forge/card-80".into(),
            onto: "main".into(),
            tip: tip.into(),
            by_pull_request: false,
            changed: None,
        }
    }

    /// Whatever a yes would do otherwise is a change.
    #[test]
    fn an_answer_counts_only_for_what_was_asked() {
        let ask = asked();
        let same = ask.branch.as_ref();
        assert_eq!(ask.changed_since(3, same, &ask.after), None);
        let card = ask.changed_since(4, same, &ask.after);
        assert_eq!(card, Some(DoneChanged::Card));
        let counted = DoneBranch {
            changed: Some(FilesChanged::default()),
            ..branch("aaa")
        };
        assert_eq!(ask.changed_since(3, Some(&counted), &ask.after), None);
        let merged_there = DoneBranch {
            by_pull_request: true,
            ..branch("aaa")
        };
        for now in [None, Some(&branch("bbb")), Some(&merged_there)] {
            let changed = ask.changed_since(3, now, &ask.after);
            assert_eq!(changed, Some(DoneChanged::Commit), "{now:?}");
        }
        let was = &ask.after;
        for now in [
            AfterDone::default(),
            AfterDone {
                starts: vec![starts(84)],
                ..was.clone()
            },
            AfterDone {
                stays: vec![StaysAsk {
                    card: 84,
                    why: "it has no bot".into(),
                }],
                ..was.clone()
            },
            AfterDone {
                sets_off: vec![SetsOff {
                    routine: Slug::new("draft").expect("an id"),
                    starts: "writer".into(),
                }],
                ..was.clone()
            },
            AfterDone {
                works_on: Some(Slug::new("qa").expect("an id")),
                ..was.clone()
            },
        ] {
            let changed = ask.changed_since(3, same, &now);
            assert_eq!(changed, Some(DoneChanged::Starts), "{now:?}");
        }
    }

    /// One that doesn't say what a yes starts isn't read as starting
    /// nothing.
    #[test]
    fn an_ask_always_says_what_a_yes_starts() {
        let stored = serde_json::to_value(asked()).expect("JSON");
        assert_eq!(
            serde_json::from_value::<DoneAsk>(stored.clone()).expect("reads"),
            asked()
        );
        let mut unsaid = stored.clone();
        unsaid["after"] = json!({});
        serde_json::from_value::<DoneAsk>(unsaid).expect_err("no `starts`");
        let mut more = stored;
        more["after"]["merges"] = true.into();
        serde_json::from_value::<DoneAsk>(more).expect_err("a field it doesn't know");
    }
}
