//! The composer: what you're writing, or what you could write, on a field
//! that's lit while the keys are its own. Without color there's no field to
//! light: a rule stands over it there, and your bar beside it, as your
//! messages have. It's as tall as what's in it, up to a third of the pane,
//! and then shows the rows around the cursor. Under a page it's one row
//! until the keys are its own, and so is a draft you left there.

use super::ask::Room;
use super::first_launch;
use super::page_prompt;
use super::words::{HANG, MINE, bar};
use crate::tui::app::{App, ComposerMode, Focus};
use crate::tui::spots::Target;
use crate::tui::view::Theme;
use crate::tui::view::rows::{Row, paint};
use crate::tui::view::text::{tail_cut, whole_parts};
use forge::text::{clean, one_line};
use forge_proto::Ask;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

/// The most rows of your text it shows, however tall the terminal.
const TALLEST: usize = 12;

/// The columns your text has in a composer `width` columns wide: those
/// after the field's edge, and one is left at the end for the cursor.
pub(super) fn columns(width: u16) -> usize {
    usize::from(width.saturating_sub(HANG + 1)).max(1)
}

/// The composer's height in a channel `width` columns wide and `height`
/// rows tall.
pub(super) fn height(app: &App, width: u16, height: u16, room: Room) -> u16 {
    let most = if folded(app) {
        1
    } else {
        usize::from(height / 3).clamp(1, TALLEST)
    };
    let rows = app.composer.rows(columns(width)).len().min(most);
    u16::try_from(rows).unwrap_or(1) + 2 * blank(room)
}

/// Whether it shows a draft's first row alone: under a page the keys are on.
fn folded(app: &App) -> bool {
    app.has_page_prompt() && app.focus != Focus::Typing
}

/// The blank rows over your text, inside the field, and as many under it.
fn blank(room: Room) -> u16 {
    u16::from(room == Room::Roomy)
}

/// Draw it in `area`, [`height`] rows tall. `head` stands in the blank row
/// over your text, if there's one.
pub(super) fn compose(
    frame: &mut Frame<'_>,
    app: &App,
    t: &Theme,
    area: Rect,
    room: Room,
    head: Option<Span<'static>>,
) {
    let blank = blank(room);
    // Nothing written, the keys are a card's or a form's while one is open.
    let form = app.card().is_some() || app.launch_form().is_some();
    let typing = app.dialog.is_none()
        && app.focus == Focus::Typing
        && (!form || app.composer_mode() != ComposerMode::Empty);
    let lit = if typing { t.panel } else { Style::new() };
    let fielded = |spans: Vec<Span<'static>>| {
        let row = Row::new(0, spans).after(edge(t));
        row.fill(0, area.width, lit)
    };
    let shown = usize::from(area.height.saturating_sub(2 * blank));
    let width = columns(area.width);
    let laid = app.composer.rows(width);
    let (row, column) = app.composer.writing().place(&laid);
    let folded = folded(app);
    let first = if folded {
        0
    } else {
        (row + 1).saturating_sub(shown)
    };
    let text = app.composer.text();
    let mut rows: Vec<Row> = Vec::new();
    let mut head = head;
    rows.extend((0..blank).map(|_| fielded(head.take().into_iter().collect())));
    if app.composer.is_empty() {
        let says = whole_parts(&placeholder(app), width);
        rows.push(fielded(vec![Span::styled(says, t.muted)]));
    } else {
        rows.extend(laid.iter().skip(first).take(shown).map(|bytes| {
            let mut written = one_line(&text[bytes.clone()]);
            if folded && laid.len() > 1 {
                written = tail_cut(&format!("{written} …"), width);
            }
            fielded(vec![Span::styled(written, t.text)])
        }));
    }
    rows.extend((0..blank).map(|_| fielded(Vec::new())));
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

/// Whether a background draws the composer's field. Without color none
/// can, and a rule over it and your bar beside it mark it instead.
pub(super) fn is_field(t: &Theme) -> bool {
    t.panel.bg.is_some()
}

