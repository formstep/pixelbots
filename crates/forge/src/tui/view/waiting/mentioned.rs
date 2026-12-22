//! A selected mention in Waiting: the bot's message as the chat draws it,
//! then the mention's card. Where the message doesn't fit whole it's cut
//! from its end, and a line says how much is left and what shows it.

use super::PAD;
use crate::tui::app::App;
use crate::tui::mentions::{Stands, said};
use crate::tui::view::Theme;
use crate::tui::view::ask::{Room, card};
use crate::tui::view::chat::{MEASURE, written};
use crate::tui::view::rows::Row;
use crate::tui::view::text::{clock, wrap};
use forge::text::{clean, place};
use forge_proto::{ApprovalInfo, MentionAsk};

/// The message of the mention `m`, ask `a`, a blank row and its card, in at
/// most `most` rows.
pub(super) fn mentioned(
    app: &App,
    t: &Theme,
    (a, m, stands): (&ApprovalInfo, &MentionAsk, Stands<'_>),
    width: u16,
    room: Room,
    most: usize,
) -> Vec<Row> {
    let asked = card(app, a, t, width, room, most);
    let text = width.saturating_sub(PAD).clamp(10, MEASURE);
    let words = clean(said(m, stands));
    let by = (clean(&m.bot), a.created_at_ms);
    let whole = written(app, t, (&by.0, by.1), words.trim_end(), text.into());
    let left = most.saturating_sub(asked.len() + 1);
    let mut rows = cut(whole, left, |rows| {
        let more = left_out(a, m, stands, rows);
        let lines = wrap(&more, text.into()).into_iter();
        lines.map(|line| Row::text(PAD, line, t.accent)).collect()
    });
    if !rows.is_empty() {
        rows.push(Row::blank());
    }
    rows.extend(asked);
    rows
}

/// `whole` in at most `most` rows, those that `says` how many are left out
/// at its end and never right after a blank one.
fn cut(mut whole: Vec<Row>, most: usize, says: impl Fn(usize) -> Vec<Row>) -> Vec<Row> {
    let all = whole.len();
    if all <= most {
        return whole;
    }
    whole.truncate(most.saturating_sub(says(all).len()));
    while whole.last().is_some_and(is_blank) {
        whole.pop();
    }
    let more = says(all - whole.len());
    whole.extend(more);
    whole.truncate(most);
    whole
}

/// Whether a row of a message says nothing: its edge doesn't count.
fn is_blank(row: &Row) -> bool {
    let mut said = row.line.spans.iter().flat_map(|span| span.content.chars());
    said.all(|c| c == '│' || c.is_whitespace())
}

/// That `rows` of the message are left out, and what shows them.
fn left_out(a: &ApprovalInfo, m: &MentionAsk, stands: Stands<'_>, rows: usize) -> String {
    let place = place(&m.channel);
    match stands {
        Stands::Message(_) => format!("⋯ {rows} more lines: o opens it in {place}"),
        Stands::OnCard(card) => format!("⋯ {rows} more lines: o opens card #{card}"),
        Stands::InChannel => {
            let at = clock(a.created_at_ms);
            format!("⋯ {rows} more lines, in {place} at {at}")
        }
        Stands::Unknown => format!(
            "⋯ {rows} more lines of this request: `forge approval show {}` shows them",
            a.id
        ),
    }
}
