//! A message of yours that goes to the card it names (spec §6.2): where
//! forged says it goes and what comes of it there, before you send it and
//! after. forged decides both; here its answers are only told apart by
//! their shape, and never by the words of its note.

use super::composer::{Outgoing, Posted};
use forge::text::card_of;
use forge_proto::{PlannedRun, PostPreview};

/// What sending a message would do: what you confirm.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    pub runs: Vec<PlannedRun>,
    /// The card it goes to, from the place it's written in.
    pub card: Option<u64>,
    /// What no run says of it, in forged's words.
    pub note: Option<String>,
}

/// What comes of a message on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Does {
    /// This bot starts a run on it.
    Starts(String),
    /// The card's workflow starts, in forged's words.
    Workflow(String),
    /// It waits there for the work that's going, in forged's words.
    Waits(String),
    /// What nobody told you before you sent it, in forged's words if it has
    /// any.
    Another(Option<String>),
}

impl Plan {
    /// What forged's `preview` of `message` comes to.
    pub fn of(message: &Outgoing, preview: PostPreview) -> Self {
        let goes = preview.channel != message.channel;
        Self {
            card: card_of(&preview.channel).filter(|_| goes),
            runs: preview.runs,
            note: preview.note,
        }
    }

    /// What comes of it on the card it goes to.
    pub fn does(&self) -> Does {
        match (self.runs.first(), &self.note) {
            (Some(run), None) => Does::Starts(run.bot.clone()),
            (Some(_), Some(note)) => Does::Workflow(note.clone()),
            (None, Some(note)) => Does::Waits(note.clone()),
            (None, None) => Does::Another(None),
        }
    }

    /// Whether all it does is wait on a card.
    pub fn only_waits(&self) -> bool {
        self.card.is_some() && self.runs.is_empty()
    }
}

/// What came of a message that was `posted` on a card, which was `planned`
/// so. A workflow that starts and a message that waits both come back as a
/// note alone, so it's the one planned only if forged says it in the same
/// words.
pub fn came(posted: &Posted, planned: Option<&Plan>) -> Does {
    if let Some(bot) = posted.bots.first() {
        return Does::Starts(bot.clone());
    }
    let same = planned.filter(|plan| plan.note.is_some() && plan.note == posted.note);
    same.map_or_else(|| Does::Another(posted.note.clone()), Plan::does)
}

#[cfg(test)]
pub(crate) mod tests;
