//! The composer: what you're writing, or what you could write, in the
//! prompt at the foot of every screen (`page_prompt` lays it out, between
//! its rule and the footer's), with a blank row over it and under it where
//! there's room. A chevron marks the input. The cursor is in it while the
//! keys are its own. Your text has as many rows as it needs, up to a third
//! of the body, and then shows those around the cursor; while the keys are
//! elsewhere it has one, and so has a draft you left there.

use super::first_launch;
use super::page_prompt;
use crate::tui::app::{App, ComposerMode, Focus, Screen};
use crate::tui::spots::Target;
use crate::tui::view::Theme;
use crate::tui::view::rows::{Row, paint_targets};
use crate::tui::view::text::{tail_cut, whole_parts};
use forge::text::{clean, one_line};
use forge_proto::Ask;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The most rows of your text it shows, however tall the terminal.
const TALLEST: usize = 12;

/// The columns your text has in a composer `width` columns wide: one is
/// left at the end for the cursor.
pub(super) fn columns(width: u16) -> usize {
    usize::from(width.saturating_sub(1)).max(1)
}

/// The rows your text takes in a body `width` columns wide and `height`
/// rows tall.
pub(super) fn rows(app: &App, width: u16, height: u16) -> u16 {
    let most = if folded(app) {
        1
    } else {
        usize::from(height / 3).clamp(1, TALLEST)
    };
    let rows = app.composer.rows(columns(width)).len().min(most);
    u16::try_from(rows).unwrap_or(1)
}

/// Whether it shows a draft's first row alone: the keys are elsewhere.
fn folded(app: &App) -> bool {
    app.focus() != Focus::Typing
}

/// Draw it in `area`: your text's [`rows`], and `pad` blank ones over them
/// and under them.
pub(super) fn compose(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect, pad: u16) {
    // Nothing written, the keys are an ask's or a form's while one is open.
    let asks = app.card().is_some() && app.screen == Screen::Chat;
    let form = asks || app.launch_form().is_some();
    let typing = app.dialog.is_none()
        && app.focus() == Focus::Typing
        && (!form || app.composer_mode() != ComposerMode::Empty);
    let row = |written: Span<'static>| Row::new(0, vec![written]);
    let text_area = Rect {
        y: area.y + pad,
        height: area.height.saturating_sub(2 * pad),
        ..area
    };
    let shown = usize::from(text_area.height);
    let width = columns(area.width);
    let laid = app.composer.rows(width);
    let (at, column) = app.composer.writing().place(&laid);
    let folded = folded(app);
    let first = if folded {
        0
    } else {
        (at + 1).saturating_sub(shown)
    };
    let text = app.composer.text();
    let blank = || (0..pad).map(|_| Row::blank());
    let mut rows: Vec<Row> = blank().collect();
    if app.composer.is_empty() {
        let says = whole_parts(&placeholder(app, width), width);
        // Keep the recipient legible and the optional shortcuts quieter.
        let split = says.find(" · ").unwrap_or(says.len());
        let (to, hints) = says.split_at(split);
        rows.push(Row::new(
            0,
            vec![
                Span::styled(to.to_owned(), if typing { t.strong } else { t.text }),
                Span::styled(hints.to_owned(), t.muted),
            ],
        ));
    } else {
        rows.extend(laid.iter().skip(first).take(shown).map(|bytes| {
            let mut written = one_line(&text[bytes.clone()]);
            if folded && laid.len() > 1 {
                written = tail_cut(&format!("{written} …"), width);
            }
            row(Span::styled(written, t.text))
        }));
    }
    rows.extend(blank());
    paint_targets(frame, &app.spots, area, &rows);
    let target = Target::Composer {
        text: text_area,
        first,
    };
    // Use the existing margin so wrapping, cursor and selection stay put.
    // A click on the mark lands before the first visible character.
    if !text_area.is_empty() && (!form || app.no_to().is_some()) {
        let mark = Rect::new(text_area.x.saturating_sub(2), text_area.y, 1, 1);
        frame.render_widget(
            Span::styled("❯", if typing { t.accent } else { t.muted }),
            mark,
        );
        app.spots.note(Rect { width: 2, ..mark }, target.clone());
    }
    app.spots.note(area, target);

    if typing {
        let right = u16::try_from(column.min(width)).unwrap_or(u16::MAX / 2);
        let down = u16::try_from(at.saturating_sub(first)).unwrap_or(0);
        frame.set_cursor_position((text_area.x + right, text_area.y + down));
    }
}

