//! How much of your subscriptions' limits is used
//! (docs/design/usage-limits-screens.md): the rows over what the week used,
//! and the words on the list's line once one runs out. A limit whose reset
//! has passed says so until it's read again, and warns of nothing.

use crate::tui::after_limit::Switch;
use crate::tui::app::App;
use crate::tui::view::Theme;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{tail_cut, wrap};
use forge::columns::wide;
use forge::text::flowing;
use forge::when::near;
use forge_proto::{ProviderLimits, RunStatus, UsageLimit, WaitReason};
use ratatui::style::Style;
use ratatui::text::Span;

/// The columns after a limit's name. What's used ends where the tokens end
/// in the week's table under it, unless the budget there takes more columns.
const USED: usize = 9;
const RESETS: usize = 16;

/// Between a limit's name and what it warns of.
const SEP: &str = " · ";

/// What a limit is nearly used from, in percent.
const NEAR: u32 = 90;

/// How old the numbers get before they say of when they are.
const OLD: i64 = 10 * 60 * 1000;

/// Whose limits they are, until forged has said.
const CLAUDE: &str = "Claude";

/// How far a limit is that's all but used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Near,
    Reached,
}

/// Whether `limit` has started over since it was read.
fn is_past(limit: &UsageLimit, now: i64) -> bool {
    limit.resets_at_ms.is_some_and(|at| at <= now)
}

fn level(limit: &UsageLimit, now: i64) -> Option<Level> {
    match limit.percent {
        _ if is_past(limit, now) => None,
        ..NEAR => None,
        NEAR..100 => Some(Level::Near),
        100.. => Some(Level::Reached),
    }
}

/// What the list's line warns of, if a limit is all but used. One that's
/// reached is the footer's to say, once it stops work.
pub(super) fn warning(app: &App) -> Option<&'static str> {
    let read = app.factory.limits().iter().filter_map(|p| p.read.as_ref());
    let mut limits = read.flat_map(|read| &read.limits);
    let near = limits.any(|limit| level(limit, app.now_ms) == Some(Level::Near));
    near.then_some("! near a limit")
}

pub(super) fn rows(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let title = "Your limits";
    let about = " · all your use counts, also outside Forge";
    let about = tail_cut(about, width.saturating_sub(wide(title)));
    let mut rows = vec![Row::new(
        0,
        vec![Span::styled(title, t.strong), Span::styled(about, t.muted)],
    )];
    let now = app.now_ms;
    let said = Said { t, width, now };
    match &app.factory.limits {
        None => {
            rows.extend([Row::blank(), said.head(CLAUDE)]);
            rows.extend(said.words("loading…", t.muted));
        }
        Some(Err(why)) => {
            rows.extend([Row::blank(), said.head(CLAUDE)]);
            rows.extend(said.unread("can't be read", why));
        }
        Some(Ok(limits)) => {
            for provider in &limits.providers {
                rows.push(Row::blank());
                rows.extend(said.provider(app, provider));
            }
        }
    }
    rows
}

/// What's said of the limits, in rows `width` wide.
struct Said<'a> {
    t: &'a Theme,
    width: usize,
    now: i64,
}

