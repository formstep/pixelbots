//! How an ask ended (spec §8.4): what a client goes by to tell an answer
//! that's worth a line in chat from one that isn't. It holds which answer
//! was given, never its words nor what was asked but whether that was a
//! command.

use super::{ApprovalKind, ApprovalStatus, Ask, AskTarget, GrantScope, PermissionAsk, Resolution};
use serde::{Deserialize, Serialize};

/// An ask that waits no more. Stored nowhere: it's read from the approval.
/// On the wire it is `forge_proto::AskEnded`, the same JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskEnded {
    pub kind: ApprovalKind,
    /// Whether it asked to run a command, which a client may name by its
    /// start. Whatever else a permission is asked for, such as a file, is
    /// named whole.
    pub command: bool,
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
    /// How `ask`, which is now `status`, ended, with the answer it's stored
    /// with; `None` while it waits.
    pub fn of(ask: &Ask, status: ApprovalStatus, resolution: Option<&Resolution>) -> Option<Self> {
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
        let command = matches!(
            ask,
            Ask::Permission(PermissionAsk {
                target: AskTarget::Command { .. },
                ..
            })
        );
        Some(Self {
            kind: ask.kind(),
            command,
            how,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval::{Keep, QuestionAsk, YesNo};
    use crate::run::FileOp;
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
        let ask = to(AskTarget::Command {
            line: "ls".into(),
            asking: vec!["ls".into()],
            cwd: "/p".into(),
            given: Vec::new(),
        });
        let ended = |status, resolution| {
            let ended = AskEnded::of(&ask, status, resolution);
            serde_json::to_value(ended).unwrap()
        };
        let (kind, command) = ("permission", true);
        for (status, resolution, wire) in [
            (ApprovalStatus::Pending, None, json!(null)),
            (
                ApprovalStatus::Approved,
                Some(&edited),
                json!({ "kind": kind, "command": command, "how": { "answered": { "answer": "once", "edited": true } } }),
            ),
            (
                ApprovalStatus::Rejected,
                Some(&no),
                json!({ "kind": kind, "command": command, "how": { "answered": { "answer": "deny", "edited": false } } }),
            ),
            (
                ApprovalStatus::Expired,
                None,
                json!({ "kind": kind, "command": command, "how": "expired" }),
            ),
            (
                ApprovalStatus::Superseded,
                None,
                json!({ "kind": kind, "command": command, "how": "superseded" }),
            ),
            // Answered, and not how: nothing is made up.
            (ApprovalStatus::Approved, None, json!(null)),
        ] {
            assert_eq!(ended(status, resolution), wire, "{status}");
        }
    }

    #[test]
    fn a_file_a_tool_or_anything_else_asked_for_is_no_command() {
        let file = AskTarget::File {
            op: FileOp::Delete,
            path: "a.txt".into(),
            write: None,
        };
        let tool = AskTarget::Tool {
            server: "github".into(),
            tool: "get_issue".into(),
            arguments: "{}".into(),
        };
        let comment = AskTarget::Comment {
            card: 7,
            text: "`ls`".into(),
        };
        let question = Ask::Question(QuestionAsk {
            about: "whether to run `ls`".into(),
            question: "Shall I?".into(),
            choices: Vec::new(),
            tainted: false,
        });
        for ask in [to(file), to(tool), to(comment), question] {
            let ended = AskEnded::of(&ask, ApprovalStatus::Expired, None).expect("it ended");
            assert_eq!((ended.kind, ended.command), (ask.kind(), false));
        }
    }

    fn to(target: AskTarget) -> Ask {
        Ask::Permission(PermissionAsk {
            tool: "a_tool".into(),
            target,
            reason: None,
            keep: Keep::OnlyOnce("it's a test".into()),
        })
    }
}