/// What you could write, or what the keys do instead, while it's empty, with
/// `width` columns to say it in.
fn placeholder(app: &App, width: usize) -> String {
    if let Some(form) = app.launch_form() {
        return first_launch::placeholder(form).to_string();
    }
    if app.no_to().is_some() {
        // Gone, the ask takes no words any more, and the rule says so.
        return app
            .saying_no_to()
            .map_or_else(String::new, |ask| match ask.ask {
                Ask::Done(_) => "What's missing?".into(),
                Ask::Question(_) => format!("Your answer to {}", clean(&ask.requested_by)),
                _ => "Say why, or what to do instead, if you like".into(),
            });
    }
    // On a page it says where a message there goes, whoever has the keys.
    if let Some(ask) = app.card().filter(|_| app.screen == Screen::Chat) {
        let whose = clean(&ask.requested_by);
        let what = match &ask.ask {
            Ask::Mention(_) => "mention",
            Ask::Done(_) | Ask::Question(_) => "question",
            _ => "request",
        };
        return format!("Answer {whose}'s {what} above");
    }
    match app.page_about() {
        Some(about) => page_prompt::placeholder(app, about, width),
        None if app.in_project().is_some() => page_prompt::in_a_project(app),
        None => page_prompt::to_the_lead(app, "", " · / commands"),
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{App, Focus, Msg};
    use crate::tui::keys::asks::tests::{ask, show};
    use crate::tui::keys::tests::{in_shop, press, type_text, with_bots};
    use crate::tui::mouse::tests::click;
    use crate::tui::project::tests::resize;
    use crate::tui::projects::tests::{listed, shop};
    use crate::tui::theme::Theme;
    use crate::tui::view::tests::{buffer, composer_area, cursor};
    use forge_proto::ProjectInfo;
    use ratatui::crossterm::event::KeyCode;
    use ratatui::layout::{Position, Rect};

    const SIZE: (u16, u16) = (100, 24);
    /// Tall enough for a blank row over your text and under it.
    const TALL: (u16, u16) = (100, 40);

    fn area(app: &App, (width, height): (u16, u16)) -> Rect {
        composer_area(app, width, height).expect("a composer")
    }

    /// What's written on each row of the composer in `app` drawn `size`,
    /// from its first column.
    fn composer(app: &App, size: (u16, u16)) -> Vec<String> {
        let drawn = buffer(app, &Theme::color(), size.0, size.1);
        let area = area(app, size);
        let row = |at: Rect| -> String { at.positions().map(|at| drawn[at].symbol()).collect() };
        let rows = area.rows().map(row);
        rows.map(|row| {
            assert!(!row.starts_with(' ') || row.trim().is_empty(), "{row:?}");
            row.trim().to_string()
        })
        .collect()
    }

    #[test]
    fn the_prompt_mark_takes_focus_without_moving_the_text() {
        let mut app = with_bots();
        let (width, height) = SIZE;
        app.update(Msg::Resized { width, height });
        app.put_keys(Focus::Navigating);
        let text = area(&app, SIZE);
        let mark = Position::new(text.x - 2, text.y);
        for theme in [Theme::color(), Theme::plain()] {
            let drawn = buffer(&app, &theme, width, height);
            assert_eq!(drawn[mark].symbol(), "❯");
            assert_eq!(drawn[(text.x, text.y)].symbol(), "W");
        }
        click(&mut app, mark);
        assert_eq!(
            cursor(&app, width, height),
            Some(Position::new(text.x, text.y))
        );
        let theme = Theme::color();
        assert_eq!(
            buffer(&app, &theme, width, height)[mark].fg,
            theme.accent.fg.unwrap()
        );
    }

    #[test]
    fn what_you_could_write_loses_whole_parts_in_a_narrow_terminal() {
        let app = with_bots();
        let all = "Write to lead · @ another bot · / commands";
        assert_eq!(composer(&app, SIZE), [all]);
        assert_eq!(composer(&app, (60, 20)), [all]);
        let some = "Write to lead · @ another bot";
        assert_eq!(composer(&app, (40, 24)), [some]);
        assert_eq!(composer(&app, (30, 24)), ["Write to lead"]);
    }

    /// The factory's chat names its lead, or nobody where there's none; a
    /// project's chat the project, whoever answers there.
    #[test]
    fn a_chat_says_where_a_message_without_an_at_goes() {
        for (answers, factory, project) in [
            (
                Some("lead"),
                "Write to lead · @ another bot",
                "Write to shop · @ a bot",
            ),
            // With one bot there's no other to name.
            (None, "@ a bot to ask it", "Write to shop"),
        ] {
            let mut app = with_bots();
            app.bots.retain(|bot| answers.is_some() || bot.id != "lead");
            app.update(listed(vec![ProjectInfo {
                answers: answers.map(Into::into),
                ..shop(&["developer"])
            }]));
            for (open, asks) in [("all", factory), ("shop", project)] {
                app.open(open);
                let all = format!("{asks} · / commands");
                assert_eq!(composer(&app, SIZE), [all], "{open}");
            }
        }
    }

    /// What you write on a bot's page goes to it, in the factory's chat.
    #[test]
    fn a_bots_page_says_whom_it_asks_and_where() {
        let mut app = with_bots();
        app.go_to_bot("developer", crate::tui::places::View::Work);
        let all = "Write to developer in the factory's chat · @ another bot";
        assert_eq!(composer(&app, SIZE), [all]);
    }

    #[test]
    fn it_grows_with_what_you_write_and_follows_the_cursor() {
        let mut app = with_bots();
        type_text(&mut app, "one");
        assert_eq!(composer(&app, SIZE), ["one"]);
        assert!(app.paste("\ntwo\nthree\n").is_empty());
        assert_eq!(composer(&app, SIZE), ["one", "two", "three"]);
        app.paste(&"\nmore".repeat(20));
        app.paste("\nlast");
        let rows = composer(&app, SIZE);
        assert!(rows.len() <= 7, "a third of the body: {rows:?}");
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

    /// The blank rows are there while you write and while you don't, and
    /// what you write doesn't take them.
    #[test]
    fn your_text_has_a_blank_row_over_it_and_under_it_where_theres_room() {
        let mut app = with_bots();
        let empty = "Write to lead · @ another bot · / commands";
        for (size, rows) in [
            ((100, 37), [empty].as_slice()),
            ((100, 38), &["", empty, ""]),
            (TALL, &["", empty, ""]),
        ] {
            resize(&mut app, size);
            assert_eq!(composer(&app, size), rows, "{size:?}");
        }
        type_text(&mut app, "one");
        assert_eq!(composer(&app, TALL), ["", "one", ""]);
        app.paste("\ntwo\nthree");
        assert_eq!(composer(&app, TALL), ["", "one", "two", "three", ""]);
        assert_eq!(composer(&app, SIZE), ["one", "two", "three"]);
        press(&mut app, KeyCode::Esc);
        assert_eq!(composer(&app, TALL), ["", "one …", ""], "a draft you left");
    }

    #[test]
    fn the_cursor_and_a_click_are_in_your_text_and_not_in_the_blank_rows() {
        for (size, over) in [(SIZE, 0), (TALL, 1)] {
            let mut app = with_bots();
            app.update(Msg::Resized {
                width: size.0,
                height: size.1,
            });
            type_text(&mut app, "one");
            app.paste("\ntwo");
            let area = area(&app, size);
            assert_eq!(area.height, 2 + 2 * over, "{size:?}");
            let text = Position::new(area.x, area.y + over);
            let at = cursor(&app, size.0, size.1);
            assert_eq!(at, Some(Position::new(text.x + 3, text.y + 1)), "{size:?}");
            // A blank row is the row of text it's beside.
            for (y, row) in (area.y..area.bottom()).zip(match over {
                0 => vec![0, 1],
                _ => vec![0, 0, 1, 1],
            }) {
                click(&mut app, Position::new(text.x + 1, y));
                let at = cursor(&app, size.0, size.1);
                assert_eq!(at, Some(Position::new(text.x + 1, text.y + row)), "{y}");
            }
        }
    }

    #[test]
    fn the_cursor_is_in_it_only_while_the_keys_are_its_own() {
        for size in [SIZE, TALL] {
            let its_own = |app: &App| {
                let area = area(app, size);
                cursor(app, size.0, size.1).is_some_and(|at| area.contains(at))
            };
            let mut app = with_bots();
            assert!(its_own(&app), "empty, the keys its own");
            type_text(&mut app, "one");
            assert!(its_own(&app), "written in");
            app.put_keys(Focus::Navigating);
            assert!(!its_own(&app), "the keys move between screens");

            let mut asked = in_shop();
            show(
                &mut asked,
                vec![ask(7, "shop", "cargo test", &["cargo test"])],
            );
            assert!(!its_own(&asked), "the keys are the ask's");
            press(&mut asked, KeyCode::Char('e'));
            assert!(its_own(&asked), "the ask's command, being edited");
        }
    }

    /// It has no background of its own: the lines around it are what sets
    /// it off, so it looks the same without color.
    #[test]
    fn it_stands_between_two_rules_from_edge_to_edge_in_color_and_without() {
        let app = with_bots();
        for size in [(60, 20), (80, 24), (108, 40), (164, 44)] {
            let area = area(&app, size);
            // The sidebar and its edge have 30 columns from 110.
            let page = if size.0 < 110 { 0 } else { 30 };
            let [color, plain] = [Theme::color(), Theme::plain()].map(|t| {
                let drawn = buffer(&app, &t, size.0, size.1);
                let text = |y| (page..size.0).map(|x| drawn[(x, y)].symbol()).collect();
                let rows: Vec<String> = (area.y - 1..size.1 - 1).map(text).collect();
                let page = drawn[(size.0 - 1, 2)].bg;
                let mut within = area.positions();
                assert!(within.all(|at| drawn[at].bg == page), "{size:?}");
                rows
            });
            let rule = "─".repeat(usize::from(size.0 - page));
            assert_eq!(color[0], rule, "{size:?}");
            assert_eq!(color.last(), Some(&rule), "flush on the footer's");
            assert_eq!(color.len(), usize::from(area.height) + 2);
            // Without color the list's edge joins the rule it meets.
            assert_eq!(plain[0].replace('┴', "─"), rule, "{size:?}");
            assert_eq!(plain[1..], color[1..], "{size:?}");
        }
    }
}
