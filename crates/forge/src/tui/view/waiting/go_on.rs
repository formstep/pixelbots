//! The runs that ask whether they may go on, now that your Claude limit has
//! reset (docs/design/terminal-after-review-screens.md, "The limit switch"):
//! one question for them all, which of them there are, and its one key.

use super::super::Theme;
use super::super::ask::{UNPICKED, WAITS};
use super::super::rows::Row;
use super::super::text::{tail_cut, wrap_styled};
use super::PAD;
use crate::tui::app::App;
use forge::columns::wide;
use forge::runs::may_go_on;
use forge::text::{at_place, one_line};
use forge_proto::{LEAD_CHAT, RunSummary};
use ratatui::style::Modifier;
use ratatui::text::Span;

/// Between two of the runs.
const SEP: &str = " · ";

/// What's asked: `may 3 runs go on?`, or of one by its card or its bot.
pub(super) fn question(app: &App) -> String {
    match may_go_on(&app.runs)[..] {
        [run] => match run.card {
            Some(card) => format!("may #{card} go on?"),
            None => format!("may {} go on?", app.shown_as(&run.bot)),
        },
        ref runs => format!("may {} runs go on?", runs.len()),
    }
}

/// The whole of it, in rows `width` wide.
pub(super) fn asked(app: &App, t: &Theme, width: u16) -> Vec<Row> {
    let runs = may_go_on(&app.runs);
    let room = usize::from(width.saturating_sub(PAD * 2)).max(10);
    let beside = PAD + u16::try_from(wide(WAITS)).unwrap_or(0);
    let asks = format!("Claude's limit has reset: {}", question(app));
    let lines = wrap_styled(&[(&asks, t.strong)], room - wide(WAITS)).into_iter();
    let mut rows: Vec<Row> = lines
        .enumerate()
        .map(|(i, line)| match i {
            0 => {
                let mut spans = vec![Span::styled(WAITS, t.accent)];
                spans.extend(line.spans);
                Row::new(PAD, spans)
            }
            _ => Row::new(beside, line.spans),
        })
        .collect();
    let which: Vec<String> = runs.iter().map(|run| named(app, run)).collect();
    rows.push(Row::text(PAD, on_one_row(&which, room), t.muted));
    let key = t.muted.add_modifier(Modifier::BOLD);
    let yes = [(UNPICKED, t.text), ("y", key), ("  go on", t.text)];
    let yes = yes.map(|(text, style)| Span::styled(text, style));
    rows.push(Row::new(PAD, yes.into()));
    rows
}

/// A run by its card, or by its bot and where it was asked.
fn named(app: &App, run: &RunSummary) -> String {
    if let Some(card) = run.card {
        let title = run.card_title.as_deref().map(one_line);
        let named = format!("#{card} {}", title.unwrap_or_default());
        return named.trim_end().to_string();
    }
    let own = match run.channel.strip_prefix('@') {
        Some(bot) => bot == run.bot,
        None => run.channel == LEAD_CHAT && app.lead() == Some(&run.bot),
    };
    let place = if own {
        "in its own chat".to_string()
    } else {
        at_place(&run.channel, &app.leads_chat())
    };
    format!("{} {place}", app.shown_as(&run.bot))
}

/// As many of the `runs` as fit whole in `room` columns, and how many more
/// there are; the first one at least, cut if it has to be.
fn on_one_row(runs: &[String], room: usize) -> String {
    let more = |shown: usize| match runs.len() - shown {
        0 => String::new(),
        left => format!("{SEP}{left} more"),
    };
    let said = |shown: usize| format!("{}{}", runs[..shown].join(SEP), more(shown));
    let fits = |shown: &usize| wide(&said(*shown)) <= room;
    if let Some(shown) = (1..=runs.len()).rev().find(fits) {
        return said(shown);
    }
    let first = runs.first().map_or("", String::as_str);
    let left = more(1.min(runs.len()));
    format!(
        "{}{left}",
        tail_cut(first, room.saturating_sub(wide(&left)))
    )
}
