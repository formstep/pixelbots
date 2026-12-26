//! Text selected with the mouse (spec §17.3): drag over any on the screen,
//! let go, and it's on the clipboard. The TUI takes the mouse from the
//! terminal, which would do this itself; it does it better here, as a
//! selection keeps to the part of the screen it starts in.

use super::app::{App, Msg};
use super::messages::Place;
use super::spots::{Broken, Spots, Target};
use super::view;
use forge::text::seen;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use std::ops::Range;

/// The cells between where the button went down and where the pointer is,
/// in reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    from: Position,
    to: Position,
    /// The part of the screen it's in.
    within: Rect,
    /// What the button went down on: a click goes there, whatever is drawn
    /// in its place meanwhile.
    on: Option<Target>,
    /// Where the chat stays while this lasts, if it followed what comes.
    still: Option<Place>,
    pub stage: Stage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The button is down.
    Held,
    /// You've let go: its text is to be copied from the next screen drawn.
    LetGo,
    /// It's copied, and lit until you do something next.
    Copied,
}

/// A press and what it was on, let go where it went down.
#[derive(Debug, PartialEq, Eq)]
pub struct Click {
    pub at: Position,
    pub on: Target,
}

impl Selection {
    fn new(from: Position, within: Rect, on: Option<Target>) -> Self {
        Self {
            from,
            to: from,
            within,
            on,
            still: None,
            stage: Stage::Held,
        }
    }

    /// Take the pointer to `to`, no further than the edges.
    fn drag(&mut self, to: Position) {
        let Rect { x, y, .. } = self.within;
        self.to = Position::new(
            to.x.clamp(x, self.within.right().saturating_sub(1).max(x)),
            to.y.clamp(y, self.within.bottom().saturating_sub(1).max(y)),
        );
    }

    /// Whether it's a click by a hand that isn't quite still, not text.
    pub fn is_click(&self) -> bool {
        self.from.y == self.to.y && self.from.x.abs_diff(self.to.x) <= 1
    }

    /// Its columns in each row of the screen it's on, from the top.
    fn rows(&self) -> impl Iterator<Item = (u16, Range<u16>)> {
        let key = |at: Position| (at.y, at.x);
        let (first, last) = if key(self.from) <= key(self.to) {
            (self.from, self.to)
        } else {
            (self.to, self.from)
        };
        let within = self.within;
        (first.y..=last.y).map(move |y| {
            let from = if y == first.y { first.x } else { within.x };
            let to = if y == last.y {
                last.x + 1
            } else {
                within.right()
            };
            (y, from..to)
        })
    }

    /// The cells it takes in each row of `drawn`: all of a wide character
    /// if any of it, and no mark at the side of a text that `spots` has.
    pub fn cells(&self, drawn: &Buffer, spots: &Spots) -> Vec<Taken> {
        let within = self.within.x..self.within.right();
        self.rows()
            .map(|(y, mut columns)| {
                let wide_before = columns.start > within.start
                    && drawn
                        .cell(Position::new(columns.start - 1, y))
                        .is_some_and(|cell| forge::columns::wide(cell.symbol()) > 1);
                if wide_before {
                    columns.start -= 1;
                }
                let text = spots.text_in(y, &within);
                if let Some(text) = &text {
                    columns.start = columns.start.max(text.columns.start);
                    columns.end = columns.end.min(text.columns.end).max(columns.start);
                }
                Taken {
                    y,
                    columns,
                    broken: text.as_ref().and_then(|text| text.broken),
                    noted: text.is_some(),
                }
            })
            .collect()
    }

    /// Its text on a drawn screen: a line broken to fit its width in one
    /// piece again, without the blanks at the ends of rows, the marks at
    /// their sides, and characters you can't see.
    fn text(&self, drawn: &Buffer, spots: &Spots) -> String {
        let taken = self.cells(drawn, spots);
        let goes_on = |n: usize| taken.get(n + 1).is_some_and(|below| below.broken.is_some());
        let rows: Vec<String> = taken
            .iter()
            .enumerate()
            .map(|(n, row)| {
                let mut text = row.text(drawn);
                if !goes_on(n) {
                    text.truncate(text.trim_end().len());
                }
                text
            })
            .collect();
        // Rows no view told us the text of: what they're all set in by.
        let indent = |row: &str| row.len() - row.trim_start_matches(' ').len();
        let margin = std::iter::zip(&taken, &rows)
            .skip(1)
            .filter(|(taken, row)| !taken.noted && !row.is_empty())
            .map(|(_, row)| indent(row))
            .min()
            .unwrap_or(0);
        let mut out = String::new();
        for (n, (taken, row)) in std::iter::zip(&taken, &rows).enumerate() {
            let from = if n == 0 || taken.noted { 0 } else { margin };
            match taken.broken {
                _ if n == 0 => {}
                Some(Broken::Word) => {}
                Some(Broken::Space) => out.push(' '),
                None => out.push('\n'),
            }
            out.push_str(row.get(from..).unwrap_or_default());
        }
        seen(&out)
    }
}

