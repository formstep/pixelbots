//! How far you've read the open item on Waiting, where it's taller than the
//! page (spec §17.3): `pgup`/`pgdn` and the wheel read on in it, and open no
//! other. Its keys answer it only while its answers are in view: pressed
//! before that, one of them only brings them back.

use crate::tui::app::{App, Screen};
use crate::tui::view::{self, Reading};

impl App {
    /// The first row that shows of what stands under the open item's first.
    pub fn read_on_from(&self) -> usize {
        self.waiting_at.from
    }

    /// Whether the open item's answers are in view, and so its keys act.
    pub fn answers_in_view(&self) -> bool {
        view::waiting_answers_from(self).is_none()
    }

    /// Read on in the open item, `to` a row of it.
    pub(in crate::tui) fn read_open(&mut self, to: impl FnOnce(Reading) -> usize) {
        let Some(reading) = view::waiting_reading(self) else {
            return;
        };
        self.waiting_at.from = to(reading);
        if !self.answers_in_view() {
            self.unseen();
        }
    }

    /// The open item's answers are in view again. Whether they weren't until
    /// now: then it settles anew before it takes a key.
    pub(in crate::tui) fn back_to_the_answers(&mut self) -> bool {
        if self.screen != Screen::Waiting {
            return false;
        }
        let Some(from) = view::waiting_answers_from(self) else {
            return false;
        };
        self.waiting_at.from = from;
        self.unseen();
        true
    }
}

#[cfg(test)]
mod tests;
