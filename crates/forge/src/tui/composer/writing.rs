//! A text being written: its letters and where in them you are. How it's
//! laid out in rows is here too, since `↑` and `↓` move by the rows you
//! see: the view draws the same ones. So are the keys that change it, the
//! same wherever you write.

use forge::columns::{drawn, wide};
use forge::text::one_line;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::ops::Range;

/// Letters, and the place in them where the next one goes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Writing {
    text: String,
    /// The byte the cursor is before, always where a character starts.
    at: usize,
}

/// A step of the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    WordLeft,
    WordRight,
    /// To the start or the end of the line: up to the line break.
    Home,
    End,
}

/// A change to a text, or a move in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    Go(Step),
    /// Take away what's between the cursor and where the step leads.
    Delete(Step),
    Clear,
    Write(char),
}

impl Edit {
    /// What `key` does to the text you're writing, if it's one of its keys.
    pub fn of(key: KeyEvent) -> Option<Self> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let step = |one, word| if ctrl || alt { word } else { one };
        Some(match key.code {
            KeyCode::Left => Self::Go(step(Step::Left, Step::WordLeft)),
            KeyCode::Right => Self::Go(step(Step::Right, Step::WordRight)),
            KeyCode::Home => Self::Go(Step::Home),
            KeyCode::End => Self::Go(Step::End),
            KeyCode::Backspace => Self::Delete(step(Step::Left, Step::WordLeft)),
            KeyCode::Delete => Self::Delete(step(Step::Right, Step::WordRight)),
            KeyCode::Char('a') if ctrl => Self::Go(Step::Home),
            KeyCode::Char('e') if ctrl => Self::Go(Step::End),
            KeyCode::Char('w') if ctrl => Self::Delete(Step::WordLeft),
            KeyCode::Char('u') if ctrl => Self::Clear,
            // What Terminal.app and iTerm2 send for option and an arrow.
            KeyCode::Char('b') if alt => Self::Go(Step::WordLeft),
            KeyCode::Char('f') if alt => Self::Go(Step::WordRight),
            KeyCode::Char(c) if !ctrl => Self::Write(c),
            _ => return None,
        })
    }
}

/// What a line break in the text does to its rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Breaks {
    /// It ends the row, as in a message.
    EndRows,
    /// It's shown as a mark, as in a command a bot asked to run: a row of
    /// its own would hide that it's there.
    Marked,
}

impl From<String> for Writing {
    /// The text, to go on at its end.
    fn from(text: String) -> Self {
        Self {
            at: text.len(),
            text,
        }
    }
}

impl From<&str> for Writing {
    fn from(text: &str) -> Self {
        Self::from(text.to_string())
    }
}

impl Writing {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn into_text(self) -> String {
        self.text
    }

    /// The text before the cursor, and after it.
    pub fn around(&self) -> (&str, &str) {
        self.text.split_at(self.at)
    }

    pub fn at_end(&self) -> bool {
        self.at == self.text.len()
    }

    pub fn insert(&mut self, c: char) {
        self.text.insert(self.at, c);
        self.at += c.len_utf8();
    }

    /// Take away what's between the cursor and where `step` leads.
    pub fn delete(&mut self, step: Step) {
        let to = self.after(step);
        let gone = self.at.min(to)..self.at.max(to);
        self.at = gone.start;
        self.text.replace_range(gone, "");
    }

    pub fn go(&mut self, step: Step) {
        self.at = self.after(step);
    }

