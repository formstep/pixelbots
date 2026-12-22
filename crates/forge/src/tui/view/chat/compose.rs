//! The composer: what you're writing, or what you could write, with your
//! bar beside it, as your messages have. It's as tall as what's in it, up
//! to a third of the pane, and then shows the rows around the cursor.

use super::{HANG, Room, first_launch};
use crate::tui::app::{App, ComposerMode, Focus};
use crate::tui::spots::Target;
use crate::tui::view::Theme;
use crate::tui::view::rows::{Row, paint};
use crate::tui::view::text::whole_parts;
use crate::tui::view::words::{MINE, bar};
use forge::text::{clean, one_line};
use forge_proto::Ask;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The most rows of your text it shows, however tall the terminal.
const TALLEST: usize = 12;

/// The columns your text has in a composer `width` columns wide: those
/// after the bar, and one is left at the end for the cursor.
pub(super) fn columns(width: u16) -> usize {
    usize::from(width.saturating_sub(HANG + 1)).max(1)
}

/// The composer's height in a channel `width` columns wide and `height`
/// rows tall.
pub(super) fn height(app: &App, width: u16, height: u16, room: Room) -> u16 {
    let most = usize::from(height / 3).clamp(1, TALLEST);
    let rows = app.composer.rows(columns(width)).len().min(most);
    u16::try_from(rows).unwrap_or(1) + 2 * blank(room)
}

/// The blank rows over your text, beside your bar, and as many under it.
fn blank(room: Room) -> u16 {
    u16::from(room == Room::Roomy)
}

/// Draw it in `area`, [`height`] rows tall.
pub(super) fn compose(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect, room: Room) {
    let blank = blank(room);
    // Nothing written, the keys are a card's or a form's while one is open.
    let form = app.card().is_some() || app.launch_form().is_some();
    let typing = app.dialog.is_none()
        && app.focus == Focus::Typing
        && (!form || app.composer_mode() != ComposerMode::Empty);
    let yours = if typing { t.accent } else { t.muted };
    let barred = |spans: Vec<Span<'static>>| {
        let bar = bar(MINE, yours).to_vec();
        Row::new(0, [bar, spans].concat())
    };
    let shown = usize::from(area.height.saturating_sub(2 * blank));
    let width = columns(area.width);
    let laid = app.composer.rows(width);
    let (row, column) = app.composer.writing().place(&laid);
    let first = (row + 1).saturating_sub(shown);
    let text = app.composer.text();
    let mut rows: Vec<Row> = Vec::new();
    rows.extend((0..blank).map(|_| barred(Vec::new())));
    if app.composer.is_empty() {
        let says = whole_parts(&placeholder(app), width);
        rows.push(barred(vec![Span::styled(says, t.muted)]));
    } else {
        rows.extend(laid.iter().skip(first).take(shown).map(|bytes| {
            let written = one_line(&text[bytes.clone()]);
            barred(vec![Span::styled(written, t.text)])
        }));
    }
    rows.extend((0..blank).map(|_| barred(Vec::new())));
    paint(frame, area, &rows);
    let text = Rect {
        x: area.x + HANG,
        y: area.y + blank,
        ..area
    };
    app.spots.note(area, Target::Composer { text, first });

    if typing {
        let right = |columns: usize| area.x + HANG + u16::try_from(columns).unwrap_or(u16::MAX / 2);
        let down = area.y + blank + u16::try_from(row.saturating_sub(first)).unwrap_or(0);
        frame.set_cursor_position((right(column.min(width)), down));
    }
}

/// What you could write, or what the keys do instead, while it's empty.
fn placeholder(app: &App) -> String {
    if let Some(form) = app.launch_form() {
        return first_launch::placeholder(form).to_string();
    }
    if let Some(ask) = app.card() {
        let whose = clean(&ask.requested_by);
        let what = match &ask.ask {
            Ask::Mention(_) => "mention",
            _ => "request",
        };
        return format!("Answer {whose}'s {what} above · esc to answer later");
    }
    "Ask for something · @ a bot · / commands · ! shell".to_string()
}

#[cfg(test)]
mod tests {
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use crate::tui::view::tests::screen;
    use ratatui::crossterm::event::KeyCode;

    /// The composer's rows in a drawn chat: those with your bar at its end.
    fn composer(text: &str) -> Vec<&str> {
        let rows: Vec<&str> = text.lines().collect();
        let rule = rows.iter().rposition(|r| r.contains('├')).expect("a rule");
        let bars = rows[rule..].iter().filter_map(|r| r.split('▌').nth(1));
        bars.map(str::trim).collect()
    }

    #[test]
    fn what_you_could_write_loses_whole_parts_in_a_narrow_terminal() {
        let app = with_bots();
        let all = "Ask for something · @ a bot · / commands · ! shell";
        assert_eq!(composer(&screen(&app, 100, 24)), [all]);
        let some = "Ask for something · @ a bot · / commands";
        assert_eq!(composer(&screen(&app, 80, 24)), [some]);
    }

    #[test]
    fn it_grows_with_what_you_write_and_follows_the_cursor() {
        let mut app = with_bots();
        type_text(&mut app, "one");
        assert_eq!(composer(&screen(&app, 100, 24)), ["one"]);
        assert!(app.paste("\ntwo\nthree\n").is_empty());
        assert_eq!(composer(&screen(&app, 100, 24)), ["one", "two", "three"]);
        assert_eq!(
            composer(&screen(&app, 100, 40)),
            ["", "one", "two", "three", ""],
            "blank rows around it where there's room"
        );
        app.paste(&"\nmore".repeat(20));
        app.paste("\nlast");
        let rows = screen(&app, 100, 24);
        let rows = composer(&rows);
        assert!(rows.len() <= 7, "a third of the pane: {rows:?}");
        assert_eq!(rows.last(), Some(&"last"));
        for _ in 0..30 {
            press(&mut app, KeyCode::Up);
        }
        assert_eq!(composer(&screen(&app, 100, 24)).first(), Some(&"one"));
    }

    #[test]
    fn a_long_line_wraps_at_words() {
        let mut app = with_bots();
        type_text(&mut app, &"flaky checkout ".repeat(6));
        let text = screen(&app, 80, 24);
        let rows = composer(&text);
        assert!(rows.len() == 2, "{text}");
        assert!(
            rows[0].ends_with("checkout") || rows[0].ends_with("flaky"),
            "{text}"
        );
    }
}
