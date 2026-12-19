//! A card open on the Board screen (⏎, spec §10.1): its fields, its run and
//! what waits for it, its description, then its comments and its activity
//! in words. With the board's details off (§17.1) its version folds away
//! and its activity folds to the newest line. Everything a card holds is
//! cleaned before it's drawn (§16.8).

use super::Theme;
use super::board::{facts, labeled};
use super::rows::{Row, paint};
use super::text::{clock, tail_cut, wrap};
use crate::tui::app::{App, Screen};
use forge::cards::{activity, assignee, column};
use forge::text::clean;
use forge_proto::{CardInfo, EventRecord};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The widest the card's text runs, however wide the terminal.
const READABLE: u16 = 100;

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
    paint(frame, area, &rows[from..]);
}

fn rows(app: &App, card: &CardInfo, t: &Theme, width: u16) -> Vec<Row> {
    let room = usize::from(width).saturating_sub(12);
    let text = |s: String| vec![Span::styled(tail_cut(&s, room), t.text)];
    let mut rows = vec![
        Row::new(
            0,
            vec![
                Span::styled(format!("#{} ", card.number), t.strong),
                Span::styled(clean(&card.title), t.strong),
            ],
        ),
        Row::blank(),
        labeled("column", text(column(card.column).into()), t),
        labeled("assignee", text(assignee(card)), t),
        labeled("priority", text(card.priority.to_string()), t),
    ];
    if !card.labels.is_empty() {
        rows.push(labeled("labels", text(clean(&card.labels.join(", "))), t));
    }
    if let Some(due) = &card.due {
        rows.push(labeled("due", text(clean(due)), t));
    }
    if !card.blocked_by.is_empty() {
        let numbers: Vec<String> = card.blocked_by.iter().map(|n| format!("#{n}")).collect();
        rows.push(labeled("blocked by", text(numbers.join(", ")), t));
    }
    for (label, spans) in facts(app, card, t, room) {
        rows.push(labeled(label, spans, t));
    }
    if app.details.shows(Screen::Board) {
        rows.push(labeled("version", text(card.version.to_string()), t));
    }
    rows.push(Row::blank());
    let wide = usize::from(width);
    if card.description.trim().is_empty() {
        rows.push(Row::text(0, "no description; e edits it", t.muted));
    } else {
        rows.extend(
            wrap(&clean(&card.description), wide)
                .into_iter()
                .map(|l| Row::text(0, l, t.text)),
        );
    }
    let detail = app
        .board
        .detail
        .as_ref()
        .filter(|d| d.card.number == card.number);
    let Some(detail) = detail else {
        rows.push(Row::blank());
        rows.push(Row::text(0, "loading comments and activity…", t.muted));
        return rows;
    };
    rows.push(Row::blank());
    let count = detail.comments.len();
    rows.push(Row::new(
        0,
        vec![
            Span::styled("comments", t.strong),
            Span::styled(format!(" {count}"), t.muted),
        ],
    ));
    if count == 0 {
        rows.push(Row::text(0, "none yet; c adds one", t.muted));
    }
    for c in &detail.comments {
        rows.push(Row::new(
            0,
            vec![
                Span::styled(clean(c.author.name()), t.text),
                Span::styled(format!(" · {}", clock(c.created_at_ms)), t.muted),
            ],
        ));
        rows.extend(
            wrap(&clean(&c.text), wide.saturating_sub(2))
                .into_iter()
                .map(|l| Row::text(2, l, t.text)),
        );
    }
    rows.push(Row::blank());
    rows.extend(activity_rows(app, &detail.activity, t, wide));
    rows
}

/// A card's activity, oldest first, under its head; with the board's
/// details off (spec §17.1), the newest line stands for the rest and the
/// head says how many more `v` shows.
fn activity_rows(app: &App, all: &[EventRecord], t: &Theme, wide: usize) -> Vec<Row> {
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
    rows.extend(all[folded..].iter().map(|e| {
        Row::new(
            0,
            vec![
                Span::styled(format!("{}  ", clock(e.ts_ms)), t.muted),
                Span::styled(tail_cut(&activity(e), wide.saturating_sub(7)), t.text),
            ],
        )
    }));
    rows
}
