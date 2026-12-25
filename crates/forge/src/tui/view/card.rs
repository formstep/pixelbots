//! A card open on the Board screen (⏎, spec §10.1): its fields, its run and
//! what waits for it, its description, then its comments and its activity
//! in words. The description and the comments are drawn as messages in the
//! chat are, so what a bot wrote never passes for what Forge says of the
//! card. With the board's details off (§17.1) its version folds away and
//! its activity folds to the newest line; with them on, it shows what a bot
//! wrote over. Everything a card holds is
//! cleaned before it's drawn (§16.8).

use super::Theme;
use super::avatar;
use super::board::{facts, labeled};
use super::links::{linked, note_links};
use super::rows::{Row, paint, paint_targets};
use super::text::{clock, tail_cut, wrap, wrap_whole};
use super::words::{EDGE, HANG, Words, bar, mine};
use crate::tui::app::{App, Screen};
use crate::tui::markup::Reply;
use crate::tui::messages::{Author, Entry, Older};
use crate::tui::spots::Target;
use crate::tui::wheel;
use forge::cards::{activity, assignee, column, replaced};
use forge::text::clean;
use forge_proto::{Actor, CardDetail, CardInfo, CardPriority, EventRecord};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::Span;

/// The widest the card's text runs, however wide the terminal.
const READABLE: u16 = 100;

/// The most rows of a text a bot wrote over that the activity shows;
/// `forge card show` prints it whole.
const REPLACED: usize = 8;

pub(super) fn card(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let b = &app.board;
    let Some(card) = b.current() else {
        paint(frame, area, &[Row::text(0, "this card is gone", t.muted)]);
        return;
    };
    let area = Rect {
        width: area.width.min(READABLE),
        ..area
    };
    let rows = rows(app, card, t, area.width);
    let height = usize::from(area.height);
    let last = rows.len().saturating_sub(height);
    let from = b.scroll.min(last);
    let mut shown: Vec<Row> = rows.into_iter().skip(from).take(height).collect();
    // The last row says there's more, so a cut never reads as the end.
    if from < last
        && let Some(end) = shown.last_mut()
    {
        let below = last - from + 1;
        let more = Row::text(0, format!("… {below} more lines · ↓"), t.muted);
        *end = more.on(Target::More(wheel::page(height)));
    }
    paint_targets(frame, &app.spots, area, &shown);
    note_links(app, t, area, &shown);
}

/// The most rows the open card can be scrolled in `area`.
pub(super) fn scroll_most(app: &App, area: Rect) -> usize {
    let Some(card) = app.board.current() else {
        return 0;
    };
    // Where things are doesn't depend on their colours.
    let rows = rows(app, card, &Theme::plain(), area.width.min(READABLE));
    rows.len().saturating_sub(usize::from(area.height))
}

/// What `who` wrote in a card, as it is in the chat: yours on your panel
/// and as you wrote it, a bot's with what it marks up. Where it isn't known
/// who did, a bot may have: it's drawn as a bot's, never as yours.
fn written(app: &App, who: Option<&Actor>, text: &str, t: &Theme, wide: usize) -> Vec<Row> {
    let text = clean(text.trim_end());
    let words = Words {
        text: &text,
        links: app.links(&text),
        you: Vec::new(),
        t,
        width: wide.saturating_sub(usize::from(HANG)).max(1),
    };
    match who {
        Some(Actor::You) => words.yours(),
        Some(Actor::Bot(_)) | None => words.bots(Reply::Whole),
        // Forge's own words, with no mark before them.
        Some(Actor::Forge) => {
            let unmarked = |row: Row| row.after([Span::raw(" "), Span::raw(" ")]);
            words.page().into_iter().map(unmarked).collect()
        }
    }
}

/// The messages on a card: how many you and bots wrote, then each, with
/// what Forge says there of its runs and asks.
fn comments(app: &App, number: u64, t: &Theme, wide: usize) -> Vec<Row> {
    let Some(log) = app.on_card(number) else {
        return vec![Row::text(0, "loading comments…", t.muted)];
    };
    let said = |e: &&Entry| matches!(e.kind, Author::You | Author::Bot);
    let count = log.entries.iter().filter(said).count();
    let mut rows = vec![Row::new(
        0,
        vec![
            Span::styled("comments", t.strong),
            Span::styled(format!(" {count}"), t.muted),
        ],
    )];
    if log.older != Older::None {
        let whole = format!("⋯ earlier ones aren't here; `forge card show {number}` has them");
        rows.push(Row::text(0, whole, t.muted));
    }
    if log.entries.is_empty() {
        rows.push(Row::text(0, "none yet; c adds one", t.muted));
    }
    for (i, e) in log.entries.iter().enumerate() {
        let (author, text) = match e.kind {
            Author::You => (Actor::You, e.text.clone()),
            Author::Bot => (Actor::Bot(e.author.clone()), e.text.clone()),
            Author::Forge | Author::Shell | Author::Local => {
                let Some(text) = app.notice_in(&log.entries, i) else {
                    continue;
                };
                (Actor::Forge, text)
            }
        };
        rows.push(Row::blank());
        rows.extend(comment(app, &author, e.ts_ms, &text, t, wide));
    }
    rows
}

