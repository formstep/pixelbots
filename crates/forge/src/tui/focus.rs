//! What the keys act on (spec §17.3). There's one answer, and it always fits
//! the place you're in and the terminal's width: whoever wants the keys
//! elsewhere asks for a [`Focus`] and gets the nearest one there is, here
//! and nowhere else. When a place or the size changes it's fitted anew.

use super::app::{App, Screen};
use super::keys::KeyMode;

/// What the keys act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Writing in the composer, the chat's or under a page: letters are
    /// text.
    Typing,
    /// The places over the whole screen, where a terminal is too narrow for
    /// the sidebar. The page isn't on screen then.
    Places,
    /// Out of the page: in the sidebar, where ↑/↓ go to another place and
    /// ←/→ to another view, or in a terminal too narrow for it on the page's
    /// views.
    Navigating,
    /// In a screen's own list or text (a project's cards, the runs, what's
    /// said on a card): ↑/↓ move in it and letters act on what's selected.
    Within,
}

/// The part of the screen whose lit row the keys move. It follows from the
/// focus and from what's open over the page ([`App::key_mode`]), so a page
/// never lights a row the keys don't move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeysOn {
    /// The places: in the sidebar, or over the whole screen.
    Places,
    /// The page's views in the header, where no sidebar stands beside them.
    Views,
    /// The page's own list or text.
    Page,
    /// What stands over the page or under it and shows by itself that it
    /// has the keys: the prompt, an ask, a form.
    Over,
}

/// The focus the app has, which only this module sets.
#[derive(Debug)]
pub struct Keys(Focus);

impl Default for Keys {
    /// A chat is written in.
    fn default() -> Self {
        Self(Focus::Typing)
    }
}

impl App {
    /// What the keys act on now.
    pub fn focus(&self) -> Focus {
        self.keys.0
    }

    /// Put the keys on `wanted`, or on the nearest there is in this place. A
    /// form they come to from out of the page settles anew.
    pub(in crate::tui) fn put_keys(&mut self, wanted: Focus) {
        let was_out = self.out_of_the_page();
        self.keys.0 = self.nearest(wanted);
        if self.out_of_the_page() {
            return;
        }
        self.moves.on_new = None;
        if was_out {
            self.forms_unseen();
        }
    }

    /// The place or the terminal's size changed: the keys stay on their step
    /// if it's still there, and else go to the nearest.
    pub(in crate::tui) fn settle_focus(&mut self) {
        self.put_keys(self.focus());
    }

    /// Whether the keys are out of the page: they go to other places and
    /// views, and nothing on the page is theirs.
    pub fn out_of_the_page(&self) -> bool {
        matches!(self.focus(), Focus::Navigating | Focus::Places)
    }

    /// The part of the screen that has the keys now.
    pub fn keys_on(&self) -> KeysOn {
        match self.key_mode() {
            KeyMode::Navigating(_) if self.panes.has_sidebar() || !self.page_on_screen() => {
                KeysOn::Places
            }
            KeyMode::Navigating(_) => KeysOn::Views,
            // A secret's value is written on its own line of the list.
            KeyMode::Within(_) | KeyMode::Entering(Screen::Settings) | KeyMode::ModelSettings => {
                KeysOn::Page
            }
            KeyMode::Warning
            | KeyMode::Form
            | KeyMode::AskEdit(_)
            | KeyMode::SayingNo(_)
            | KeyMode::Card { .. }
            | KeyMode::Install { .. }
            | KeyMode::NewFactory
            | KeyMode::Launch { .. }
            | KeyMode::Completing(_)
            | KeyMode::Typing(_)
            | KeyMode::Entering(_) => KeysOn::Over,
        }
    }

    /// Whether the page is on screen, and not the places in its stead: what
    /// can't be seen is neither answered nor stopped, and doesn't settle.
    pub fn page_on_screen(&self) -> bool {
        self.focus() != Focus::Places
    }

    /// A chat has no list, so out of its prompt you're out of the page. The
    /// places have the whole screen only where there's no sidebar and another
    /// to go to, and there a page without views has no step between it and
    /// them, nor has a row that's no place.
    fn nearest(&self, wanted: Focus) -> Focus {
        let wanted = match wanted {
            Focus::Within if self.screen == Screen::Chat => Focus::Navigating,
            wanted => wanted,
        };
        let beside = self.panes.has_sidebar();
        let without_views =
            || self.on_new().is_some() || self.views_of(&self.place_lit()).is_empty();
        match wanted {
            Focus::Places if beside || !self.has_other_stops() => Focus::Navigating,
            Focus::Navigating if !beside && without_views() => Focus::Places,
            wanted => wanted,
        }
    }
}
