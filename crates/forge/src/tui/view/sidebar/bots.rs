//! The bots of what's picked but the lead, a line each: its spark and name, and at the
//! right edge the card it's on or else what it's doing, unless it's idle.
//! The spark's shape is the status's glyph, so the words don't repeat one.

use super::super::Theme;
use super::super::avatar;
use super::super::rows::Row;
use super::super::text::tail_cut;
use super::{List, apart, chat_row, is_open, width};
use crate::tui::app::{App, Screen};
use crate::tui::side::{Row as SideRow, Side};
use forge::columns::wide;
use forge_proto::{BotInfo, BotStatus, LEAD_CHAT};
use ratatui::style::Style;
use ratatui::text::Span;

/// The fewest columns a cut word still says something in.
const LEAST: usize = 3;

pub(super) fn bots(app: &App, t: &Theme, across: u16) -> List {
    let bots = app.listed_bots();
    let is_open = |bot: &&BotInfo| is_open(app, &SideRow::Chat(format!("@{}", bot.id)));
    List {
        side: Side::Bots,
        heading: if app.picked() == LEAD_CHAT {
            "bots"
        } else {
            "its bots"
        },
        open: bots.iter().position(is_open),
        rows: bots.iter().map(|bot| line(app, t, bot, across)).collect(),
        asks: Vec::new(),
        foot: None,
    }
}

/// What's at the right edge of a bot's line.
struct Said {
    words: String,
    style: Style,
    /// Whether it says all of what the bot does.
    whole: bool,
}

fn line(app: &App, t: &Theme, bot: &BotInfo, across: u16) -> Row {
    let room = usize::from(width(across)).saturating_sub(avatar::WIDTH);
    let name = app.shown_as(&bot.id);
    let (name, said) = if let Some(said) = on_card(bot, t) {
        // A card's number is never cut: the name is.
        let left = room.saturating_sub(wide(&said.words) + 1);
        (tail_cut(&name, left), Some(said))
    } else {
        let name = tail_cut(&name, room);
        let left = room.saturating_sub(wide(&name) + 1);
        (name, status(app, bot, t, left))
    };
    let says_work = match &said {
        Some(said) => said.whole,
        // An idle bot's name alone says so.
        None => bot.status == BotStatus::Idle,
    };
    let mut spans = avatar::line(app, t, &bot.id);
    spans.extend([Span::raw(" "), Span::styled(name, t.strong)]);
    let said = said.map(|said| Span::styled(said.words, said.style));
    let row = chat_row(
        app,
        t,
        &format!("@{}", bot.id),
        apart(spans, said, across),
        across,
    );
    // That it reads for your `@all` isn't said here.
    if says_work && !app.only_reads(bot) {
        row.saying_work_of(&bot.id)
    } else {
        row
    }
}

/// The card a bot works on or asks you about.
fn on_card(bot: &BotInfo, t: &Theme) -> Option<Said> {
    let card = bot.card?;
    let (words, style) = match bot.status {
        BotStatus::Running => (format!("on #{card}"), t.good),
        BotStatus::Waiting => (format!("◆ #{card}"), t.accent),
        BotStatus::Queued | BotStatus::Interrupted | BotStatus::Idle => return None,
    };
    let whole = true;
    Some(Said {
        words,
        style,
        whole,
    })
}

/// What a bot is doing in words, then the notes waiting for it
/// (` · 1 note`), in the `room` its name leaves: the notes go first, and
/// whole, then the end of the word.
fn status(app: &App, bot: &BotInfo, t: &Theme, room: usize) -> Option<Said> {
    let notes = match bot.notes {
        0 => None,
        1 => Some("1 note".to_string()),
        n => Some(format!("{n} notes")),
    };
    let said = |words, style, whole| Said {
        words,
        style,
        whole,
    };
    let Some((doing, style)) = doing(app, bot, t) else {
        let notes = notes.filter(|notes| wide(notes) <= room);
        return notes.map(|notes| said(notes, t.muted, true));
    };
    let both = notes.map(|notes| format!("{doing} · {notes}"));
    if let Some(both) = both.filter(|both| wide(both) <= room) {
        return Some(said(both, style, true));
    }
    let whole = wide(&doing) <= room;
    (whole || room >= LEAST).then(|| said(tail_cut(&doing, room), style, whole))
}

/// What a bot is doing, in words. Nothing for an idle bot. Its run's
/// number shows with the chat's details on (spec §17.1).
fn doing(app: &App, bot: &BotInfo, t: &Theme) -> Option<(String, Style)> {
    let run = bot.run.filter(|_| app.details.shows(Screen::Chat));
    let words = match (bot.status, run) {
        (BotStatus::Running, Some(n)) => format!("run #{n}"),
        (BotStatus::Running, None) => "working".into(),
        (BotStatus::Queued, Some(n)) => format!("run #{n} queued"),
        (BotStatus::Queued, None) => "queued".into(),
        (BotStatus::Waiting, _) => "asking you".into(),
        (BotStatus::Interrupted, _) => "interrupted".into(),
        (BotStatus::Idle, _) => return None,
    };
    Some((words, t.tone(forge::glyphs::bot(bot.status).tone)))
}
