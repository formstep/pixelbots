//! What's looked for in the chat you're in, a page of older messages at a
//! time: a mention's message (`mentions`) or your own before what's on screen
//! (`yours`). It's one or the other. A scroll or leaving the chat ends it,
//! and what came of it is said in the footer until your next key.

use super::app::{App, Effect};
use super::messages::{Older, Place};
use super::{mentions, yours};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Search {
    /// For a mention's message.
    Mention(mentions::Sought),
    /// For your message before what's on screen.
    Yours(yours::Sought),
}

impl App {
    /// Go on looking, if you are: in what's loaded, then in the page before
    /// it.
    pub(super) fn look_on(&mut self) -> Vec<Effect> {
        match self.search {
            Some(Search::Mention(_)) => self.look_on_for_mention(),
            Some(Search::Yours(yours::Sought::Looking { asked })) => self.look_on_for_yours(asked),
            Some(Search::Yours(_)) | None => Vec::new(),
        }
    }

    /// The page before the oldest message didn't load, as `why` says, and so
    /// looking for one ends.
    pub(super) fn looking_failed(&mut self, why: &str) {
        match self.search {
            Some(Search::Mention(_)) => self.mention_not_reached(),
            Some(Search::Yours(yours::Sought::Looking { .. })) => {
                self.search = Some(Search::Yours(yours::Sought::Failed(why.into())));
            }
            Some(Search::Yours(_)) | None => {}
        }
    }

    /// What the footer says something of: the search that goes on, or how it
    /// ended.
    pub(super) fn looking(&self) -> Option<&Search> {
        let search = self.search.as_ref()?;
        let said = match search {
            // Until its chat's newest page is here it isn't looked for.
            Search::Mention(sought) => sought.missing || *self.older() == Older::Loading,
            Search::Yours(_) => true,
        };
        said.then_some(search)
    }

    /// A key was pressed: how the search ended has been said.
    pub(super) fn heard_of_search(&mut self) {
        let goes_on = |search: &Search| match search {
            Search::Mention(sought) => !sought.missing,
            Search::Yours(sought) => matches!(sought, yours::Sought::Looking { .. }),
        };
        self.search = self.search.take().filter(goes_on);
    }

    /// The place you're in at its newest message, whatever it looked for.
    pub(super) fn show_newest(&mut self) {
        self.search = None;
        self.go_to(Place::Newest);
    }
}
