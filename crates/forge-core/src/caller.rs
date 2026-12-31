//! Who asks forged for something: you on this Mac, or you on a paired phone
//! (docs/spec-relay.md §5.4). A phone may do less, and what it did says so
//! (§5.8).

/// Where a request came from. The Unix socket is this Mac's; a phone is one
/// only by the key it was paired with, never by what it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    Mac,
    /// The paired phone with this number.
    Phone(u32),
}

impl Caller {
    /// The phone's number, if a phone asks.
    pub fn phone(self) -> Option<u32> {
        match self {
            Self::Mac => None,
            Self::Phone(number) => Some(number),
        }
    }
}
