//! A finished card's work coming into the branch it goes back to (spec
//! §10.1): what Forge does with it after your yes, and what came of it.

use serde::{Deserialize, Serialize};

/// A card's work that comes in now, on your yes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardComing {
    /// The branch it comes into: `main`.
    pub onto: String,
    /// Your checkout: `/Users/ada/git/shop`.
    pub folder: String,
    pub files: YourFiles,
    pub now: ComingNow,
}

/// What Forge does with it. On the wire: `{"after": 80}`, `{"merging":
/// {"again": false}}` or `{"checking": "cargo test"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComingNow {
    /// It waits its turn behind this card.
    After(u64),
    /// These bots work in the card's copy, which it waits for. `asks`: they
    /// wait for your answer.
    Once { bots: Vec<String>, asks: bool },
    /// `again`: the branch moved on while it was checked.
    Merging { again: bool },
    /// This command runs on it and the branch together.
    Checking(String),
}

/// What becomes of the files in your checkout as the branch moves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YourFiles {
    /// It's on the branch, so they move along.
    Along,
    /// It's on this other branch, so they stay.
    OnBranch(String),
    /// It's on no branch, so they stay.
    OnNone,
    /// It's on the branch, and they couldn't move along, and why.
    Behind(String),
}

/// What Forge says on a card of its work: the message has it in words too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardNews {
    CameIn(CameIn),
    DidntComeIn(DidntComeIn),
    /// What a run left in the card's copy can't be committed, and why: you
    /// aren't asked whether the card is done until it is.
    NotCommitted {
        why: String,
    },
}

/// A card's work that's in, so the card is done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameIn {
    pub onto: String,
    /// The commit that merged it; `None` if the branch had it already.
    #[serde(default)]
    pub merge: Option<String>,
    /// The checks it passed; none: it's not tested.
    #[serde(default)]
    pub checks: Vec<String>,
    pub folder: String,
    pub files: YourFiles,
}

/// A card's work that didn't come in. Nothing of yours has changed, but
/// where [`Trouble::moved`] says so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DidntComeIn {
    pub onto: String,
    pub why: NotInWhy,
    pub at_ms: i64,
    /// It was the same the time before, so you're asked and no bot is.
    #[serde(default)]
    pub again: bool,
    /// How to bring it in after all, in Forge's words, if its card was in
    /// Done as this was said. An ask never has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_do: Option<String>,
}

/// Why a card's work didn't come in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotInWhy {
    /// These files don't go together with the branch's.
    Conflicts {
        files: Vec<String>,
    },
    /// A check didn't pass.
    Check {
        command: String,
        /// The time it had, if it ran out of that.
        #[serde(default)]
        ran_out_ms: Option<u64>,
        /// The end of what it printed: a program's words.
        printed: String,
    },
    /// These files have changes of yours that aren't committed.
    InTheWay {
        files: Vec<String>,
    },
    /// The branch is gone.
    Gone,
    /// The folder isn't linked on this Mac any more.
    Unlinked,
    Other(Trouble),
}

/// Anything else that kept a card's work out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trouble {
    /// What went wrong, in Forge's words alone: `Git refused to merge it`.
    pub said: String,
    /// What you can do about it, if Forge knows: a sentence in an ask. In
    /// what's said on a card it has no end, and [`DidntComeIn::to_do`] is
    /// the sentence to show.
    #[serde(default)]
    pub to_do: Option<String>,
    /// What a program said about it: never Forge's words.
    #[serde(default)]
    pub printed: Option<String>,
    /// Your branch may have moved: Forge couldn't read where it is. From an
    /// older factory: it has, and Forge couldn't move it back, which counts
    /// as in now ([`YourFiles::Behind`]).
    #[serde(default)]
    pub moved: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::on_the_wire;
    use serde_json::json;

    #[test]
    fn what_comes_in_says_what_forge_does_with_it() {
        for (now, wire) in [
            (ComingNow::After(80), json!({ "after": 80 })),
            (
                ComingNow::Once {
                    bots: vec!["qa".into()],
                    asks: false,
                },
                json!({ "once": { "bots": ["qa"], "asks": false } }),
            ),
            (
                ComingNow::Merging { again: true },
                json!({ "merging": { "again": true } }),
            ),
            (
                ComingNow::Checking("cargo test".into()),
                json!({ "checking": "cargo test" }),
            ),
        ] {
            let coming = CardComing {
                onto: "main".into(),
                folder: "/shop".into(),
                files: YourFiles::OnBranch("fix".into()),
                now,
            };
            let wire = json!({ "onto": "main", "folder": "/shop",
                "files": { "on_branch": "fix" }, "now": wire });
            on_the_wire(&coming, &wire);
        }
    }

    #[test]
    fn what_came_of_it_is_told_whole() {
        let came = CardNews::CameIn(CameIn {
            onto: "main".into(),
            merge: Some("3f6f845".into()),
            checks: vec!["cargo test".into()],
            folder: "/shop".into(),
            files: YourFiles::Along,
        });
        let wire = json!({ "came_in": { "onto": "main", "merge": "3f6f845",
            "checks": ["cargo test"], "folder": "/shop", "files": "along" } });
        on_the_wire(&came, &wire);
        let not = CardNews::NotCommitted { why: "x".into() };
        on_the_wire(&not, &json!({ "not_committed": { "why": "x" } }));
        for (why, wire) in [
            (
                NotInWhy::Conflicts {
                    files: vec!["a".into()],
                },
                json!({ "conflicts": { "files": ["a"] } }),
            ),
            (
                NotInWhy::Check {
                    command: "cargo test".into(),
                    ran_out_ms: Some(5),
                    printed: "x".into(),
                },
                json!({ "check": { "command": "cargo test", "ran_out_ms": 5, "printed": "x" } }),
            ),
            (NotInWhy::Gone, json!("gone")),
            (
                NotInWhy::Other(Trouble {
                    said: "Git refused to merge it".into(),
                    printed: Some("fatal".into()),
                    ..Trouble::default()
                }),
                json!({ "other": { "said": "Git refused to merge it", "to_do": null,
                    "printed": "fatal", "moved": false } }),
            ),
        ] {
            let not = CardNews::DidntComeIn(DidntComeIn {
                onto: "main".into(),
                why,
                at_ms: 7,
                again: true,
                to_do: None,
            });
            let wire = json!({ "didnt_come_in": { "onto": "main", "why": wire, "at_ms": 7,
                "again": true } });
            on_the_wire(&not, &wire);
        }
        let in_done = CardNews::DidntComeIn(DidntComeIn {
            onto: "main".into(),
            why: NotInWhy::Gone,
            at_ms: 7,
            again: false,
            to_do: Some("x".into()),
        });
        let wire = json!({ "didnt_come_in": { "onto": "main", "why": "gone", "at_ms": 7,
            "again": false, "to_do": "x" } });
        on_the_wire(&in_done, &wire);
    }
}