/// The [`HANG`] columns before your text: the field's own, or your bar.
fn edge(t: &Theme) -> [Span<'static>; 2] {
    if is_field(t) {
        [Span::raw(" "), Span::raw(" ")]
    } else {
        bar(MINE, t.text)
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
        return format!("Answer {whose}'s {what} above");
    }
    if let Some(about) = app.page_about() {
        return page_prompt::placeholder(app, about);
    }
    "Ask for something · @ a bot · / commands · ! shell".to_string()
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{App, Focus};
    use crate::tui::keys::asks::tests::{ask, show};
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use crate::tui::theme::Theme;
    use crate::tui::view::tests::{buffer, composer_area};
    use ratatui::buffer::Buffer;
    use ratatui::crossterm::event::KeyCode;
    use ratatui::layout::Rect;

    const SIZE: (u16, u16) = (100, 24);

    fn area(app: &App, (width, height): (u16, u16)) -> Rect {
        composer_area(app, width, height).expect("a composer")
    }

    /// The composer's rows in `app` drawn `size`, in color.
    fn composer(app: &App, size: (u16, u16)) -> Vec<String> {
        written(
            &buffer(app, &Theme::color(), size.0, size.1),
            area(app, size),
        )
    }

    /// What's written on each row of `area`.
    fn written(drawn: &Buffer, area: Rect) -> Vec<String> {
        let row = |y| {
            area.columns()
                .map(move |column| drawn[(column.x, y)].symbol())
        };
        let rows = area.rows().map(|at| row(at.y).collect::<String>());
        rows.map(|row| row.trim().to_string()).collect()
    }

    /// Whether every cell of the composer is on the panel's background, or
    /// none is.
    fn lit(app: &App) -> Option<bool> {
        let t = Theme::color();
        let drawn = buffer(app, &t, SIZE.0, SIZE.1);
        let cells = area(app, SIZE).positions();
        let lit: Vec<bool> = cells.map(|at| Some(drawn[at].bg) == t.panel.bg).collect();
        let all = lit.iter().all(|lit| *lit);
        (all || !lit.contains(&true)).then_some(all)
    }

    #[test]
    fn what_you_could_write_loses_whole_parts_in_a_narrow_terminal() {
        let app = with_bots();
        let all = "Ask for something · @ a bot · / commands · ! shell";
        assert_eq!(composer(&app, SIZE), [all]);
        let some = "Ask for something · @ a bot · / commands";
        assert_eq!(composer(&app, (80, 24)), [some]);
    }

    #[test]
    fn it_grows_with_what_you_write_and_follows_the_cursor() {
        let mut app = with_bots();
        type_text(&mut app, "one");
        assert_eq!(composer(&app, SIZE), ["one"]);
        assert!(app.paste("\ntwo\nthree\n").is_empty());
        assert_eq!(composer(&app, SIZE), ["one", "two", "three"]);
        assert_eq!(
            composer(&app, (100, 40)),
            ["", "one", "two", "three", ""],
            "blank rows around it where there's room"
        );
        app.paste(&"\nmore".repeat(20));
        app.paste("\nlast");
        let rows = composer(&app, SIZE);
        assert!(rows.len() <= 7, "a third of the pane: {rows:?}");
        assert_eq!(rows.last().map(String::as_str), Some("last"));
        for _ in 0..30 {
            press(&mut app, KeyCode::Up);
        }
        let rows = composer(&app, SIZE);
        assert_eq!(rows.first().map(String::as_str), Some("one"));
    }

    #[test]
    fn a_long_line_wraps_at_words() {
        let mut app = with_bots();
        type_text(&mut app, &"flaky checkout ".repeat(6));
        let rows = composer(&app, (80, 24));
        assert!(rows.len() == 2, "{rows:?}");
        assert!(
            rows[0].ends_with("checkout") || rows[0].ends_with("flaky"),
            "{rows:?}"
        );
    }

    #[test]
    fn its_field_is_lit_only_while_the_keys_are_its_own() {
        let mut app = with_bots();
        assert_eq!(lit(&app), Some(true), "empty, the keys its own");
        type_text(&mut app, "one");
        assert_eq!(lit(&app), Some(true), "written in");
        app.focus = Focus::Navigating;
        assert_eq!(lit(&app), Some(false), "the keys move between screens");

        let mut asked = with_bots();
        show(
            &mut asked,
            vec![ask(7, "all", "cargo test", &["cargo test"])],
        );
        assert_eq!(lit(&asked), Some(false), "the keys are the ask's");
        press(&mut asked, KeyCode::Char('e'));
        assert_eq!(lit(&asked), Some(true), "the ask's command, being edited");
    }

    /// A field is a background. Where there's none, the composer is marked
    /// as it was before it had one.
    #[test]
    fn without_color_a_rule_and_your_bar_mark_it() {
        let app = with_bots();
        let its = area(&app, SIZE);
        let over = Rect::new(its.x, its.y - 1, its.width, 1);
        let marks = |t: &Theme| {
            let drawn = buffer(&app, t, SIZE.0, SIZE.1);
            (written(&drawn, over).concat(), written(&drawn, its))
        };
        let (rule, rows) = marks(&Theme::plain());
        assert_eq!(rule, "─".repeat(usize::from(its.width)));
        assert_eq!(
            rows,
            ["▌ Ask for something · @ a bot · / commands · ! shell"]
        );
        let (rule, rows) = marks(&Theme::color());
        assert_eq!(rule, "", "nothing over its field");
        assert_eq!(rows, ["Ask for something · @ a bot · / commands · ! shell"]);
    }
}
