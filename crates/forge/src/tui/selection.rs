//! Text selected with the mouse (spec §17.3): drag over any on the screen,
//! let go, and it's on the clipboard. The TUI takes the mouse from the
//! terminal, which would do this itself; it does it better here, as a
//! selection keeps to the part of the screen it starts in.

use super::app::{App, Msg, Screen};
use super::messages::Place;
use super::view;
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
    pub stage: Stage,
    /// Whether the chat followed what comes before it was held still for
    /// this.
    pub held: bool,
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

impl Selection {
    pub fn new(from: Position, within: Rect) -> Self {
        Self {
            from,
            to: from,
            within,
            stage: Stage::Held,
            held: false,
        }
    }

    pub fn from(&self) -> Position {
        self.from
    }

    /// Take the pointer to `to`, no further than the edges.
    pub fn drag(&mut self, to: Position) {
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
    pub fn rows(&self) -> impl Iterator<Item = (u16, Range<u16>)> {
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

    /// The text it covers on a drawn screen, without the blanks at the ends
    /// of its rows and those every row but the first starts with.
    pub fn text(&self, drawn: &Buffer) -> String {
        let rows: Vec<String> = self
            .rows()
            .map(|(y, columns)| {
                let mut row = String::new();
                let mut next = columns.start;
                for x in columns {
                    let Some(cell) = drawn.cell(Position::new(x, y)).filter(|_| x >= next) else {
                        continue;
                    };
                    row.push_str(cell.symbol());
                    // The cells a wide character covers hold nothing.
                    let wide = forge::columns::wide(cell.symbol());
                    next = x.saturating_add(u16::try_from(wide).unwrap_or(1).max(1));
                }
                row.truncate(row.trim_end().len());
                row
            })
            .collect();
        let indent = |row: &String| row.len() - row.trim_start_matches(' ').len();
        let rest = rows.iter().skip(1).filter(|row| !row.is_empty());
        let margin = rest.map(indent).min().unwrap_or(0);
        let rows = rows.iter().enumerate().map(|(n, row)| match n {
            0 => row.as_str(),
            _ => row.get(margin..).unwrap_or_default(),
        });
        rows.collect::<Vec<_>>().join("\n")
    }
}

impl App {
    /// The button went down at `at`: a click, or where a selection starts.
    pub(super) fn press(&mut self, at: Position) {
        self.selection_over();
        let screen = Rect::new(0, 0, self.panes.width, self.panes.height);
        let within = self.spots.pane_at(at).map_or(screen, |(area, _)| area);
        self.selection = Some(Selection::new(at, within));
    }

    /// The pointer went to `at` with the button down. The chat stays still
    /// until you let go, however much is said meanwhile.
    pub(super) fn select_to(&mut self, at: Position) {
        let follows = self.screen == Screen::Chat && self.place == Place::Newest;
        let Some(selection) = &mut self.selection else {
            return;
        };
        if selection.stage != Stage::Held {
            return;
        }
        selection.drag(at);
        if follows && !selection.is_click() {
            selection.held = true;
            self.place = view::held_place(self);
        }
    }

    /// The button is up. Where it went down if that was a click; else the
    /// selection's text is ready to copy.
    pub(super) fn let_go(&mut self) -> Option<Position> {
        let selection = self.selection.as_mut()?;
        if selection.stage != Stage::Held {
            return None;
        }
        if selection.is_click() {
            let at = selection.from();
            self.selection = None;
            return Some(at);
        }
        selection.stage = Stage::LetGo;
        None
    }

    /// The text you've just let go of, from the screen it's `drawn` on:
    /// once, and only if there is any.
    pub fn selected_text(&mut self, drawn: &Buffer) -> Option<String> {
        let selection = self.selection.as_mut()?;
        if selection.stage != Stage::LetGo {
            return None;
        }
        selection.stage = Stage::Copied;
        Some(selection.text(drawn)).filter(|text| !text.trim().is_empty())
    }

    /// `msg` may change what's on the screen: text that's copied isn't lit
    /// any longer, and one you're still selecting only ends with another
    /// size of the screen.
    pub(super) fn selection_met(&mut self, msg: &Msg) {
        let over = match msg {
            Msg::Tick => false,
            Msg::Resized { .. } => true,
            _ => matches!(&self.selection, Some(s) if s.stage == Stage::Copied),
        };
        if over {
            self.selection_over();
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

    /// Nothing is selected any more: you went on.
    pub(super) fn selection_over(&mut self) {
        if self.selection.take().is_some_and(|s| s.held) {
            self.place = Place::Newest;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        // A sidebar's 10 columns, then the text.
        let within = Rect::new(10, 0, 20, 5);
        let mut selection = Selection::new(from.into(), within);
        selection.drag(to.into());
        selection.text(&drawn(rows))
    }

    #[test]
    fn it_takes_the_text_of_its_part_of_the_screen() {
        let rows = [
            "# all       fn retry() {",
            "# api           wait();",
            "",
            "@qa         }",
        ];
        assert_eq!(
            selected(&rows, (12, 0), (29, 3)),
            "fn retry() {\n    wait();\n\n}"
        );
        assert_eq!(selected(&rows, (17, 0), (15, 0)), "ret", "backward too");
        // Dragged out over the sidebar, it stops at the edge.
        assert_eq!(selected(&rows, (19, 0), (0, 0)), "  fn retry");
    }

    #[test]
    fn a_wide_character_is_taken_once() {
        assert_eq!(
            selected(&["          日本 ok"], (10, 0), (29, 0)),
            "日本 ok"
        );
    }

    #[test]
    fn a_hand_that_shakes_still_clicks() {
        let within = Rect::new(0, 0, 80, 24);
        let dragged = |to: (u16, u16)| {
            let mut selection = Selection::new(Position::new(5, 5), within);
            selection.drag(to.into());
            selection.is_click()
        };
        assert!(dragged((5, 5)) && dragged((6, 5)) && dragged((4, 5)));
        assert!(!dragged((7, 5)) && !dragged((5, 6)));
    }
}