/// What a selection takes of one row.
#[derive(Debug, PartialEq, Eq)]
pub struct Taken {
    pub y: u16,
    pub columns: Range<u16>,
    broken: Option<Broken>,
    /// Whether the row's own text is known, so its blanks are part of it.
    noted: bool,
}

impl Taken {
    /// Its text on `drawn`.
    fn text(&self, drawn: &Buffer) -> String {
        let mut row = String::new();
        let mut next = self.columns.start;
        for x in self.columns.clone() {
            let Some(cell) = drawn.cell(Position::new(x, self.y)).filter(|_| x >= next) else {
                continue;
            };
            row.push_str(cell.symbol());
            // The cells a wide character covers hold nothing.
            let wide = forge::columns::wide(cell.symbol());
            next = x.saturating_add(u16::try_from(wide).unwrap_or(1).max(1));
        }
        row
    }
}

impl App {
    /// The button went down at `at`: a click, or where a selection starts.
    pub(super) fn press(&mut self, at: Position) {
        self.selection = None;
        let screen = Rect::new(0, 0, self.panes.width, self.panes.height);
        let within = self.spots.pane_at(at).map_or(screen, |(area, _)| area);
        self.selection = Some(Selection::new(at, within, self.spots.at(at)));
    }

    /// The pointer went to `at` with the button down. The chat stays still
    /// until you let go, however much is said meanwhile.
    pub(super) fn select_to(&mut self, at: Position) {
        let follows = self.shows_a_place() && *self.chat_place() == Place::Newest;
        let Some(selection) = &mut self.selection else {
            return;
        };
        if selection.stage != Stage::Held {
            return;
        }
        selection.drag(at);
        if follows && !selection.is_click() {
            let place = view::held_place(self);
            if let Some(selection) = &mut self.selection {
                selection.still = Some(place);
            }
        }
    }

    /// The button is up. What it went down on if that was a click; else the
    /// selection's text is ready to copy.
    pub(super) fn let_go(&mut self) -> Option<Click> {
        let selection = self.selection.as_mut()?;
        if selection.stage != Stage::Held {
            return None;
        }
        if !selection.is_click() {
            selection.stage = Stage::LetGo;
            return None;
        }
        let Selection { from: at, on, .. } = self.selection.take()?;
        on.map(|on| Click { at, on })
    }

    /// The text you've just let go of, from the screen it's `drawn` on:
    /// once, and only if there is any.
    pub fn selected_text(&mut self, drawn: &Buffer) -> Option<String> {
        let selection = self.selection.as_mut()?;
        if selection.stage != Stage::LetGo {
            return None;
        }
        let text = selection.text(drawn, &self.spots);
        if text.trim().is_empty() {
            self.selection = None;
            return None;
        }
        selection.stage = Stage::Copied;
        Some(text)
    }

    /// `msg` may change what's on the screen: text that's copied isn't lit
    /// any longer, and one you're still selecting only ends with another
    /// size of the screen.
    pub(super) fn selection_met(&mut self, msg: &Msg) {
        let over = match msg {
            Msg::Tick | Msg::ReadAgain => false,
            Msg::Resized { .. } => true,
            _ => matches!(&self.selection, Some(s) if s.stage == Stage::Copied),
        };
        if over {
            self.selection = None;
        }
    }

    /// How many rows of text were just copied, while they're lit.
    pub fn copied(&self) -> Option<usize> {
        let copied = |s: &&Selection| s.stage != Stage::Held;
        self.selection
            .as_ref()
            .filter(copied)
            .map(|s| s.rows().count())
    }

