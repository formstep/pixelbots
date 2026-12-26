//! Going through your own messages in a chat (spec §17.3): `^p` puts the one
//! before what's on screen at the top, and `^n` the next one. One that isn't
//! loaded yet is looked for a few pages at a time, and the chat stays where it
//! is until it's found. The keys change nothing you've written and answer
//! nothing. What's said of it on the prompt's rule is the chat view's.

use super::app::{App, Effect};
use super::looking::Search;
use super::messages::{Author, ChatLog, Older, Place};
use super::view;

/// The pages one press looks through at most.
const PAGES: u32 = 5;

/// How far looking for your previous message is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sought {
    /// An older page is on its way, and so many were asked for.
    Looking { asked: u32 },
    /// The chat has none before what's on screen.
    NoneHere,
    /// So many messages are loaded and none is yours; there are older ones.
    NoneIn(usize),
    /// The same of so many before the oldest one of yours that's loaded.
    NoneBefore(usize),
    /// A page didn't load, and why.
    Failed(String),
}

/// What there is of yours above the top row on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Above {
    /// A message, and the place with its first row on top.
    Message(Place),
    /// What the card asks for, as you wrote it, and the place it's at.
    Text(Place),
    /// None that's loaded, but there are older messages.
    Older,
    Nothing,
}

impl App {
    /// Whether the screen shows a chat to go through, with nothing over it or
    /// in its place that has to be finished first.
    pub fn goes_through_yours(&self) -> bool {
        self.shows_a_place()
            && self.dialog.is_none()
            && self.install_form().is_none()
            && self.launch_form().is_none()
            && self.new_factory_form().is_none()
            && self.has_all_here()
    }

    /// Whether the newest page of the place you're in is here, and all else
    /// that a card's page needs before it shows any.
    fn has_all_here(&self) -> bool {
        let loaded = self.log_here().is_some_and(ChatLog::is_loaded);
        loaded && self.card_page().is_none_or(|card| self.has_all_of(card))
    }

    /// `^p`: your message before what's on screen, on top. While one is
    /// looked for it does nothing.
    pub(super) fn go_to_previous(&mut self) -> Vec<Effect> {
        if let Some(Search::Yours(Sought::Looking { .. })) = self.search {
            return Vec::new();
        }
        self.look_on_for_yours(0)
    }

    /// `^n`: your next message below the top row, on top, or the newest
    /// message when there's no more of yours.
    pub(super) fn go_to_next(&mut self) {
        if let Some(place) = view::next_of_yours(self) {
            self.search = None;
            self.go_to(place);
        }
    }

    /// Go to your message before what's on screen, or ask for the page that
    /// may have it, unless this press `asked` for enough of them.
    pub(super) fn look_on_for_yours(&mut self, asked: u32) -> Vec<Effect> {
        self.search = None;
        let sought = match view::above_of_yours(self) {
            None => return Vec::new(),
            Some(Above::Message(place) | Above::Text(place)) => {
                self.go_to(place);
                return Vec::new();
            }
            Some(Above::Nothing) => Sought::NoneHere,
            Some(Above::Older) if *self.older() == Older::Loading => Sought::Looking { asked },
            Some(Above::Older) if asked < PAGES => {
                self.search = Some(Search::Yours(Sought::Looking { asked: asked + 1 }));
                return self.load_older();
            }
            Some(Above::Older) => self.none_so_far(),
        };
        self.search = Some(Search::Yours(sought));
        Vec::new()
    }

    /// How many of the loaded messages were looked through, and none of them
    /// yours.
    fn none_so_far(&self) -> Sought {
        let stored = || self.entries().iter().filter(|e| e.seq.is_some());
        match stored().position(|e| e.kind == Author::You) {
            Some(before) => Sought::NoneBefore(before),
            None => Sought::NoneIn(stored().count()),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
