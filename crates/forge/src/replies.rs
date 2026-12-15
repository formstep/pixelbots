//! A bot's replies, streamed and then stored, as a client shows them.
//!
//! forged streams a reply as `run.delta` pieces and stores it as a
//! `message.posted` event, and a client may get the stored reply before
//! its last pieces. The stored reply is the whole of it: a client shows
//! what it adds to what streamed, and doesn't show its late pieces again. A
//! run posts reply after reply, so the pieces after one are the next one's.
//! Text here is as shown, already cleaned.

use std::collections::HashMap;

/// The end of each run's reply that was shown from its stored message
/// while its streamed pieces may still be on the way.
#[derive(Debug, Default)]
pub struct Owed(HashMap<String, String>);

/// A stored reply, against what streamed of it.
#[derive(Debug, PartialEq, Eq)]
pub enum Stored {
    /// It goes on from what streamed (all of it, if nothing did) with this.
    Rest(String),
    /// What streamed went past it, into the run's next reply: this is the
    /// next reply's start.
    RanOn(String),
    /// What streamed isn't it: show it whole.
    Whole,
}

impl Owed {
    /// What of `run`'s streamed piece isn't shown yet: a piece of a reply
    /// shown whole isn't, and a piece that ends it and starts the next is
    /// only the start of the next.
    pub fn piece(&mut self, run: &str, text: String) -> String {
        let Some(owed) = self.0.remove(run) else {
            return text;
        };
        if let Some(left) = owed.strip_prefix(text.as_str()) {
            if !left.is_empty() {
                self.0.insert(run.to_string(), left.to_string());
            }
            return String::new();
        }
        match text.strip_prefix(owed.as_str()) {
            Some(next) => next.to_string(),
            None => text,
        }
    }

    /// `run`'s reply is stored as `text`, after `so_far` of it streamed.
    pub fn stored(&mut self, run: &str, so_far: &str, text: &str) -> Stored {
        if let Some(rest) = text.strip_prefix(so_far) {
            if rest.is_empty() {
                self.0.remove(run);
            } else {
                self.0.insert(run.to_string(), rest.to_string());
            }
            return Stored::Rest(rest.to_string());
        }
        match so_far.strip_prefix(text) {
            Some(next) => Stored::RanOn(next.to_string()),
            None => Stored::Whole,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_stored_before_its_pieces_owes_them() {
        let mut owed = Owed::default();
        assert_eq!(
            owed.stored("r1", "Hi, ", "Hi, there."),
            Stored::Rest("there.".into())
        );
        assert_eq!(owed.piece("r1", "the".into()), "");
        assert_eq!(owed.piece("r1", "re.".into()), "");
        assert_eq!(owed.piece("r1", "Next".into()), "Next", "the next reply");
    }

    #[test]
    fn a_piece_that_ends_one_reply_starts_the_next() {
        let mut owed = Owed::default();
        owed.stored("r1", "", "whole");
        assert_eq!(owed.piece("r1", "wholeNext".into()), "Next");
        assert_eq!(owed.piece("r1", "more".into()), "more");
    }

    #[test]
    fn a_stream_that_went_on_keeps_the_next_replys_start() {
        let mut owed = Owed::default();
        assert_eq!(
            owed.stored("r1", "onetwo", "one"),
            Stored::RanOn("two".into())
        );
        assert_eq!(owed.piece("r1", "!".into()), "!");
        assert_eq!(owed.stored("r1", "x", "y"), Stored::Whole);
    }

    #[test]
    fn runs_owe_apart() {
        let mut owed = Owed::default();
        owed.stored("r1", "", "a");
        assert_eq!(owed.piece("r2", "a".into()), "a");
        assert_eq!(owed.piece("r1", "a".into()), "");
    }
}
