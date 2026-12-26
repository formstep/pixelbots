//! What the factory's work used this week (spec §14.2, "The usage page" in
//! `docs/design/terminal-after-review-screens.md`): each day's tokens
//! against the day's budget, how often it needed you today and what went
//! wrong.

use super::counted;
use crate::tui::app::App;
use crate::tui::view::Theme;
use crate::tui::view::panes::Shown;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{cell, short_count, tail_cut, wrap};
use forge::columns::wide;
use forge::text::clean;
use forge::when::{lasted, weekday};
use forge_proto::{RoutineSwitch, UsageSummary, UsedInDay};
use ratatui::style::Style;
use ratatui::text::Span;

const TITLE: &str = "Used in this factory";

/// The columns after a day; the budget's is wider where its head or a day's
/// share needs it.
const TOKENS: usize = 9;
const BUDGET: usize = 16;

/// The rows under your limits, but for what the picked line has `shown`.
pub(super) fn rows(app: &App, t: &Theme, width: usize, shown: &Shown) -> Vec<Row> {
    let say = |text: &str, style| {
        let lines = wrap(text, width).into_iter();
        lines.map(move |l| Row::text(0, l, style))
    };
    let unread = |text: &str, style| {
        let mut rows = vec![Row::text(0, TITLE, t.strong)];
        rows.extend(say(text, style));
        rows
    };
    let usage = match &app.factory.usage {
        None => return unread("loading…", t.muted),
        Some(Err(why)) => return unread(&format!("× can't be read: {}", clean(why)), t.bad),
        Some(Ok(usage)) => usage,
    };
    let mut rows = Table { t, width }.week(usage, shown);
    if app.budget_spent() {
        rows.extend(say(
            "Routines start nothing more today: the budget is used.",
            t.accent,
        ));
    }
    if !rows.is_empty() {
        rows.push(Row::blank());
    }
    let wrong = wrong(app, usage, shown).map(|said| ("went wrong", said));
    for (label, said) in [("needed you", needed(usage))].into_iter().chain(wrong) {
        const LABEL: usize = 13;
        let lines = wrap(&said, width.saturating_sub(LABEL).max(1));
        rows.extend(lines.into_iter().enumerate().map(|(i, line)| {
            let label = if i == 0 { label } else { "" };
            let label = Span::styled(cell(label, LABEL), t.muted);
            Row::new(0, vec![label, Span::styled(line, t.text)])
        }));
    }
    rows
}

/// `412k of 2M tokens`: what the day used of its budget.
pub(super) fn total(usage: &UsageSummary) -> String {
    let budget = short_count(usage.daily_tokens);
    format!("{} of {budget} tokens", short_count(usage.today.tokens))
}

/// `part` of `whole` in percent, rounded; none of nothing.
fn percent(part: u64, whole: u64) -> Option<String> {
    if whole == 0 {
        return None;
    }
    let (part, whole) = (u128::from(part), u128::from(whole));
    let share = (part * 100 + whole / 2) / whole;
    Some(if share == 0 && part > 0 {
        "<1%".into()
    } else {
        format!("{share}%")
    })
}

fn needed(usage: &UsageSummary) -> String {
    let asks = usize::try_from(usage.asks).unwrap_or(usize::MAX);
    let answered = usage.answered_in_ms.map(lasted);
    let answered = answered.map(|after| format!(", answered in {after} on average"));
    format!("{} today", counted(asks, "ask")) + &answered.unwrap_or_default()
}

/// The runs that failed, and the routines that switched themselves off
/// unless the list is beside, which says so of each.
fn wrong(app: &App, usage: &UsageSummary, shown: &Shown) -> Option<String> {
    let failed = usize::try_from(usage.failed).unwrap_or(usize::MAX);
    let routines = app.routines.shown().into_iter();
    let tripped = routines.filter(|a| a.switch == RoutineSwitch::Tripped);
    let tripped = tripped.count();
    if failed == 0 && tripped == 0 {
        return Some("nothing today".into());
    }
    let tripped = if shown.is_empty() { tripped } else { 0 };
    let mut parts = Vec::new();
    parts.extend((failed > 0).then(|| format!("{} failed", counted(failed, "run"))));
    parts.extend((tripped > 0).then(|| {
        let itself = if tripped == 1 { "itself" } else { "themselves" };
        format!("{} switched {itself} off", counted(tripped, "routine"))
    }));
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// How the week's table is laid out.
struct Table<'a> {
    t: &'a Theme,
    width: usize,
}

impl Table<'_> {
    /// The week by day; without today where the picked line says its total,
    /// and nothing if that leaves no day.
    fn week(&self, usage: &UsageSummary, shown: &Shown) -> Vec<Row> {
        let Some((today, before)) = usage.week.split_last() else {
            return Vec::new();
        };
        let head = format!("of {} a day", short_count(usage.daily_tokens));
        let share = |on| percent(on, usage.daily_tokens).unwrap_or_default();
        let shares = usage.week.iter().map(|on| wide(&share(on.used.tokens)));
        // A blank before the widest.
        let budget = shares.fold(wide(&head), usize::max) + 1;
        let budget = budget.max(BUDGET);
        let cells = |tokens: &str, of: &str| format!("{tokens:>TOKENS$}{of:>budget$}");
        let day = |on: &UsedInDay, name: &str| {
            let used = on.used.tokens;
            let cells = cells(&short_count(used), &share(used));
            self.row(name, self.t.text, &cells)
        };
        let mut days: Vec<Row> = before
            .iter()
            .map(|on| day(on, &weekday(on.from_ms)))
            .collect();
        if !shown.says(&total(usage)) {
            days.push(day(today, "today"));
        }
        if !days.is_empty() {
            days.insert(0, self.row(TITLE, self.t.strong, &cells("tokens", &head)));
        }
        days
    }

    /// `what`, and its two `cells` at the right edge, whose blank columns it
    /// may take where there are no others. Then `what` is cut: the numbers
    /// stay whole.
    fn row(&self, what: &str, style: Style, cells: &str) -> Row {
        let cells = cells.trim_start();
        let room = self.width.saturating_sub(wide(cells));
        let what = tail_cut(what, room.saturating_sub(1));
        let gap = room.saturating_sub(wide(&what));
        Row::new(
            0,
            vec![
                Span::styled(what, style),
                Span::raw(" ".repeat(gap)),
                Span::styled(cells.to_string(), self.t.muted),
            ],
        )
    }
}
