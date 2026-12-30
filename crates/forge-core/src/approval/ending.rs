//! How an ask ended (spec §8.4): what a client goes by to tell an answer
//! that's worth a line in chat from one that isn't. It holds which answer
//! was given, never its words nor what was asked.

use super::{ApprovalKind, ApprovalStatus, GrantScope, Resolution};
use serde::{Deserialize, Serialize};

/// An ask that waits no more. Stored nowhere: it's read from the approval.
/// On the wire it is `forge_proto::AskEnded`, the same JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskEnded {
    pub kind: ApprovalKind,
    pub how: Ending,
}

/// What ended it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// Your answer, and whether it ran a command you had edited. What you
    /// said to a question is `once`.
    Answered { answer: GrantScope, edited: bool },
    /// Nobody answered it in time.
    Expired,
    /// Forge asked anew in its place.
    Superseded,
}

impl AskEnded {
    /// How an ask of `kind` that's now `status` ended, with the answer it's
    /// stored with; `None` while it waits.
    pub fn of(
        kind: ApprovalKind,
        status: ApprovalStatus,
        resolution: Option<&Resolution>,
    ) -> Option<Self> {
        let how = match status {
            ApprovalStatus::Pending => return None,
            ApprovalStatus::Approved | ApprovalStatus::Rejected => {
                let resolution = resolution?;
                Ending::Answered {
                    answer: resolution.answer,
                    edited: resolution.command.is_some(),
                }
            }
            ApprovalStatus::Expired => Ending::Expired,
            ApprovalStatus::Superseded => Ending::Superseded,
        };
        Some(Self { kind, how })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval::YesNo;
    use serde_json::json;

    #[test]
    fn an_ask_ended_by_its_answer_or_without_one() {
        let no = Resolution {
            words: Some("not now".into()),
            ..Resolution::yes_no(YesNo::No)
        };
        let edited = Resolution {
            command: Some("ls -a".into()),
            ..Resolution::yes_no(YesNo::Yes)
        };
        let ended = |status, resolution| {
            let ended = AskEnded::of(ApprovalKind::Permission, status, resolution);
            serde_json::to_value(ended).unwrap()
        };
        let kind = "permission";
        for (status, resolution, wire) in [
            (ApprovalStatus::Pending, None, json!(null)),
            (
                ApprovalStatus::Approved,
                Some(&edited),
                json!({ "kind": kind, "how": { "answered": { "answer": "once", "edited": true } } }),
            ),
            (
                ApprovalStatus::Rejected,
                Some(&no),
                json!({ "kind": kind, "how": { "answered": { "answer": "deny", "edited": false } } }),
            ),
            (
                ApprovalStatus::Expired,
                None,
                json!({ "kind": kind, "how": "expired" }),
            ),
            (
                ApprovalStatus::Superseded,
                None,
                json!({ "kind": kind, "how": "superseded" }),
            ),
            // Answered, and not how: nothing is made up.
            (ApprovalStatus::Approved, None, json!(null)),
        ] {
            assert_eq!(ended(status, resolution), wire, "{status}");
        }
    }
}
