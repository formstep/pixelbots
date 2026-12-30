//! What messages say, as rows laid out before. A chat is drawn at every
//! frame of a spinner and read again at every notch of the wheel, and
//! laying its words out is nearly all of that work. They're found by all
//! that their rows come from, so what's kept is never out of date. What the
//! rows look like is [`words`](super::super::words)'s to say.

use super::Theme;
use crate::tui::view::rows::Row;
use crate::tui::view::words::Words;
use forge_text::markup::Reply;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

/// How many times the chat is laid out before rows it didn't need since
/// are forgotten: a wheel's notch and a frame, in turn, need two of each.
const KEPT_FOR: u64 = 32;

/// Whose words they are, which decides how they're drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Said {
    /// A card's own text, in which nothing of a bot's stands unmarked.
    OnACard,
    ByYou,
    ByBot(Reply),
}

/// The rows of one text, and all that made them but the text.
struct Kept {
    said: Said,
    width: usize,
    links: Vec<Range<usize>>,
    you: Vec<Range<usize>>,
    theme: Theme,
    rows: Rc<[Row]>,
    /// The chat's layout that last needed them.
    needed: u64,
}

#[derive(Default)]
struct Texts {
    by_text: HashMap<String, Vec<Kept>>,
    /// How many times the chat was laid out.
    layouts: u64,
    /// How many texts were, each time anew.
    made: usize,
}

/// The rows of the messages laid out lately.
#[derive(Default)]
pub(in crate::tui) struct Laid(RefCell<Texts>);

impl std::fmt::Debug for Laid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Laid")
    }
}

impl Laid {
    /// The rows of `words`.
    pub(super) fn rows(&self, words: Words<'_>, said: Said) -> Rc<[Row]> {
        let texts = &mut *self.0.borrow_mut();
        let now = texts.layouts;
        let same = |kept: &&mut Kept| {
            kept.said == said
                && kept.width == words.width
                && kept.links == words.links
                && kept.you == words.you
                && kept.theme == *words.t
        };
        let mut kept = texts.by_text.get_mut(words.text).into_iter().flatten();
        if let Some(kept) = kept.find(same) {
            kept.needed = now;
            return Rc::clone(&kept.rows);
        }
        let rows: Rc<[Row]> = match said {
            Said::OnACard => words.page(),
            Said::ByYou => words.yours(),
            Said::ByBot(reply) => words.bots(reply),
        }
        .into();
        let made = Kept {
            said,
            width: words.width,
            links: words.links,
            you: words.you,
            theme: *words.t,
            rows: Rc::clone(&rows),
            needed: now,
        };
        texts.made += 1;
        let of_text = texts.by_text.entry(words.text.to_string()).or_default();
        of_text.push(made);
        rows
    }

    /// The chat is laid out once more: forget what it no longer needs.
    pub(super) fn next_layout(&self) {
        let texts = &mut *self.0.borrow_mut();
        texts.layouts += 1;
        let now = texts.layouts;
        texts.by_text.retain(|_, of_text| {
            of_text.retain(|kept| now - kept.needed <= KEPT_FOR);
            !of_text.is_empty()
        });
    }

    /// How many texts were laid out so far, and how many are kept.
    #[cfg(test)]
    pub(in crate::tui) fn counts(&self) -> (usize, usize) {
        let texts = self.0.borrow();
        (texts.made, texts.by_text.len())
    }
}

#[cfg(test)]
mod tests {
    use super::KEPT_FOR;
    use crate::tui::app::tests::{message, posted};
    use crate::tui::app::{App, Msg};
    use crate::tui::theme::Theme;
    use crate::tui::view::tests::{app, buffer};

    /// A chat of `many` messages, each with a mark, drawn once.
    fn drawn(many: i64) -> App {
        let mut app = app();
        app.update(Msg::Resized {
            width: 120,
            height: 32,
        });
        for i in 0..many {
            let text = format!("**{i}** is what it said");
            let said = message(100 + i, "all", "developer", "bot", &text);
            app.update(posted(100 + i, &said));
        }
        buffer(&app, &Theme::color(), 120, 32);
        app
    }

    #[test]
    fn a_frame_or_a_notch_of_the_wheel_lays_out_no_message_again() {
        let mut app = drawn(40);
        // Where a scroll ends is read from the rows the frame was drawn of.
        let (made, _) = app.laid.counts();
        for _ in 0..3 {
            app.scroll_chat(-3);
            buffer(&app, &Theme::color(), 120, 32);
        }
        assert_eq!(app.laid.counts().0, made);
        // Another message is laid out by itself.
        app.update(posted(200, &message(200, "all", "qa", "bot", "one more")));
        buffer(&app, &Theme::color(), 120, 32);
        assert_eq!(app.laid.counts().0, made + 1);
    }

    #[test]
    fn a_message_is_laid_out_anew_for_another_width_or_other_colors() {
        let app = drawn(5);
        let (made, _) = app.laid.counts();
        let narrow = buffer(&app, &Theme::color(), 80, 24);
        let plain = buffer(&app, &Theme::plain(), 120, 32);
        assert_eq!(app.laid.counts().0, made * 3);
        let again = [
            buffer(&app, &Theme::color(), 80, 24),
            buffer(&app, &Theme::plain(), 120, 32),
        ];
        assert_eq!([narrow, plain], again, "as it was laid out first");
    }

    #[test]
    fn what_a_chat_no_longer_shows_is_forgotten() {
        let mut app = drawn(40);
        let (_, kept) = app.laid.counts();
        assert!(kept >= 40, "{kept}");
        app.open("shop");
        for _ in 0..=KEPT_FOR {
            buffer(&app, &Theme::color(), 120, 32);
        }
        assert_eq!(app.laid.counts().1, 0);
    }
}
