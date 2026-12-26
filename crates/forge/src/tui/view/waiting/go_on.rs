//! The runs that ask whether they may go on, now that your Claude limit has
//! reset (docs/design/terminal-after-review-screens.md, "The limit switch"):
//! one question for them all, and which of them there are.

use super::super::text::tail_cut;
use crate::tui::app::App;
use forge::columns::wide;
use forge::runs::may_go_on;
use forge::text::{LEADS_CHAT, at_place, clean, one_line};
use forge_proto::RunSummary;

/// Between two of the runs.
const SEP: &str = " · ";

/// What's asked: `may 3 runs go on?`, or of one by its card or its bot.
pub(super) fn question(app: &App) -> String {
    match may_go_on(&app.runs)[..] {
        [run] => match run.card {
            Some(card) => format!("may #{card} go on?"),
            None => format!("may {} go on?", clean(&run.bot)),
        },
        ref runs => format!("may {} runs go on?", runs.len()),
    }
}

/// Which they are, in one row of `room` columns.
pub(super) fn which(app: &App, room: usize) -> String {
    let runs: Vec<String> = may_go_on(&app.runs).iter().map(|run| named(run)).collect();
    on_one_row(&runs, room)
}

/// A run by its card, or by its bot and where it was asked.
fn named(run: &RunSummary) -> String {
    if let Some(card) = run.card {
        let title = run.card_title.as_deref().map(one_line);
        let named = format!("#{card} {}", title.unwrap_or_default());
        return named.trim_end().to_string();
    }
    let place = if run.channel.strip_prefix('@') == Some(run.bot.as_str()) {
        "in its own chat".to_string()
    } else {
        at_place(&run.channel, LEADS_CHAT)
    };
    format!("{} {place}", clean(&run.bot))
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
