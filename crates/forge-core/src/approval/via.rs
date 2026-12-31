//! The paired phone you gave an answer on (docs/spec-relay.md §5.8, §6.2),
//! and what it signed, kept with the answer: who has the phone's key can
//! check later that it was given there.

use crate::caller::Caller;

/// The phone an answer came from. One you gave on this Mac has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Via {
    /// The phone's number.
    pub phone: u32,
    /// `None` for an answer that needs no signature, as to a mention.
    pub signed: Option<Signed>,
}

/// What a phone's answer was signed over, and with, both as they were sent
/// and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    /// The hash of the ask as the phone was sent it, in hex.
    pub shown: String,
    /// The signature, in base64.
    pub signature: String,
}

impl Via {
    /// For what `by` did without a signature; `None` on this Mac.
    pub fn of(by: Caller) -> Option<Self> {
        let signed = None;
        by.phone().map(|phone| Self { phone, signed })
    }

    /// Who gave the answer.
    pub fn caller(via: Option<&Self>) -> Caller {
        via.map_or(Caller::Mac, |via| Caller::Phone(via.phone))
    }
}
