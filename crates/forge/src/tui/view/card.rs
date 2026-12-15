//! A card open on the Board screen (⏎, spec §10.1): its fields, its run and
//! what waits for it, its description, then its comments and its activity
//! in words. Everything a card holds is cleaned before it's drawn (§16.8).

use super::Theme;
use super::board::{facts, labeled};
use super::rows::{Row, paint};
use super::text::{clock, tail_cut, wrap};
use crate::tui::app::App;
use forge::cards::{activity, assignee, column};
use forge::text::clean;
use forge_proto::CardInfo;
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
    rows.push(labeled("version", text(card.version.to_string()), t));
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
    rows.push(Row::text(0, "activity", t.strong));
    for e in &detail.activity {
        rows.push(Row::new(
            0,
            vec![
                Span::styled(format!("{}  ", clock(e.ts_ms)), t.muted),
                Span::styled(tail_cut(&activity(e), wide.saturating_sub(7)), t.text),
            ],
        ));
    }
    rows
}
