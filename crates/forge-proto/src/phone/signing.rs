//! An ask as a phone is sent it, and what a phone's answer to it is signed
//! with (docs/spec-relay.md §6.2).

use crate::ApprovalInfo;
use serde::{Deserialize, Serialize};

/// What `approval.list` and `approval.get` say of an ask to a phone: what
/// they say on this Mac, and `shown`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhoneApproval {
    #[serde(flatten)]
    pub info: ApprovalInfo,
    /// The hash of the ask as it's sent here, in hex, which an answer to it
    /// signs. `None`: it takes no signed answer from a phone, or not all of
    /// it is sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
}

/// `signed` in a phone's `approval.resolve`. The method's own type never
/// reads it: forged takes it out before, as it does the `request_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedAnswer {
    /// The ask's `shown`, as the phone was sent it.
    pub shown: String,
    /// Base64 of the signature by the phone's answer key, as DER.
    pub signature: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use crate::{ApprovalResolveParams, ApprovalStatus, Ask, BudgetAsk};
    use serde_json::json;

    /// What the Mac's clients are sent has no `shown`, and a phone's is that
    /// with one more field.
    #[test]
    fn a_phone_is_sent_the_ask_and_its_hash() {
        let info = ApprovalInfo {
            id: 812,
            status: ApprovalStatus::Pending,
            run: Some(152),
            requested_by: "developer".into(),
            channel: None,
            ask: Ask::Budget(BudgetAsk {
                budget: crate::Budget::Tokens,
                reached: "its token budget".into(),
                more: "as many more".into(),
            }),
            answer: None,
            said: None,
            created_at_ms: 1,
        };
        let mut wire = serde_json::to_value(&info).expect("JSON");
        assert_eq!(wire.get("shown"), None);
        let unsigned = PhoneApproval {
            info: info.clone(),
            shown: None,
        };
        on_the_wire(&unsigned, &wire);
        wire["shown"] = json!("ab");
        let shown = Some("ab".into());
        on_the_wire(&PhoneApproval { info, shown }, &wire);
    }

    /// On the Mac's socket, where nobody takes it out, it's no field.
    #[test]
    fn a_signature_is_read_apart_from_its_answer() {
        let signed = SignedAnswer {
            shown: "ab".into(),
            signature: "MEUC".into(),
        };
        let wire = json!({ "shown": "ab", "signature": "MEUC" });
        on_the_wire(&signed, &wire);
        refused::<ApprovalResolveParams>(json!({ "id": 1, "answer": "once", "signed": wire }));
        for bad in [
            json!({ "shown": "ab" }),
            json!({ "signature": "MEUC" }),
            json!({ "shown": "ab", "signature": "MEUC", "answer": "once" }),
            json!("MEUC"),
        ] {
            refused::<SignedAnswer>(bad);
        }
    }
}
