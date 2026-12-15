//! What one of Forge's notices in chat is about (spec §8.4): the approval
//! it asks, or the one it answers, carried beside its words so a client
//! never reads them out of the text.

use serde::{Deserialize, Serialize};

/// The approval a notice from Forge asks or answers, on
/// [`crate::MessageInfo::approval`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalNotice {
    /// It asks approval `id`; `what` is what it asks in a line, without
    /// the bot's reason or how to answer: ``developer asks to run `ls` ``.
    Asks { id: u64, what: String },
    /// It is your answer to approval `id`.
    Answers { id: u64 },
}

impl ApprovalNotice {
    /// The approval it is about.
    pub fn id(&self) -> u64 {
        match self {
            Self::Asks { id, .. } | Self::Answers { id } => *id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MessageInfo;
    use serde_json::json;

    fn message() -> serde_json::Value {
        json!({ "seq": 3, "id": "m3", "channel": "all", "author": "forge",
            "author_kind": "forge", "text": "…", "ts_ms": 1, "run_id": "r1" })
    }

    #[test]
    fn a_notice_carries_the_approval_it_asks_or_answers() {
        for (about, json) in [
            (
                ApprovalNotice::Asks {
                    id: 7,
                    what: "developer asks to run `ls`".into(),
                },
                json!({ "asks": { "id": 7, "what": "developer asks to run `ls`" } }),
            ),
            (
                ApprovalNotice::Answers { id: 7 },
                json!({ "answers": { "id": 7 } }),
            ),
        ] {
            assert_eq!(about.id(), 7);
            let mut posted = message();
            posted["approval"] = json.clone();
            let m: MessageInfo = serde_json::from_value(posted).unwrap();
            assert_eq!(m.approval.as_ref(), Some(&about));
            let sent = serde_json::to_value(&m).unwrap();
            assert_eq!(sent["approval"], json, "round trip");
        }
        for bad in [
            json!({ "closes": { "id": 7 } }),
            json!({ "asks": { "id": 7 } }),
            json!({ "answers": { "id": -7 } }),
        ] {
            serde_json::from_value::<ApprovalNotice>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn a_message_from_before_notices_were_typed_is_about_no_approval() {
        let old: MessageInfo = serde_json::from_value(message()).unwrap();
        assert_eq!(old.approval, None);
        let mut null = message();
        null["approval"] = serde_json::Value::Null;
        let m: MessageInfo = serde_json::from_value(null).unwrap();
        assert_eq!(m.approval, None, "a message that isn't a notice about one");
    }
}
