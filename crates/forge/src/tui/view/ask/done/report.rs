//! What helps you decide whether a card is done, in Waiting under the
//! answers: the first paragraph of what was said last on it, under the name
//! of the bot if that isn't the card's own, how many files its work changed,
//! and that it isn't tested. Where the page is too small the
//! bot's words go first, then the files, and a row says how many lines that
//! leaves out. That row, the question, what warns of it, the answers with all
//! they do and `not tested` never go, so this ask may be taller than its
//! room, and is read on in.

use super::super::{Card, PAD};
use crate::tui::app::App;
use crate::tui::view::Theme;
use crate::tui::view::chat::{MEASURE, written};
use crate::tui::view::rows::Row;
use forge::asks::{ahead_words, files_words, untested_words};
use forge::text::clean;
use forge_proto::{ApprovalInfo, DoneAsk, LastSaid};
use forge_text::markup::opening;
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
    /// The `card` of ask `a` with what helps to answer it, in `most` rows if
    /// what never goes fits in as many.
    pub(in crate::tui::view::ask) fn of(
        card: Card<'_>,
        app: &App,
        (a, d): (&ApprovalInfo, &DoneAsk),
        most: usize,
    ) -> Self {
        let details = Details::of(&card, app, a, d);
        let left = most.saturating_sub(card.rows.len());
        let mut rows = card.rows;
        rows.extend(details.fit(left));
        Self {
            rows,
            answers: card.answers.unwrap_or_default(),
        }
    }
}

struct Details<'t> {
    /// An empty card as wide as the ask's.
    card: Card<'t>,
    id: u64,
    /// Who said it and when, if it isn't the bot whose ask it is: the ask's
    /// first row names that one.
    by: Option<Row>,
    /// The bot's first paragraph, at most [`SAID`] rows of it.
    said: Vec<Row>,
    /// How many rows of its message have words.
    all: usize,
    /// How many files changed, and what the checks run on.
    files: Vec<Row>,
    untested: Vec<Row>,
}

impl<'t> Details<'t> {
    fn of(card: &Card<'t>, app: &App, a: &ApprovalInfo, d: &DoneAsk) -> Self {
        let muted = card.t.muted;
        let forges = |says: &[String]| {
            let mut part = card.empty();
            for says in says {
                part.text(&[(says, muted)]);
            }
            part.rows
        };
        let width = card.width.saturating_sub(PAD * 3).clamp(10, MEASURE);
        let last = d.said.as_ref();
        let (by, said, all) = last.map_or_else(Default::default, |said| {
            first_paragraph(app, card.t, said, width)
        });
        let anothers = last.is_some_and(|said| said.bot != a.requested_by);
        let branch = d.branch.as_ref();
        let ahead = branch.and_then(ahead_words);
        let files: Vec<String> = std::iter::once(files_words(d)).chain(ahead).collect();
        let untested: Vec<String> = branch.and_then(untested_words).into_iter().collect();
        Self {
            card: card.empty(),
            id: a.id,
            by: by.filter(|_| anothers),
            said,
            all,
            files: forges(&files),
            untested: forges(&untested),
        }
    }

    /// As many of them as there's room for in `left` rows, a blank one before
    /// them where that costs nothing. What never goes is there in any case.
    fn fit(&self, left: usize) -> Vec<Row> {
        let all = self.said.len();
        let mut whole = vec![Row::blank()];
        whole.extend(self.rows(all, &self.files));
        if whole.len() <= left {
            return whole;
        }
        let less = (0..=all).rev().map(|said| self.rows(said, &self.files));
        let less = less.chain([self.rows(0, &[])]);
        // The first that fits, else the first of the shortest: nothing goes
        // where the row that says so would only take its place.
        let least = less.min_by_key(|rows| rows.len().max(left));
        least.unwrap_or_default()
    }

    /// The first `said` rows of what the bot said and how many more there
    /// are, then Forge's: `files`, those that say what changed or none, and
    /// what never goes. Where none of its words show, or no files, a row says
    /// how many lines that leaves out and what shows them.
    fn rows(&self, said: usize, files: &[Row]) -> Vec<Row> {
        let mut rows = Vec::from_iter(self.by.clone().filter(|_| said > 0));
        rows.extend_from_slice(&self.said[..said]);
        let more = self.all - said;
        let mut left_out = self.files.len() - files.len();
        if said == 0 {
            left_out += more;
        } else if more > 0 {
            let s = if more == 1 { "" } else { "s" };
            let more = format!("… {more} more line{s}");
            rows.push(Row::text(PAD, more, self.card.t.muted));
        }
        rows.extend(self.card.left_out(self.id, left_out));
        rows.extend_from_slice(files);
        rows.extend_from_slice(&self.untested);
        rows
    }
}

/// The row that says which bot `said` it, the first paragraph of that, at
/// most [`SAID`] rows of it, and how many rows all of it has. Only those with
/// words count.
fn first_paragraph(
    app: &App,
    t: &Theme,
    said: &LastSaid,
    width: u16,
) -> (Option<Row>, Vec<Row>, usize) {
    let by = clean(&said.bot);
    let text = clean(&said.text);
    let drawn = |text: &str| -> (Option<Row>, Vec<Row>) {
        if text.is_empty() {
            return (None, Vec::new());
        }
        let mut rows = written(app, t, (&by, said.at_ms), text, width.into()).into_iter();
        (rows.next(), rows.filter(has_words).collect())
    };
    let text = text.trim();
    let (by, mut rows) = drawn(text);
    let all = rows.len();
    rows.truncate(drawn(opening(text)).1.len().min(SAID));
    (by, rows, all)
}

/// Whether a row of a message says something: its edge and a rule don't.
fn has_words(row: &Row) -> bool {
    let mut said = row.line.spans.iter().flat_map(|span| span.content.chars());
    said.any(|c| !c.is_whitespace() && !"│─".contains(c))
}

#[cfg(test)]
mod tests;
