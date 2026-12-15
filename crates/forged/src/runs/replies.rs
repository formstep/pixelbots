//! The numbers of a run's replies (spec §14.2): its first reply is 0 and
//! each next one is one more. A reply's streamed pieces and its stored
//! message carry its number, so a client knows which reply a piece belongs
//! to without reading its text. The numbers aren't kept apart from the
//! replies: a run driven again numbers on from its last stored reply.

/// The number of the reply a run is writing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Numbering {
    /// The reply being written, or the next one if none is.
    current: u32,
    /// Whether a piece of it went out.
    streamed: bool,
}

impl Numbering {
    /// For a run whose last stored reply is `last`, if it stored one.
    pub fn after(last: Option<u32>) -> Self {
        Self {
            current: last.map_or(0, |n| n.saturating_add(1)),
            streamed: false,
        }
    }

    /// A piece of the reply being written goes out, under this number.
    pub fn piece(&mut self) -> u32 {
        self.streamed = true;
        self.current
    }

    /// A model message, or a part of one, came with `text`: it's the reply
    /// being written, which ends with it, if it has text or pieces of it
    /// went out. A part that only makes calls is no reply. The number is
    /// taken even if the reply isn't stored (it's only whitespace).
    pub fn message(&mut self, text: &str) -> Option<u32> {
        if text.is_empty() && !self.streamed {
            return None;
        }
        Some(self.next())
    }

    /// The session ended: a reply it was writing is cut off, and the next
    /// session's first reply doesn't continue it.
    pub fn session_ended(&mut self) {
        if self.streamed {
            self.next();
        }
    }

    fn next(&mut self) -> u32 {
        let number = self.current;
        self.current = self.current.saturating_add(1);
        self.streamed = false;
        number
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_reply_takes_the_next_number_and_its_pieces_carry_it() {
        let mut n = Numbering::after(None);
        assert_eq!((n.piece(), n.piece()), (0, 0));
        assert_eq!(n.message("Let me look."), Some(0));
        assert_eq!(n.piece(), 1);
        assert_eq!(n.message("Done."), Some(1));
        assert_eq!(n.message("Unstreamed."), Some(2), "a reply needs no pieces");
    }

    #[test]
    fn a_part_that_only_calls_is_no_reply() {
        let mut n = Numbering::after(None);
        n.piece();
        assert_eq!(n.message("Let me look."), Some(0));
        assert_eq!(n.message(""), None, "its tool call, in a part of its own");
        assert_eq!(n.piece(), 1);
    }

    #[test]
    fn a_whitespace_reply_takes_its_number_though_it_isnt_stored() {
        let mut n = Numbering::after(None);
        n.piece();
        assert_eq!(n.message("\n\n"), Some(0));
        assert_eq!(n.piece(), 1);
    }

    #[test]
    fn a_reply_whose_pieces_went_out_ends_with_its_message_even_without_text() {
        let mut n = Numbering::after(None);
        n.piece();
        assert_eq!(n.message(""), Some(0));
        assert_eq!(n.piece(), 1);
    }

    #[test]
    fn a_reply_cut_off_with_its_session_keeps_its_number() {
        let mut n = Numbering::after(None);
        n.session_ended();
        assert_eq!(n.piece(), 0, "nothing was cut off");
        n.session_ended();
        assert_eq!(n.piece(), 1);
    }

    #[test]
    fn a_run_driven_again_numbers_on_from_its_last_stored_reply() {
        assert_eq!(Numbering::after(Some(4)).piece(), 5);
        assert_eq!(Numbering::after(None).piece(), 0);
    }
}
