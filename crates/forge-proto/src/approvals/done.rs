//! `#80 is finished: done?` (spec §8.4, §10.1): a card whose work ended by
//! itself, and what your yes does.

use super::{SetsOff, StartAsk};
use serde::{Deserialize, Serialize};

/// A card whose work ended by itself.
///
/// `once` puts it in Done. Its no is `deny` with `words`, which are written
/// on the card for the bot that works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoneAsk {
    /// The card's number.
    pub card: u64,
    pub title: String,
    /// The workflow that has gone through; `None` if a run of its bot
    /// ended.
    #[serde(default)]
    pub workflow: Option<String>,
    /// What the bot that worked last on it said last.
    #[serde(default)]
    pub said: Option<LastSaid>,
    /// Its work had read untrusted content as it ended: shown as `!`.
    #[serde(default)]
    pub tainted: bool,
    /// The files its work changed with the edit tools: a command may have
    /// changed more.
    #[serde(default)]
    pub edited: Vec<EditedFile>,
    /// Where its work is, if it was done in a copy and is on a branch.
    #[serde(default)]
    pub branch: Option<DoneBranch>,
    /// The work that a yes starts at once. Never left out, so a yes that
    /// starts some never passes for one that starts none.
    pub starts: Vec<StartAsk>,
    /// The cards that waited only for this one and don't start.
    #[serde(default)]
    pub stays: Vec<StaysAsk>,
    /// The routines that a yes sets off.
    #[serde(default)]
    pub sets_off: Vec<SetsOff>,
    /// The bot that works on with your words; `None` if nobody would, and
    /// then it takes no `deny`.
    #[serde(default)]
    pub works_on: Option<String>,
    /// What had changed when you answered, so that you're asked again.
    #[serde(default)]
    pub changed: Option<DoneChanged>,
}

/// The branch a card's work is on. A yes doesn't merge it: you do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoneBranch {
    /// `forge/card-80`.
    pub name: String,
    /// The branch it began at: `main`.
    pub onto: String,
    /// How much it changed, if that's known.
    #[serde(default)]
    pub changed: Option<FilesChanged>,
}

/// How much a branch changed since it began, a command's changes too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesChanged {
    pub files: u32,
    /// Lines put in, and lines taken out.
    pub added: u64,
    pub removed: u64,
}

/// A bot's last message on a card.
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
    /// All its lines in and out; `None` if they aren't known, as a
    /// picture's.
    #[serde(default)]
    pub lines: Option<LineCount>,
    /// Whether it was deleted in the end.
    #[serde(default)]
    pub deleted: bool,
}

/// How many lines were put in a file, and how many taken out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineCount {
    pub added: u32,
    pub removed: u32,
}

/// A card in Ready that a yes frees and that doesn't start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaysAsk {
    pub card: u64,
    /// Why, in Forge's words: `it has no bot`.
    pub why: String,
}

/// What had changed when you answered whether a card is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoneChanged {
    /// The card itself.
    Card,
    /// Only what a yes does.
    Starts,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use crate::{ApprovalKind, Ask};
    use serde_json::json;

    #[test]
    fn an_ask_whether_a_card_is_done_says_all_that_a_yes_does() {
        let ask = Ask::Done(DoneAsk {
            card: 80,
            title: "Export".into(),
            workflow: Some("feature".into()),
            said: Some(LastSaid {
                bot: "developer".into(),
                message: "m1".into(),
                at_ms: 1,
                text: "It works.".into(),
            }),
            tainted: true,
            edited: vec![EditedFile {
                path: "src/csv.rs".into(),
                lines: Some(LineCount {
                    added: 84,
                    removed: 3,
                }),
                deleted: false,
            }],
            branch: Some(DoneBranch {
                name: "forge/card-80".into(),
                onto: "main".into(),
                changed: Some(FilesChanged {
                    files: 3,
                    added: 156,
                    removed: 5,
                }),
            }),
            starts: vec![StartAsk {
                card: 83,
                title: "Dates".into(),
                bot: "developer".into(),
                starts: "a run of developer".into(),
                after: Vec::new(),
            }],
            stays: vec![StaysAsk {
                card: 84,
                why: "it has no bot".into(),
            }],
            sets_off: vec![SetsOff {
                routine: "draft".into(),
                starts: "writer".into(),
            }],
            works_on: Some("developer".into()),
            changed: Some(DoneChanged::Starts),
        });
        assert_eq!(ask.kind(), ApprovalKind::Done);
        let wire = json!({ "kind": "done", "card": 80, "title": "Export", "workflow": "feature",
            "said": { "bot": "developer", "message": "m1", "at_ms": 1, "text": "It works." },
            "tainted": true,
            "edited": [{ "path": "src/csv.rs", "lines": { "added": 84, "removed": 3 },
                "deleted": false }],
            "branch": { "name": "forge/card-80", "onto": "main",
                "changed": { "files": 3, "added": 156, "removed": 5 } },
            "starts": [{ "card": 83, "title": "Dates", "bot": "developer",
                "starts": "a run of developer", "after": [] }],
            "stays": [{ "card": 84, "why": "it has no bot" }],
            "sets_off": [{ "routine": "draft", "starts": "writer" }],
            "works_on": "developer", "changed": "starts" });
        on_the_wire(&ask, &wire);
        // Whatever a client can't show, it doesn't pass over.
        let mut more = wire.clone();
        more["merges"] = true.into();
        refused::<Ask>(more);
        let mut unsaid = wire;
        let said = unsaid.as_object_mut().expect("an ask");
        said.remove("starts").expect("what it starts");
        refused::<Ask>(unsaid);
    }
}
