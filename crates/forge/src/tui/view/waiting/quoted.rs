//! A selected ask in Waiting that's about what a bot said, a mention or
//! whether a card is done: the bot's message as the chat draws it, then the
//! ask. Where the message doesn't fit whole it's cut from its end, and a line
//! says how much is left and what shows it.

use super::PAD;
use crate::tui::app::App;
use crate::tui::mentions::Stands;
use crate::tui::not_done::whether_done;
use crate::tui::view::Theme;
use crate::tui::view::ask::{Room, card};
use crate::tui::view::chat::{MEASURE, written};
use crate::tui::view::rows::Row;
use crate::tui::view::text::{clock, wrap};
use forge::text::{clean, place};
use forge_proto::ApprovalInfo;

/// The message an ask is about.
pub(super) struct Quoted<'a> {
    bot: &'a str,
    text: &'a str,
    at_ms: i64,
    /// Where the rest of it is, in words.
    rest: String,
}

impl<'a> Quoted<'a> {
    /// The message `a` is about, if it's about one.
    pub(super) fn of(app: &App, a: &'a ApprovalInfo) -> Option<Self> {
        if let Some(done) = whether_done(a) {
            let said = done.said.as_ref()?;
            return Some(Self {
                bot: &said.bot,
                text: &said.text,
                at_ms: said.at_ms,
                rest: format!(": o opens card #{}", done.card),
            });
        }
        let (mention, stands) = app.mention_in(a)?;
        let place = place(&mention.channel);
        Some(Self {
            bot: &mention.bot,
            text: &mention.text,
            at_ms: a.created_at_ms,
            rest: match stands {
                Stands::Message(_) => format!(": o opens it in {place}"),
                Stands::OnCard(card) => format!(": o opens card #{card}"),
                Stands::InChannel => format!(", in {place} at {}", clock(a.created_at_ms)),
            },
        })
    }
}

/// What ask `a` is about, `said`, a blank row and the ask's card, in at most
/// `most` rows.
pub(super) fn under_its_message(
    app: &App,
    t: &Theme,
    (a, said): (&ApprovalInfo, &Quoted<'_>),
    width: u16,
    room: Room,
    most: usize,
) -> Vec<Row> {
    let asked = card(app, a, t, width, room, most);
    let text = width.saturating_sub(PAD).clamp(10, MEASURE);
    let words = clean(said.text);
    let bot = clean(said.bot);
    let whole = written(app, t, (&bot, said.at_ms), words.trim_end(), text.into());
    let left = most.saturating_sub(asked.len() + 1);
    let mut rows = cut(whole, left, |rows| {
        let more = format!("⋯ {rows} more lines{}", said.rest);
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