    /// Whether text is lit: you're selecting it, or it was just copied.
    pub fn is_selecting(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| !s.is_click())
    }

    /// Where the place you're in is scrolled to: still while you select in
    /// it.
    pub fn chat_place(&self) -> &Place {
        self.still().unwrap_or(self.place_here())
    }

    /// Whether the chat would go on with what comes, but for a selection.
    pub fn chat_is_held(&self) -> bool {
        self.still().is_some()
    }

    fn still(&self) -> Option<&Place> {
        self.selection.as_ref()?.still.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::tests::{message, posted};
    use crate::tui::keys::asks::tests::ask;
    use crate::tui::mouse::tests::at;
    use crate::tui::theme::Theme;
    use crate::tui::view::tests::buffer;
    use forge_proto::MessageInfo;
    use ratatui::crossterm::event::{MouseButton, MouseEventKind};
    use ratatui::style::Style;

    fn drawn(rows: &[&str]) -> Buffer {
        let height = u16::try_from(rows.len()).expect("a few rows");
        let mut buffer = Buffer::empty(Rect::new(0, 0, 30, height));
        for (y, row) in (0..).zip(rows) {
            buffer.set_string(0, y, row, Style::new());
        }
        buffer
    }

    fn selected(rows: &[&str], from: (u16, u16), to: (u16, u16)) -> String {
        // A list's 10 columns, then the text.
        let within = Rect::new(10, 0, 20, 5);
        let mut selection = Selection::new(from.into(), within, None);
        selection.drag(to.into());
        selection.text(&drawn(rows), &Spots::default())
    }

    /// `said` by a bot, dragged over from its first row to its last in a
    /// terminal `width` columns wide.
    fn copied(said: &str, width: u16) -> String {
        copied_from(&message(1, "shop", "qa", "bot", said), width, "│", "│")
    }

    /// `message` dragged over from the first row that has `first` to the
    /// last one that has `last`.
    fn copied_from(message: &MessageInfo, width: u16, first: &str, last: &str) -> String {
        dragged(posted(1, message), width, first, last)
    }

    /// What `msg` brings, dragged over the same way.
    fn dragged(msg: Msg, width: u16, first: &str, last: &str) -> String {
        let mut app = App::default();
        app.update(Msg::Resized { width, height: 40 });
        app.open("shop");
        app.update(msg);
        let theme = Theme::plain();
        let shown = buffer(&app, &theme, width, 40);
        // The page's first column, beside the sidebar where there's one.
        let page = if width >= 110 { 30 } else { 0 };
        let row = |y: u16| {
            let cells = (page..width).map(|x| shown[(x, y)].symbol());
            cells.collect::<String>()
        };
        let from = (0..40).find(|y| row(*y).contains(first)).expect(first);
        let to = (0..40).rfind(|y| row(*y).contains(last)).expect(last);
        let button = MouseButton::Left;
        app.mouse(at(MouseEventKind::Down(button), page, from));
        app.mouse(at(MouseEventKind::Drag(button), width - 1, to));
        app.mouse(at(MouseEventKind::Up(button), width - 1, to));
        app.selected_text(&buffer(&app, &theme, width, 40))
            .expect("the text")
    }

    /// A command's blanks are part of it, wherever a row of it ends, and so
    /// is how far a line of what it printed is set in.
    #[test]
    fn a_command_is_copied_as_it_was_run_at_every_width() {
        let run = format!("rm -rf build dist {}  end", "a/b c ".repeat(12));
        let shell = format!("$ {run}\n{run}\n    set in\n[exit code 0]");
        for width in 60..120 {
            let text = copied(&format!("```sh\n{run}\n```"), width);
            assert_eq!(text, format!("sh\n{run}"), "a block, {width} columns");
            let shell = message(1, "shop", "you", "shell", &shell);
            let text = copied_from(&shell, width, "$ rm", "set in");
            assert_eq!(
                text,
                format!("$ {run}\n{run}\n    set in"),
                "in your shell, {width} columns"
            );
            let asks = Msg::Asks(vec![ask(1, "shop", &run, &[])]);
            let text = dragged(asks, width, "$ rm", "end");
            assert_eq!(text, format!("$ {run}"), "in an ask, {width} columns");
        }
    }

    /// A command broken in two would run its first half when it's pasted.
    #[test]
    fn a_line_too_long_for_its_width_is_copied_in_one_piece() {
        let path = "/a/long/path/to/some/folder/".repeat(6);
        let code = format!("```sh\nrm -rf {path}target\n    echo done\n```");
        for width in [60, 80, 200] {
            let text = copied(&code, width);
            assert_eq!(
                text,
                format!("sh\nrm -rf {path}target\n    echo done"),
                "{width} columns"
            );
        }
        let said = "It waits for the retry that the queue sends, ".repeat(5);
        let list = format!("{said}then stops.\n- {said}and a second\n- short");
        for width in [60, 80, 200] {
            assert_eq!(
                copied(&list, width),
                list.replace("- ", "• "),
                "{width} columns"
            );
        }
    }

    #[test]
    fn what_you_could_not_see_is_not_copied() {
        assert_eq!(
            copied("run\u{200B} make\u{E0041}\u{E0042} test", 80),
            "run make test"
        );
    }

    #[test]
    fn it_takes_the_text_of_its_part_of_the_screen() {
        let rows = [
            "# web       fn retry() {",
            "# api           wait();",
            "",
            "@qa         }",
        ];
        assert_eq!(
            selected(&rows, (12, 0), (29, 3)),
            "fn retry() {\n    wait();\n\n}"
        );
        assert_eq!(selected(&rows, (17, 0), (15, 0)), "ret", "backward too");
        // Dragged out over the list, it stops at the edge.
        assert_eq!(selected(&rows, (19, 0), (0, 0)), "  fn retry");
    }

    #[test]
    fn a_wide_character_is_taken_once_and_whole() {
        let rows = ["          日本 ok"];
        assert_eq!(selected(&rows, (10, 0), (29, 0)), "日本 ok");
        assert_eq!(selected(&rows, (11, 0), (29, 0)), "日本 ok", "by its half");
        assert_eq!(selected(&rows, (13, 0), (10, 0)), "日本", "backward too");
    }

    #[test]
    fn a_hand_that_shakes_still_clicks() {
        let within = Rect::new(0, 0, 80, 24);
        let dragged = |to: (u16, u16)| {
            let mut selection = Selection::new(Position::new(5, 5), within, None);
            selection.drag(to.into());
            selection.is_click()
        };
        assert!(dragged((5, 5)) && dragged((6, 5)) && dragged((4, 5)));
        assert!(!dragged((7, 5)) && !dragged((5, 6)));
    }
}
