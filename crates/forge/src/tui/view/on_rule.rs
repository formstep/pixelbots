//! The words set into the rule under a page: the prompt's, or the footer's
//! where the prompt is hidden. Whoever has something to say there gives its
//! words; where they stand, which of them give way and what a click on them
//! does is decided here.

use super::links::note_links_in;
use super::{MARGIN, Theme, inside};
use crate::tui::app::App;
use crate::tui::spots::Target;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

/// What's said at the right of the rule.
pub(super) struct AtRight {
    pub words: Line<'static>,
    /// Where a click on them goes.
    pub click: Option<Target>,
    /// The columns of rule after them and their blank.
    pub after: u16,
}

/// Set into `rule` what's said at its `right`, and at its left what `left`
/// says in the columns it's given. What stands at the right never gives way:
/// you'd send a message to a card you can't see named, or miss what the chat
/// says below.
pub(super) fn say(
    frame: &mut Frame<'_>,
    app: &App,
    t: &Theme,
    rule: Rect,
    right: Option<AtRight>,
    left: impl FnOnce(usize) -> Option<Line<'static>>,
) {
    let text = inside(rule);
    let mut room = text.width;
    if let Some(AtRight {
        words,
        click,
        after,
    }) = right
    {
        let words = set_in(words);
        let end = rule.right().saturating_sub(after);
        let at = place(rule, end.saturating_sub(columns(&words)), &words);
        frame.render_widget(words, at);
        if let Some(click) = click {
            app.spots.note(at, click);
        }
        // A blank goes to each side of the left's words, and rule between
        // the two.
        room = at.x.saturating_sub(text.x + 2);
    }
    if let Some(words) = left(usize::from(room)) {
        let words = set_in(words);
        let at = place(rule, text.x.saturating_sub(1), &words);
        note_links_in(app, t, at, &words);
        frame.render_widget(words, at);
    }
}

/// The columns of rule after words whose text ends where the prompt's does.
pub(super) const TO_THE_EDGE: u16 = MARGIN - 1;

/// `words` with the blank each side that sets them into the rule.
fn set_in(mut words: Line<'static>) -> Line<'static> {
    words.spans.insert(0, Span::raw(" "));
    words.spans.push(Span::raw(" "));
    words
}

fn columns(words: &Line<'_>) -> u16 {
    u16::try_from(words.width()).unwrap_or(u16::MAX)
}

/// The cells of `rule` that `words` have from column `x` on.
fn place(rule: Rect, x: u16, words: &Line<'_>) -> Rect {
    let at = Rect {
        x,
        width: columns(words),
        ..rule
    };
    at.intersection(rule)
}
