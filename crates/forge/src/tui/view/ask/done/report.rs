//! What helps you decide whether a card is done, in Waiting under the
//! answers: the first paragraph of what its bot said last, how many files its
//! work changed, and that it isn't tested. Where the page is too small the
//! bot's words go first, then the files. The question, what warns of it, the
//! answers with all they do and `not tested` never do, so this ask may be
//! taller than its room, and is read on in.

use super::super::{Card, PAD};
use crate::tui::app::App;
use crate::tui::view::Theme;
use crate::tui::view::chat::{MEASURE, written};
use crate::tui::view::rows::Row;
use forge::asks::{ahead_words, files_words, untested_words};
use forge::text::clean;
use forge_proto::{DoneAsk, LastSaid};
use ratatui::style::Style;
use std::ops::Range;

/// The most rows of what the bot said.
const SAID: usize = 3;

/// The ask in Waiting, under the row that says whose it is.
pub(in crate::tui::view) struct InWaiting {
    pub rows: Vec<Row>,
    /// Those of its answers.
    pub answers: Range<usize>,
}

impl InWaiting {
    /// The ask of `card` with what helps to answer it, in `most` rows if
    /// what never goes fits in as many.
    pub(in crate::tui::view::ask) fn of(
        card: Card<'_>,
        app: &App,
        d: &DoneAsk,
        most: usize,
    ) -> Self {
        let details = Details::of(&card, app, d);
        let left = most.saturating_sub(card.rows.len());
        let mut rows = card.rows;
        rows.extend(details.fit(left));
        Self {
            rows,
            answers: card.answers.unwrap_or_default(),
        }
    }
}

struct Details {
    /// The bot's first paragraph, at most [`SAID`] rows of it.
    said: Vec<Row>,
    /// How many rows of its message have words.
    all: usize,
    /// How many files changed, and what the checks run on.
    files: Vec<Row>,
    untested: Vec<Row>,
    muted: Style,
}

impl Details {
    fn of(card: &Card<'_>, app: &App, d: &DoneAsk) -> Self {
        let muted = card.t.muted;
        let forges = |says: &[String]| {
            let mut part = card.empty();
            for says in says {
                part.text(&[(says, muted)]);
            }
            part.rows
        };
        let width = card.width.saturating_sub(PAD * 3).clamp(10, MEASURE);
        let said = d.said.as_ref();
        let whole = said.map_or_else(Vec::new, |said| message(app, card.t, said, width));
        let branch = d.branch.as_ref();
        let ahead = branch.and_then(ahead_words);
        let files: Vec<String> = std::iter::once(files_words(d)).chain(ahead).collect();
        let untested: Vec<String> = branch.and_then(untested_words).into_iter().collect();
        Self {
            all: with_words(&whole),
            said: first_paragraph(whole, said.map_or("", |said| &said.text)),
            files: forges(&files),
            untested: forges(&untested),
            muted,
        }
    }

    /// As many of them as there's room for in `left` rows, a blank one before
    /// them where that costs nothing. What never goes is there in any case.
    fn fit(&self, left: usize) -> Vec<Row> {
        let all = self.said.len();
        let mut whole = vec![Row::blank()];
        whole.extend(self.rows(all, true));
        if whole.len() <= left {
            return whole;
        }
        let mut less = (0..=all).rev().map(|said| self.rows(said, true));
        let fits = less.find(|rows| rows.len() <= left);
        fits.unwrap_or_else(|| self.rows(0, false))
    }

    /// The first `said` rows of what the bot said and how many more there
    /// are, then Forge's: with the `files`, or only what never goes.
    fn rows(&self, said: usize, files: bool) -> Vec<Row> {
        let mut rows = self.said[..said].to_vec();
        let more = self.all - said;
        if said > 0 && more > 0 {
            let s = if more == 1 { "" } else { "s" };
            let more = format!("… {more} more line{s}");
            rows.push(Row::text(PAD, more, self.muted));
        }
        if files {
            rows.extend_from_slice(&self.files);
        }
        rows.extend_from_slice(&self.untested);
        rows
    }
}

/// What the bot said as the chat draws it, `width` wide, without its name:
/// the ask's first row says that.
fn message(app: &App, t: &Theme, said: &LastSaid, width: u16) -> Vec<Row> {
    let text = clean(&said.text);
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let by = clean(&said.bot);
    let rows = written(app, t, (&by, said.at_ms), text, width.into());
    rows.into_iter().skip(1).collect()
}

/// The first paragraph of the message `text`, drawn as `rows`: at most
/// [`SAID`] of them, each with words. A heading alone says little, so what
/// it's over comes with it.
fn first_paragraph(rows: Vec<Row>, text: &str) -> Vec<Row> {
    let text = clean(text);
    let mut lines = text.trim().lines();
    let heading = lines.next().is_some_and(is_heading);
    // Whether its text is still to come, after a blank row.
    let mut waits = heading && lines.next().is_some_and(|line| line.trim().is_empty());
    let mut first: Vec<Row> = Vec::new();
    let mut parted = false;
    for row in rows {
        if has_words(&row) {
            waits &= !parted;
            first.push(row);
        } else if heading && row.line.to_string().contains('─') {
            // The rule under it.
        } else if first.is_empty() || waits {
            parted = !first.is_empty();
        } else {
            break;
        }
    }
    first.truncate(SAID);
    first
}

fn is_heading(line: &str) -> bool {
    let words = line.trim_start_matches('#');
    words.len() < line.len() && words.starts_with(' ')
}

/// Whether a row of a message says something: its edge and a rule don't.
fn has_words(row: &Row) -> bool {
    let mut said = row.line.spans.iter().flat_map(|span| span.content.chars());
    said.any(|c| !c.is_whitespace() && !"│─".contains(c))
}

fn with_words(rows: &[Row]) -> usize {
    rows.iter().filter(|row| has_words(row)).count()
}

#[cfg(test)]
mod tests;