/// A comment: who wrote it and when, then what it says.
fn comment(app: &App, author: &Actor, ts_ms: i64, text: &str, t: &Theme, wide: usize) -> Vec<Row> {
    let at = Span::styled(format!(" {}", clock(ts_ms)), t.muted);
    let name = clean(author.name());
    let head = match author {
        Actor::You => {
            let you = Span::styled(name, t.accent.add_modifier(Modifier::BOLD));
            mine(t, vec![you, at])
        }
        Actor::Forge => Row::new(HANG, vec![Span::styled(name, t.muted), at]),
        Actor::Bot(_) => {
            let hue = avatar::hue(app, t, &name).add_modifier(Modifier::BOLD);
            let spark = avatar::mark(app, t, &name);
            Row::new(0, vec![spark, Span::raw(" "), Span::styled(name, hue), at])
        }
    };
    let mut rows = vec![head];
    rows.extend(written(app, Some(author), text, t, wide));
    rows
}

/// Who wrote a card's description, if it's known. A bot may have changed
/// one you wrote: until its details as it is now have come, that's not known
/// of a card changed since it was made.
fn describer<'a>(card: &'a CardInfo, detail: Option<&'a CardDetail>) -> Option<&'a Actor> {
    match detail {
        Some(d) if d.card.version >= card.version => Some(&d.description_by),
        _ if card.version == 1 => Some(&card.created_by),
        _ => None,
    }
}

fn rows(app: &App, card: &CardInfo, t: &Theme, width: u16) -> Vec<Row> {
    let room = usize::from(width).saturating_sub(12);
    let text = |s: String| vec![Span::styled(tail_cut(&s, room), t.text)];
    let title = format!("#{} {}", card.number, clean(&card.title));
    let title = wrap(&title, usize::from(width).max(1)).into_iter();
    let mut rows: Vec<Row> = title.map(|line| Row::text(0, line, t.strong)).collect();
    rows.extend([
        Row::blank(),
        labeled("column", text(column(&card.place().column)), t),
        labeled("assignee", text(assignee(card)), t),
    ]);
    if card.priority != CardPriority::Normal {
        rows.push(labeled("priority", text(card.priority.to_string()), t));
    }
    if !card.labels.is_empty() {
        rows.push(labeled("labels", text(clean(&card.labels.join(", "))), t));
    }
    if let Some(due) = &card.due {
        rows.push(labeled("due", text(clean(due)), t));
    }
    if !card.blocked_by.is_empty() {
        let numbers: Vec<String> = card.blocked_by.iter().map(|n| format!("#{n}")).collect();
        let numbers = linked(app, &numbers.join(", "), t, room);
        rows.push(labeled("blocked by", numbers, t));
    }
    rows.extend(facts(app, card, t, room));
    if app.details.shows(Screen::Board) {
        rows.push(labeled("version", text(card.version.to_string()), t));
    }
    let wide = usize::from(width);
    let detail = app
        .board
        .detail
        .as_ref()
        .filter(|d| d.card.number == card.number);
    if !card.description.trim().is_empty() {
        rows.push(Row::blank());
        let by = describer(card, detail);
        rows.extend(written(app, by, &card.description, t, wide));
    }
    let Some(detail) = detail else {
        rows.push(Row::blank());
        rows.push(Row::text(0, "loading comments and activity…", t.muted));
        return rows;
    };
    rows.push(Row::blank());
    rows.extend(comments(app, card.number, t, wide));
    rows.push(Row::blank());
    rows.extend(activity_rows(app, detail, t, wide));
    rows
}

/// Where an entry of the activity starts, after its time.
const SET_IN: u16 = 7;

/// A card's activity, oldest first, under its head; with the board's
/// details off (spec §17.1), the newest line stands for the rest and the
/// head says how many more `v` shows.
fn activity_rows(app: &App, detail: &CardDetail, t: &Theme, wide: usize) -> Vec<Row> {
    let all = &detail.activity;
    let folded = if app.details.shows(Screen::Board) {
        0
    } else {
        all.len().saturating_sub(1)
    };
    let mut head = vec![Span::styled("activity", t.strong)];
    if folded > 0 {
        let more = format!(" · the newest; {folded} more · v shows them");
        head.push(Span::styled(more, t.muted));
    }
    let mut rows = vec![Row::new(0, head)];
    for e in &all[folded..] {
        let what = activity(e, &detail.columns);
        rows.push(Row::new(
            0,
            vec![
                Span::styled(format!("{}  ", clock(e.ts_ms)), t.muted),
                Span::styled(tail_cut(&what, wide.saturating_sub(7)), t.text),
            ],
        ));
        if app.details.shows(Screen::Board) {
            rows.extend(written_over(e, t, wide));
        }
    }
    rows
}

/// What an entry of the activity wrote over, as it was: under Forge's name
/// for it, with the edge down its side that words not Forge's have.
fn written_over(e: &EventRecord, t: &Theme, wide: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    for (field, was) in replaced(e) {
        rows.push(Row::text(SET_IN, format!("its {field} was"), t.muted));
        let width = wide.saturating_sub(usize::from(SET_IN)).max(1);
        let text = was.replace('\t', "    ");
        let lines = text
            .lines()
            .flat_map(|line| wrap_whole(&[(line, t.muted)], width));
        let mut old: Vec<Row> = lines
            .map(|(line, broken)| {
                let row = Row::new(SET_IN - HANG, line.spans).broken(broken);
                row.after(bar(EDGE, t.theirs))
            })
            .collect();
        let more = old.len().saturating_sub(REPLACED);
        old.truncate(REPLACED);
        rows.extend(old);
        if more > 0 {
            let whole = "`forge card show` prints it whole";
            let more = format!("⋯ {more} more lines · {whole}");
            rows.push(Row::text(SET_IN, more, t.muted));
        }
    }
    rows
}