    pub fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Go(step) => self.go(step),
            Edit::Delete(step) => self.delete(step),
            Edit::Clear => *self = Self::default(),
            Edit::Write(c) => self.insert(c),
        }
    }

    /// Where `step` leads from the cursor.
    fn after(&self, step: Step) -> usize {
        let (before, after) = self.around();
        let word = |c: char| !c.is_whitespace();
        match step {
            Step::Left => self.at - drawn(before).next_back().map_or(0, |(p, _)| p.len()),
            Step::Right => self.at + drawn(after).next().map_or(0, |(p, _)| p.len()),
            Step::WordLeft => before.trim_end().trim_end_matches(word).len(),
            Step::WordRight => {
                let rest = after.trim_start().trim_start_matches(word);
                self.text.len() - rest.len()
            }
            Step::Home => before.rfind('\n').map_or(0, |at| at + 1),
            Step::End => self.at + after.find('\n').unwrap_or(after.len()),
        }
    }

    /// The text in rows at most `width` columns wide, each by its bytes: a
    /// word that doesn't fit starts the next, and the spaces before it hang
    /// past the row's end.
    pub fn rows(&self, width: usize, breaks: Breaks) -> Vec<Range<usize>> {
        let mut rows = Vec::new();
        let mut at = 0;
        // The row being filled, and the word being written in it.
        let (mut row, mut used) = (0, 0);
        let (mut word, mut in_word) = (0, 0);
        for (piece, _) in drawn(&self.text) {
            let next = at + piece.len();
            if piece == "\n" && breaks == Breaks::EndRows {
                rows.push(row..at);
                (row, used, word, in_word) = (next, 0, next, 0);
                at = next;
                continue;
            }
            let columns = wide(&one_line(piece));
            if piece == " " {
                (used, word, in_word) = (used + columns, next, 0);
                at = next;
                continue;
            }
            while used + columns > width && at > row {
                let (from, kept) = if word > row { (word, in_word) } else { (at, 0) };
                rows.push(row..from);
                (row, used, word, in_word) = (from, kept, from, kept);
            }
            used += columns;
            in_word += columns;
            at = next;
        }
        rows.push(row..self.text.len());
        rows
    }

    /// Which of `rows` the cursor is in, and the columns before it there.
    pub fn place(&self, rows: &[Range<usize>]) -> (usize, usize) {
        let row = rows.iter().rposition(|r| r.start <= self.at).unwrap_or(0);
        let start = rows.get(row).map_or(0, |r| r.start);
        (row, wide(&one_line(&self.text[start..self.at])))
    }

    /// Put the cursor at `column` of `row` of its `rows`, or at the row's
    /// end; below the last row, at the end of all.
    pub fn go_to(&mut self, rows: &[Range<usize>], row: usize, column: usize) {
        self.at = match rows.get(row) {
            Some(to) => self.within(rows, to.clone(), column),
            None => self.text.len(),
        };
    }

    /// Where `column` of the row `to` is in the text, or the row's end.
    fn within(&self, rows: &[Range<usize>], to: Range<usize>, column: usize) -> usize {
        // Past the spaces a row ends in is the next row's first letter.
        let last = rows.iter().any(|r| r.start == to.end) && to.end < self.text.len();
        let (mut at, mut columns) = (to.start, 0);
        for (piece, _) in drawn(&self.text[to.clone()]) {
            columns += wide(&one_line(piece));
            let next = at + piece.len();
            if columns > column || (last && next == to.end) {
                break;
            }
            at = next;
        }
        at
    }

    /// Move `by` rows of a text laid out `width` columns wide, to the
    /// column you're in or the row's end. `false` when there's no such row,
    /// and nothing moves.
    pub fn step_row(&mut self, by: isize, width: usize, breaks: Breaks) -> bool {
        let rows = self.rows(width, breaks);
        let (row, column) = self.place(&rows);
        let to = row.checked_add_signed(by).and_then(|to| rows.get(to));
        let Some(to) = to.cloned() else {
            return false;
        };
        self.at = self.within(&rows, to, column);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with the cursor at `|`.
    fn writing(text: &str) -> Writing {
        let at = text.find('|').expect("a cursor");
        Writing {
            text: text.replacen('|', "", 1),
            at,
        }
    }

    fn shown(w: &Writing) -> String {
        let (before, after) = w.around();
        format!("{before}|{after}")
    }

    #[test]
    fn the_cursor_steps_by_what_is_drawn_and_by_words() {
        for (from, step, to) in [
            ("ab|", Step::Left, "a|b"),
            ("|ab", Step::Left, "|ab"),
            ("ab|", Step::Right, "ab|"),
            // One emoji of several characters is one step.
            ("a👩‍💻|b", Step::Left, "a|👩‍💻b"),
            ("a|👩‍💻b", Step::Right, "a👩‍💻|b"),
            ("fix the  build|", Step::WordLeft, "fix the  |build"),
            ("fix the  |build", Step::WordLeft, "fix |the  build"),
            ("fix| the build", Step::WordRight, "fix the| build"),
            ("fix the| ", Step::WordRight, "fix the |"),
            ("one\ntw|o\nthree", Step::Home, "one\n|two\nthree"),
            ("one\ntw|o\nthree", Step::End, "one\ntwo|\nthree"),
        ] {
            let mut w = writing(from);
            w.go(step);
            assert_eq!(shown(&w), to, "{step:?} from {from}");
        }
    }

    #[test]
    fn letters_go_in_and_out_where_the_cursor_is() {
        let mut w = writing("fix |build");
        "the ".chars().for_each(|c| w.insert(c));
        assert_eq!(shown(&w), "fix the |build");
        w.delete(Step::Left);
        assert_eq!(shown(&w), "fix the|build");
        w.delete(Step::WordLeft);
        assert_eq!(shown(&w), "fix |build");
        w.delete(Step::Right);
        assert_eq!(shown(&w), "fix |uild");
        let mut w = writing("|");
        w.delete(Step::Left);
        w.delete(Step::Right);
        assert_eq!(shown(&w), "|");
    }

    fn laid(w: &Writing, width: usize, breaks: Breaks) -> Vec<&str> {
        let rows = w.rows(width, breaks);
        rows.into_iter().map(|r| &w.text()[r]).collect()
    }

    #[test]
    fn a_word_that_doesnt_fit_starts_the_next_row() {
        let w = writing("fix the flaky checkout|");
        let rows = laid(&w, 10, Breaks::EndRows);
        assert_eq!(rows, ["fix the ", "flaky ", "checkout"]);
        let w = writing("abcdefghij|");
        assert_eq!(laid(&w, 4, Breaks::EndRows), ["abcd", "efgh", "ij"]);
        let w = writing("ab 日本語日本語|");
        assert_eq!(
            laid(&w, 5, Breaks::EndRows),
            ["ab ", "日本", "語日", "本語"]
        );
        assert_eq!(laid(&writing("|"), 5, Breaks::EndRows), [""]);
        assert_eq!(
            laid(&writing("a\n\nb\n|"), 5, Breaks::EndRows),
            ["a", "", "b", ""]
        );
        assert_eq!(laid(&writing("a\nb|"), 5, Breaks::Marked), ["a\nb"]);
    }

    /// Every row but its last spaces fits, whatever is written, and the
    /// rows are the whole text.
    #[test]
    fn rows_fit_and_leave_nothing_out() {
        let text = "a  bb ccc\n日本 👩‍💻👩‍💻 dddddddddddddd e   \n\n ff 日g";
        for breaks in [Breaks::EndRows, Breaks::Marked] {
            for width in 2..30 {
                let w = Writing::from(text);
                let rows = w.rows(width, breaks);
                for row in &rows {
                    let row = one_line(text[row.clone()].trim_end_matches(' '));
                    assert!(wide(&row) <= width, "{row:?} in {width}");
                }
                for pair in rows.windows(2) {
                    let between = &text[pair[0].end..pair[1].start];
                    assert!(between.is_empty() || between == "\n", "{between:?}");
                }
                assert_eq!(rows.last().map(|r| r.end), Some(text.len()));
            }
        }
    }

    #[test]
    fn up_and_down_keep_the_column_and_say_when_theres_no_row() {
        let mut w = writing("fix the flaky che|ckout");
        assert!(w.step_row(-1, 10, Breaks::EndRows));
        assert_eq!(shown(&w), "fix the fla|ky checkout");
        assert!(w.step_row(-1, 10, Breaks::EndRows));
        assert_eq!(shown(&w), "fix| the flaky checkout");
        assert!(!w.step_row(-1, 10, Breaks::EndRows));
        assert_eq!(shown(&w), "fix| the flaky checkout", "nothing moves");
        let mut w = writing("ab\nlonger|\nc");
        assert!(w.step_row(1, 10, Breaks::EndRows));
        assert_eq!(shown(&w), "ab\nlonger\nc|", "a shorter row's end");
        assert!(!w.step_row(1, 10, Breaks::EndRows));
        // The end of a wrapped row isn't the start of the next.
        let mut w = writing("ab cd\nlonger|");
        assert!(w.step_row(-1, 3, Breaks::EndRows));
        let rows = w.rows(3, Breaks::EndRows);
        assert_eq!(
            w.place(&rows).0,
            rows.len() - 2,
            "one row up: {}",
            shown(&w)
        );
    }
}
