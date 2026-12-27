//! `#80 is finished: done?` (spec §8.4): the ask by which a card is done. How
//! you say that it isn't is [`saying_no`](super::saying_no)'s.

use forge_proto::{ApprovalInfo, Ask, DoneAsk};

/// What `ask` asks, if it's whether a card is done.
pub(super) fn whether_done(ask: &ApprovalInfo) -> Option<&DoneAsk> {
    match &ask.ask {
        Ask::Done(done) => Some(done),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests;
