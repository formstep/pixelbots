//! A card's number that opens its card (spec §6.2): how it's drawn, and
//! where on the screen a click finds it. Only a card the board has is a
//! link, wherever its number stands.

use super::Theme;
use super::rows::Row;
use super::text::tail_cut;
use crate::tui::app::App;
use crate::tui::spots::Target;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// How a card's number is drawn where it can be opened.
pub(super) fn link(t: &Theme) -> Style {
    t.accent.add_modifier(Modifier::UNDERLINED)
}

/// Forge's own `text` cut to `room` columns, the cards it names as links.
pub(super) fn linked(app: &App, text: &str, t: &Theme, room: usize) -> Vec<Span<'static>> {
    linked_in(app, (text, t.text), t, room)
}

/// [`linked`], what isn't a link in `style`.
pub(super) fn linked_in(
    app: &App,
    (text, style): (&str, Style),
    t: &Theme,
    room: usize,
) -> Vec<Span<'static>> {
    let shown = tail_cut(text, room);
    // A number the cut went through names another card.
    let whole = |end: usize| text.len() == shown.len() || end < shown.len() - "…".len();
    let mut spans = Vec::new();
    let mut from = 0;
    for at in app.links(text) {
        if !whole(at.end) {
            break;
        }
        spans.push(Span::styled(shown[from..at.start].to_string(), style));
        spans.push(Span::styled(shown[at.clone()].to_string(), link(t)));
        from = at.end;
    }
    spans.push(Span::styled(shown[from..].to_string(), style));
    spans
}

/// Note where the links to cards are in the rows `shown` in `area`: a click
/// on one opens its card.
pub(super) fn note_links(app: &App, t: &Theme, area: Rect, shown: &[Row]) {
    for (y, row) in (area.y..area.bottom()).zip(shown) {
        note_links_in(app, t, Rect { y, ..area }, &row.line);
    }
}

/// The same for one `line` on the first row of `area`.
pub(super) fn note_links_in(app: &App, t: &Theme, area: Rect, line: &Line<'_>) {
    let mut x = area.x;
    for span in &line.spans {
        let width = u16::try_from(span.width()).unwrap_or(u16::MAX);
        let card = span.content.strip_prefix('#').map(str::parse);
        if let Some(Ok(card)) = card
            && span.style == link(t)
        {
            app.spots
                .note(Rect::new(x, area.y, width, 1), Target::Link(card));
        }
        x = x.saturating_add(width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::view::board::tests::on_board;

    #[test]
    fn a_number_cut_in_two_or_not_on_the_board_is_no_link() {
        let (app, t) = (on_board(), Theme::color());
        let links = |text: &str, room: usize| -> Vec<String> {
            let spans = linked(&app, text, &t, room);
            let shown: String = spans.iter().map(|s| s.content.as_ref()).collect();
            assert_eq!(shown, tail_cut(text, room));
            let links = spans.into_iter().filter(|s| s.style == link(&t));
            links.map(|s| s.content.into_owned()).collect()
        };
        assert_eq!(links("#63, #64 start, not #777", 40), ["#63", "#64"]);
        assert_eq!(links("#63, #64 start", 8), ["#63"], "#64 is `#6…`");
    }
}
