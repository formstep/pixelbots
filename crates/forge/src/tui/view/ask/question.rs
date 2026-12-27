//! A bot's question to you (spec §5.5): what it asks, whole and as it wrote
//! it, then what you can answer. The choices are its words too, but the key
//! before each is Forge's, and picking one only sends those words back.

use super::Card;
use crate::tui::view::rows::Row;
use crate::tui::view::text::wrap_whole;
use crate::tui::view::words::{EDGE, bar};
use forge::columns::wide;
use forge::text::clean;
use forge_proto::QuestionAsk;

/// Said of a question whose words may be from outside.
const FROM_OUTSIDE: &str = "! This run has read content from outside. Don't answer with a secret.";

/// The question `by` asks. It's cut from its end where the card is too
/// tall; its warning and the answers stay.
pub(super) fn question(card: &mut Card<'_>, by: &str, q: &QuestionAsk) {
    card.title(&format!("{} asks you", clean(by)));
    card.gap();
    asked(card, &q.question);
    card.stay();
    card.gap();
    if q.tainted {
        card.warning(FROM_OUTSIDE);
    }
    card.answers();
}

/// A bot's `words` as it wrote them, each row behind the edge that a bot's
/// words have, the blank ones too: none can pass for a line of Forge's.
fn asked(card: &mut Card<'_>, words: &str) {
    let t = card.t;
    let room = card.inner().saturating_sub(wide(EDGE) + 1);
    for line in clean(words).trim().lines() {
        let line = line.replace('\t', "    ");
        let mut rows = wrap_whole(&[(&line, t.text)], room);
        if rows.is_empty() {
            rows.push((ratatui::text::Line::default(), None));
        }
        for (row, broken) in rows {
            let row = Row::new(0, row.spans).worded(0, broken);
            card.push(row.after(bar(EDGE, t.theirs)));
        }
    }
}
