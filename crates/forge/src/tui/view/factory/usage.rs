//! What the factory's work used today and this week (spec §14.2, mockup
//! `read-only/FactoryUsage`): by bot, by what started it, by card and by
//! day, which says what of the day's budget each took, and how often it
//! needed you.

use super::counted;
use crate::tui::app::App;
use crate::tui::factory::is_spent;
use crate::tui::view::Theme;
use crate::tui::view::avatar;
use crate::tui::view::panes::Shown;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{cell, day, lasted, short_count, tail_cut, wrap};
use forge::text::clean;
use forge_proto::{RoutineSwitch, UsageSummary, Used, UsedInDay};
use ratatui::text::Span;

/// The columns of a table after what each row is of.
const TOKENS: usize = 9;
const SHARE: usize = 9;
const RUNS: usize = 7;

pub(super) fn rows(app: &App, t: &Theme, width: usize, shown: &Shown) -> (Vec<Row>, Option<usize>) {
    let mut rows = vec![Row::text(0, "Usage today", t.strong)];
    let mut say = |text: &str, style| {
        let lines = wrap(text, width).into_iter();
        rows.extend(lines.map(|l| Row::text(0, l, style)));
    };
    let usage = match &app.factory.usage {
        None => {
            say("loading…", t.muted);
            return (rows, None);
        }
        Some(Err(why)) => {
            say(&format!("× can't be read: {}", clean(why)), t.bad);
            return (rows, None);
        }
        Some(Ok(usage)) => usage,
    };
    let today = usage.today.tokens;
    if is_spent(usage, jiff::Timestamp::now().as_millisecond()) {
        say(
            "Routines start nothing more today: the budget is used.",
            t.accent,
        );
    }
    let table = Table { t, width, today };
    rows.extend(table.by_bot(app, usage));
    rows.extend(table.by_start(usage));
    rows.extend(table.by_card(usage));
    // The list's line says today's whole.
    let days = match usage.week.split_last() {
        Some((_, before)) if shown.says(&total(usage)) => before,
        _ => &usage.week,
    };
    rows.extend(table.week(usage, days));
    let today = rows.len() - 1;
    rows.push(Row::blank());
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
    (rows, Some(today))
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

/// How the day's tables are laid out.
struct Table<'a> {
    t: &'a Theme,
    width: usize,
    /// All the day's tokens, which each row has a share of.
    today: u64,
}

impl Table<'_> {
    /// `what`, with `cells` in columns at the right edge.
    fn row(&self, what: Vec<Span<'static>>, cells: &[(String, usize)]) -> Row {
        let after: usize = cells.iter().map(|(_, wide)| wide).sum();
        let used: usize = what.iter().map(Span::width).sum();
        let mut spans = what;
        let gap = self.width.saturating_sub(after + used);
        spans.push(Span::raw(" ".repeat(gap)));
        for (text, wide) in cells {
            spans.push(Span::styled(format!("{text:>wide$}"), self.t.muted));
        }
        Row::new(0, spans)
    }

    /// The columns left for what a row is of.
    fn room(&self, after: usize) -> usize {
        self.width.saturating_sub(after + 1)
    }

    fn heading(&self, what: &str, cells: &[(&str, usize)]) -> [Row; 2] {
        let cells: Vec<_> = cells.iter().map(|(c, w)| ((*c).to_string(), *w)).collect();
        let what = vec![Span::styled(what.to_string(), self.t.strong)];
        [Row::blank(), self.row(what, &cells)]
    }

    fn shared(&self, used: Used) -> Vec<(String, usize)> {
        let share = percent(used.tokens, self.today).unwrap_or_default();
        vec![(short_count(used.tokens), TOKENS), (share, SHARE)]
    }

    fn with_runs(&self, used: Used) -> Vec<(String, usize)> {
        let mut cells = self.shared(used);
        cells.push((used.runs.to_string(), RUNS));
        cells
    }

    fn by_bot(&self, app: &App, usage: &UsageSummary) -> Vec<Row> {
        if usage.by_bot.is_empty() {
            return Vec::new();
        }
        let heads = [("tokens", TOKENS), ("share", SHARE), ("runs", RUNS)];
        let mut rows = Vec::from(self.heading("by bot", &heads));
        let room = self.room(TOKENS + SHARE + RUNS).saturating_sub(2);
        rows.extend(usage.by_bot.iter().map(|by| {
            let id = by.name.as_deref().unwrap_or_default();
            let what = vec![
                avatar::mark(app, self.t, id),
                Span::raw(" "),
                Span::styled(tail_cut(&clean(id), room), self.t.text),
            ];
            self.row(what, &self.with_runs(by.used))
        }));
        rows
    }

    fn by_start(&self, usage: &UsageSummary) -> Vec<Row> {
        if usage.by_start.is_empty() {
            return Vec::new();
        }
        let heads = [("tokens", TOKENS), ("share", SHARE), ("runs", RUNS)];
        let mut rows = Vec::from(self.heading("by what started it", &heads));
        let room = self.room(TOKENS + SHARE + RUNS);
        rows.extend(usage.by_start.iter().map(|by| {
            let what = by.name.as_deref().map(clean);
            let what = what.unwrap_or_else(|| "you, in a chat or on a card".into());
            let what = Span::styled(tail_cut(&what, room), self.t.text);
            self.row(vec![what], &self.with_runs(by.used))
        }));
        rows
    }

    fn by_card(&self, usage: &UsageSummary) -> Vec<Row> {
        // With no card worked on there's nothing to tell apart.
        if usage.by_card.iter().all(|by| by.card.is_none()) {
            return Vec::new();
        }
        let heads = [("tokens", TOKENS), ("share", SHARE), ("", RUNS)];
        let mut rows = Vec::from(self.heading("by card", &heads));
        let room = self.room(TOKENS + SHARE + RUNS);
        rows.extend(usage.by_card.iter().map(|by| {
            let title = by.title.as_deref().map(clean).unwrap_or_default();
            let what = match by.card {
                Some(card) => format!("#{card} {title}"),
                None => "no card".into(),
            };
            let what = Span::styled(tail_cut(what.trim_end(), room), self.t.text);
            let mut cells = self.shared(by.used);
            cells.push((String::new(), RUNS));
            self.row(vec![what], &cells)
        }));
        rows
    }

    fn week(&self, usage: &UsageSummary, days: &[UsedInDay]) -> Vec<Row> {
        const BUDGET: usize = SHARE + RUNS;
        let budget = format!("of {} a day", short_count(usage.daily_tokens));
        let heads = [("tokens", TOKENS), (budget.as_str(), BUDGET)];
        let mut rows = Vec::from(self.heading("this week", &heads));
        let last = usage.week.len().saturating_sub(1);
        rows.extend(days.iter().enumerate().map(|(i, on)| {
            let what = if i == last {
                "today".to_string()
            } else {
                let on = day(on.from_ms).unwrap_or_default();
                on.strftime("%a %b %-d").to_string().to_lowercase()
            };
            let share = percent(on.used.tokens, usage.daily_tokens).unwrap_or_default();
            let cells = [(short_count(on.used.tokens), TOKENS), (share, BUDGET)];
            self.row(vec![Span::styled(what, self.t.text)], &cells)
        }));
        rows
    }
}