impl Said<'_> {
    fn provider(&self, app: &App, provider: &ProviderLimits) -> Vec<Row> {
        let t = self.t;
        let name = flowing(&provider.name);
        let unread = provider.unread.as_deref();
        let Some(read) = &provider.read else {
            let mut rows = vec![self.head(&name)];
            rows.extend(match unread {
                Some(why) => self.unread("can't be read", why),
                None => self.words("loading…", t.muted),
            });
            return rows;
        };
        let what = self.dated(&name, read.at_ms);
        let mut rows = if read.limits.is_empty() {
            let none = format!("{name} gives no limits now.");
            let mut rows = vec![Row::new(0, what)];
            rows.extend(self.words(&none, t.muted));
            rows
        } else {
            let heads = [("used", t.muted), ("resets", t.muted)];
            let mut rows = vec![self.row(what, heads)];
            rows.extend(read.limits.iter().map(|limit| self.limit(limit)));
            rows
        };
        let mut levels = read.limits.iter().map(|limit| level(limit, self.now));
        if levels.any(|level| level == Some(Level::Reached))
            && let Some(runs) = waiting(app)
        {
            rows.extend(self.words(&runs, t.text));
        }
        if let Some(why) = unread {
            rows.extend(self.unread("can't be read now", why));
        }
        rows
    }

    /// A provider's name, alone.
    fn head(&self, name: &str) -> Row {
        Row::text(0, tail_cut(name, self.width), self.t.strong)
    }

    /// A provider's name, and of when its numbers are once they're old. A
    /// day takes the place of `as of` where both don't fit.
    fn dated(&self, name: &str, at_ms: i64) -> Vec<Span<'static>> {
        let room = self.room();
        let name = tail_cut(name, room);
        let mut spans = vec![Span::styled(name.clone(), self.t.strong)];
        if self.now - at_ms > OLD {
            let at = near(at_ms, self.now);
            let left = room.saturating_sub(wide(&name));
            let said = [format!(" · as of {at}"), format!(" · {at}")];
            let said = said.into_iter().find(|said| wide(said) <= left);
            spans.extend(said.map(|said| Span::styled(said, self.t.muted)));
        }
        spans
    }

    fn limit(&self, limit: &UsageLimit) -> Row {
        let t = self.t;
        let (warns, style) = match level(limit, self.now) {
            None => (None, t.muted),
            Some(Level::Near) => (Some("! nearly used"), t.accent),
            Some(Level::Reached) => (Some("! reached"), t.accent),
        };
        let after = warns.map_or(0, |warns| wide(SEP) + wide(warns));
        let name = tail_cut(&flowing(&limit.name), self.room().saturating_sub(after));
        let mut what = vec![Span::styled(name, t.text)];
        if let Some(warns) = warns {
            what.extend([Span::styled(SEP, t.muted), Span::styled(warns, t.accent)]);
        }
        let used = format!("{}%", limit.percent);
        let (used, resets) = match limit.resets_at_ms {
            Some(_) if is_past(limit, self.now) => (String::new(), "passed".into()),
            Some(at) => (used, near(at, self.now)),
            None => (used, String::new()),
        };
        let row = self.row(what, [(used.as_str(), style), (resets.as_str(), t.muted)]);
        match level(limit, self.now) {
            Some(Level::Reached) => row.saying_limit_reached(),
            _ => row,
        }
    }

    /// The columns left for a name.
    fn room(&self) -> usize {
        self.width.saturating_sub(USED + RESETS + 1)
    }

    /// `what`, and its two cells at the right edge.
    fn row(&self, what: Vec<Span<'static>>, [used, resets]: [(&str, Style); 2]) -> Row {
        let said: usize = what.iter().map(Span::width).sum();
        let gap = self.width.saturating_sub(said + USED + RESETS);
        let mut spans = what;
        spans.push(Span::raw(" ".repeat(gap)));
        spans.push(Span::styled(format!("{:>USED$}", used.0), used.1));
        spans.push(Span::styled(format!("{:>RESETS$}", resets.0), resets.1));
        Row::new(0, spans)
    }

    fn unread(&self, what: &str, why: &str) -> Vec<Row> {
        self.words(&format!("× {what}: {}", flowing(why)), self.t.bad)
    }

    fn words(&self, text: &str, style: Style) -> Vec<Row> {
        let lines = wrap(text, self.width).into_iter();
        lines.map(|line| Row::text(0, line, style)).collect()
    }
}

/// What becomes of the runs that wait for a limit to reset, if any do: as
/// your switch in Settings is now, and nothing until that's known.
fn waiting(app: &App) -> Option<String> {
    let waits = |run: &&forge_proto::RunSummary| {
        run.status == RunStatus::Waiting && run.wait_reason == Some(WaitReason::Provider)
    };
    let runs: Vec<u64> = app.runs.iter().filter(waits).map(|r| r.number).collect();
    let all = runs.len();
    let then = match (runs.as_slice(), &app.after_limit.switch) {
        ([], _) | (_, Switch::Loading | Switch::Failed(_)) => return None,
        ([run], Switch::GoesOn) => format!("Run #{run} goes on by itself"),
        (_, Switch::GoesOn) => format!("{all} runs go on by themselves"),
        ([run], Switch::AsksYou) => format!("Forge asks you about run #{run}"),
        (_, Switch::AsksYou) => format!("Forge asks you about {all} runs"),
    };
    Some(format!("{then} once the limit resets."))
}

#[cfg(test)]
mod tests;
