//! The factory page's runs (spec §10.4, mockup `Runs`): all of them by day,
//! and the selected one with its steps beside them, or under them where the
//! terminal is narrow. They always show their details (spec §17.1): each
//! step, where a run works and its tokens. Steps that don't fit, and only
//! those, scroll under a line that names each one that went wrong.

use super::factory;
use super::panes::{Listing, Panes, Shown};
use super::rows::Row;
use super::text::{short_count, tail_cut, wrap};
use super::{MARGIN, PICKED, Theme};
use crate::tui::activity::words;
use crate::tui::app::App;
use crate::tui::factory::has_ended;
use crate::tui::spots::{List, Listed, Target};
use crate::tui::wheel;
use forge::columns::wide;
use forge::runs::waits_for_claude;
use forge::text::{LEADS_CHAT, clean, tilde_home};
use forge::when::{clock, date, day, lasted, near};
use forge_proto::{RunDetail, RunStatus, RunSummary, StepInfo, StepKind, StepStatus};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The list's width when the detail stands beside it.
const LIST: u16 = 60;
/// The columns of a run's line: `run #153`, the bot, its status.
const NUMBER: usize = 10;
const BOT: usize = 16;
const STATUS: usize = 15;

/// The runs' own page (spec §10.4), under the way back to the factory's.
pub(super) fn runs(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let (head, panes) = Panes::new(app, area, 1, LIST);
    factory::crumb(frame, app, t, head);
    panes.draw(
        frame,
        app,
        t,
        List::Runs,
        |width| listing(app, t, width),
        |area, shown| detail_rows(app, t, area, panes.pad, shown),
    );
}

/// The runs by day, in a pane `width` wide.
fn listing(app: &App, t: &Theme, width: u16) -> Listing {
    if app.runs.is_empty() {
        let empty = "No runs yet. Ask a bot something in the chat.";
        return Listing::unpicked(vec![Row::text(MARGIN, empty, t.muted)]);
    }
    let inner = usize::from(width.saturating_sub(MARGIN * 2));
    let mut rows = Vec::new();
    let mut selected = 0;
    let mut shown_day = None;
    for (i, r) in app.runs.iter().enumerate() {
        let on = date(r.created_at_ms);
        if shown_day != Some(on) {
            if !rows.is_empty() {
                rows.push(Row::blank());
            }
            let label = day(r.created_at_ms, app.now_ms);
            rows.push(Row::text(MARGIN, label, t.muted));
            shown_day = Some(on);
        }
        let picked = i == app.run_cursor;
        if picked {
            selected = rows.len();
        }
        let mut line = run_line(app, r, picked, t, inner);
        if picked {
            line = line.marked(PICKED, t.accent);
        }
        for row in [line, Row::text(MARGIN, about(r, inner), t.muted)] {
            let row = row.on(Listed::Run(r.number));
            rows.push(if picked {
                row.fill(0, width, t.picked)
            } else {
                row
            });
        }
    }
    Listing {
        picked: selected..selected + 2,
        ..Listing::unpicked(rows)
    }
}

/// When a run that ended did, or when it was asked for: the time a line
/// about it has.
pub(super) fn time_of(r: &RunSummary) -> i64 {
    if has_ended(r.status) {
        r.updated_at_ms
    } else {
        r.created_at_ms
    }
}

/// How long a run took that's over, if it had begun.
pub(super) fn took(r: &RunSummary) -> Option<String> {
    let begun = has_ended(r.status) && r.status != RunStatus::Rejected;
    begun.then(|| lasted(r.updated_at_ms - r.created_at_ms))
}

/// The time of a run's line, under the day it was asked for: with the day it
/// ended if that's another one.
fn time(app: &App, r: &RunSummary) -> String {
    let at = time_of(r);
    if date(at) == date(r.created_at_ms) {
        clock(at)
    } else {
        format!("{} {}", day(at, app.now_ms), clock(at))
    }
}

/// `run #153  qa  ● running  11:10`, the time at the right edge.
fn run_line(app: &App, r: &RunSummary, selected: bool, t: &Theme, width: usize) -> Row {
    let look = forge::cards::look(r.status, r.wait_reason);
    let status = if waits_for_claude(r.status, r.wait_reason) {
        t.muted
    } else {
        t.text
    };
    let time = time(app, r);
    let bot = if width >= NUMBER + BOT + STATUS + wide(&time) {
        BOT
    } else {
        10
    };
    let mut spans = vec![
        Span::styled(
            format!("{:<NUMBER$}", format!("run #{}", r.number)),
            if selected { t.accent } else { t.muted },
        ),
        Span::styled(
            format!("{:<bot$}", tail_cut(&clean(&r.bot), bot - 1)),
            t.strong,
        ),
        Span::styled(format!("{} ", look.glyph), t.tone(look.tone)),
        Span::styled(r.status.to_string(), status),
    ];
    let used: usize = spans.iter().map(Span::width).sum();
    if used + 1 + wide(&time) <= width {
        spans.push(Span::raw(" ".repeat(width - used - wide(&time))));
        spans.push(Span::styled(time, t.muted));
    }
    Row::new(MARGIN, spans)
}

/// Where a run came from.
fn from(r: &RunSummary) -> String {
    format!("from {}", place(&r.channel))
}

/// Which project a run is of, unless it's the one whose chat it came from:
/// that has its name.
fn project(r: &RunSummary) -> Option<String> {
    (r.project != r.channel).then(|| clean(&r.project))
}

/// A run's second line: where it came from and what holds it up. Where that
/// doesn't fit, whole parts are left out: its project first, then where it
/// came from. Only why it failed is cut, if that's too long.
fn about(r: &RunSummary, width: usize) -> String {
    let room = width.saturating_sub(NUMBER);
    let waits = r.wait_reason.map(forge::runs::waits);
    let tainted = r.tainted.then(|| "! tainted".to_string());
    let holds: Vec<String> = waits.into_iter().chain(tainted).collect();
    let after = |came: Vec<String>| [came, holds.clone()].concat().join(" · ");
    let project = project(r).map(|project| after(vec![from(r), project]));
    let in_order = [project, Some(after(vec![from(r)])), Some(after(Vec::new()))];
    let fits = |line: &String| wide(line) <= room;
    let line = in_order.into_iter().flatten().find(fits);
    let mut parts: Vec<String> = line.filter(|line| !line.is_empty()).into_iter().collect();
    parts.extend(r.error.as_deref().map(on_a_line));
    let indent = " ".repeat(NUMBER);
    format!("{indent}{}", tail_cut(&parts.join(" · "), room))
}

/// Why a run failed, on one line.
fn on_a_line(error: &str) -> String {
    clean(error).replace('\n', " ")
}

/// Where a run answers, in words: `the factory's chat`, `#shop`, `qa chat`,
/// or card `#61`.
pub(super) fn place(chat: &str) -> String {
    match chat.strip_prefix('@') {
        Some(bot) => format!("{} chat", clean(bot)),
        None => forge::text::place(chat, LEADS_CHAT),
    }
}

/// The selected run: what became of it and when, its steps, and what
/// you can do with it, but for what its line in the list has `shown`.
fn detail_rows(app: &App, t: &Theme, area: Rect, pad: u16, shown: &Shown) -> Vec<Row> {
    let detail = Detail::of(app, t, area, pad, shown);
    detail.map_or_else(Vec::new, |d| d.rows(t, app.steps_from))
}

/// Which of the selected run's steps the runs' page shows in a screen body
/// `area`, as it's laid out now; none on another page, or with no run.
pub(super) fn window(app: &App, area: Rect) -> Option<Window> {
    if !app.on_runs() {
        return None;
    }
    let t = Theme::plain();
    let (_, panes) = Panes::new(app, area, 1, LIST);
    let (detail, shown) = panes.detail(|width| listing(app, &t, width));
    let detail = Detail::of(app, &t, detail, panes.pad, &shown);
    detail.map(|d| d.window(app.steps_from))
}

/// The selected run's detail, before its steps are fitted in.
struct Detail<'a> {
    /// What stays put above the steps.
    top: Vec<Row>,
    /// The steps, once loaded.
    steps: &'a [StepInfo],
    /// What stays put under them: an interrupted run's keys.
    bottom: Vec<Row>,
    width: usize,
    height: usize,
}

impl<'a> Detail<'a> {
    /// The selected run's detail in `area`, if a run is selected, but for
    /// what its line in the list has `shown`, with `pad` blank rows between
    /// the run's facts and its steps: none on a short terminal, where words
    /// come before space.
    fn of(app: &'a App, t: &Theme, area: Rect, pad: u16, shown: &Shown) -> Option<Self> {
        let r = app.selected_run()?;
        let width = usize::from(area.width).max(10);
        let detail = app.detail.as_ref().filter(|d| d.run.number == r.number);
        // The loaded run is the newer word on its status.
        let r = detail.map_or(r, |d| &d.run);
        let mut top = Vec::new();
        let said = |top: &mut Vec<Row>, text: &str, style| {
            top.extend(
                wrap(text, width)
                    .into_iter()
                    .map(|l| Row::text(0, l, style)),
            );
        };
        // Another's name may hold the project's, so that's looked for as
        // the line sets it apart.
        let project = project(r).filter(|project| !shown.says(&format!("· {project}")));
        let waits = r.wait_reason.map(forge::runs::waits);
        let bot = Some(clean(&r.bot)).filter(|bot| !shown.says(bot));
        let from = Some(from(r)).filter(|from| !shown.says(from));
        let waits = waits.filter(|waits| !shown.says(waits));
        let cut = bot.into_iter().chain(from).chain(project).chain(waits);
        let facts: Vec<String> = cut.chain(lasts(app, r)).chain(facts(r, detail)).collect();
        if !facts.is_empty() {
            said(&mut top, &facts.join(" · "), t.muted);
        }
        let error = r.error.as_deref();
        if let Some(error) = error.filter(|error| !shown.says(&on_a_line(error))) {
            said(&mut top, &clean(error), t.bad);
        }
        if r.tainted {
            said(&mut top, &tainted(r), t.accent);
        }
        if !top.is_empty() {
            top.extend((0..pad).map(|_| Row::blank()));
        }
        let steps = detail.map_or(&[][..], |d| &d.steps);
        match detail {
            None => match app.unread(r.number) {
                Some(why) => {
                    let why = format!("its steps can't be read: {}", clean(why));
                    said(&mut top, &why, t.bad);
                }
                None => said(&mut top, "loading its steps…", t.muted),
            },
            Some(_) if steps.is_empty() => said(&mut top, "no steps yet", t.muted),
            Some(_) => said(&mut top, "steps, saved as they ran", t.muted),
        }
        // What an interrupted run's keys do isn't in the footer's two
        // words; a working run's `^c stop` is, so it isn't said twice.
        let mut bottom = Vec::new();
        if r.status == RunStatus::Interrupted {
            let keys = [
                ("r", " resume from the last saved step · "),
                ("d", " discard"),
            ];
            let spans = keys.iter().flat_map(|(key, what)| {
                [Span::styled(*key, t.strong), Span::styled(*what, t.muted)]
            });
            bottom = vec![Row::blank(), Row::new(0, spans.collect())];
        }
        // Steps that all show say themselves how each went.
        let height = usize::from(area.height);
        let hidden = top.len() + steps.len() + bottom.len() > height;
        if let Some(wrong) = went_wrong(steps).filter(|_| hidden) {
            said(&mut top, &wrong, t.bad);
        }
        Some(Self {
            top,
            steps,
            bottom,
            width,
            height,
        })
    }

    /// The steps shown in the rows the rest leaves, from step index `at`,
    /// or the newest at the bottom.
    fn window(&self, at: Option<usize>) -> Window {
        let room = self
            .height
            .saturating_sub(self.top.len() + self.bottom.len());
        Window::new(self.steps.len(), room, at)
    }

    fn rows(self, t: &Theme, at: Option<usize>) -> Vec<Row> {
        let Window { from, to, .. } = self.window(at);
        let page = wheel::page(to - from);
        let mut rows = self.top;
        if from > 0 {
            rows.push(cut(&self.steps[..from], "earlier", t).on(Target::More(-page)));
        }
        let width = self.width;
        let number = number_width(self.steps);
        rows.extend(
            self.steps[from..to]
                .iter()
                .map(|s| step(s, t, number, width)),
        );
        if to < self.steps.len() {
            rows.push(cut(&self.steps[to..], "later", t).on(Target::More(page)));
        }
        rows.extend(self.bottom);
        rows
    }
}

/// Which of a run's steps show: `from..to`, with a line for the ones
/// above and one for those below when there are any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Window {
    from: usize,
    to: usize,
    /// The first step shown when the newest is at the bottom.
    last: usize,
    len: usize,
    room: usize,
}

impl Window {
    /// `len` steps in `room` rows from step index `at`, or the newest at
    /// the bottom. Each side that's cut takes a row for its line; one step
    /// shows however little room there is. From `at` the steps are cut
    /// below even where it's the first step the newest shows, as a page
    /// back from the newest can be.
    fn new(len: usize, room: usize, at: Option<usize>) -> Self {
        let last = if len <= room {
            0
        } else {
            len - room.saturating_sub(1).clamp(1, len)
        };
        let from = at.map_or(last, |at| at.min(last));
        let to = if at.is_none() || last == 0 {
            len
        } else {
            let lines = if from == 0 { 1 } else { 2 };
            (from + room.saturating_sub(lines).max(1)).min(len)
        };
        Self {
            from,
            to,
            last,
            len,
            room,
        }
    }

    /// Whether every step shows.
    pub(super) fn fits(&self) -> bool {
        self.last == 0
    }

    /// The first step shown a page on (`down`) or back. A page keeps the
    /// step at its edge: pgdn makes the bottom step the top one, pgup the
    /// top step the bottom one, so one carries over whichever side is cut.
    /// `None` is the newest at the bottom, which then follows new steps.
    pub(super) fn paged(&self, down: bool) -> Option<usize> {
        if self.fits() {
            return None;
        }
        // With room for one step only, the next one is a page.
        if down {
            let from = (self.to - 1).max(self.from + 1);
            Some(from).filter(|from| *from < self.last)
        } else {
            let from = self.ending_at(self.from + 1);
            let back = Self::new(self.len, self.room, Some(from));
            if (back.from, back.to) == (self.from, self.to) {
                Some(self.from.saturating_sub(1))
            } else {
                Some(from)
            }
        }
    }

    /// The first step shown `by` steps on, or back when it's less than 0;
    /// `None` as in [`Self::paged`].
    pub(super) fn moved(&self, by: isize) -> Option<usize> {
        let from = self.from.saturating_add_signed(by);
        Some(from).filter(|from| *from < self.last)
    }

    /// The first step of the window whose steps end at `to`, with both
    /// sides cut; or the first step of all, when the window from it
    /// reaches `to`.
    fn ending_at(&self, to: usize) -> usize {
        if Self::new(self.len, self.room, Some(0)).to >= to {
            return 0;
        }
        let shown = self.room.saturating_sub(2).max(1);
        to.saturating_sub(shown)
    }
}

/// What tainted a run (spec §16.1), and what that means for it.
pub(super) fn tainted(r: &RunSummary) -> String {
    let read = if r.taint_sources.is_empty() {
        "untrusted content".to_string()
    } else {
        r.taint_sources
            .iter()
            .map(|s| clean(s))
            .collect::<Vec<_>>()
            .join("; ")
    };
    format!("! it read {read}: it can't widen its permissions, and it asks before a push")
}

/// How long a run took, or since when it stands still if that isn't when it
/// was asked for. What became of it, its line in the list says.
fn lasts(app: &App, r: &RunSummary) -> Option<String> {
    let [asked, since] = [r.created_at_ms, r.updated_at_ms].map(|at| near(at, app.now_ms));
    match r.status {
        RunStatus::Waiting | RunStatus::Suspended | RunStatus::Interrupted => {
            (since != asked).then(|| format!("since {since}"))
        }
        _ => took(r).map(|took| format!("took {took}")),
    }
}

/// What became of a run and when, after `run #N`: `failed at 23:41`.
pub(super) fn became(r: &RunSummary) -> String {
    let at = clock(r.updated_at_ms);
    match r.status {
        RunStatus::Proposed => "is proposed".into(),
        RunStatus::Queued => "is queued".into(),
        RunStatus::Running => "is running".into(),
        RunStatus::Waiting => format!("is waiting since {at}"),
        RunStatus::Completed => format!("completed at {at}"),
        RunStatus::Failed => format!("failed at {at}"),
        RunStatus::Cancelled => format!("was cancelled at {at}"),
        RunStatus::Rejected => format!("was rejected at {at}"),
        RunStatus::Suspended => format!("is suspended since {at}"),
        RunStatus::Interrupted => format!("was interrupted at {at}"),
    }
}

/// Where the run works, and what it has used once it has used any. Whose it
/// is and from where, its lines in the list say.
fn facts(r: &RunSummary, detail: Option<&RunDetail>) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(folder) = detail.and_then(|d| d.workspace.as_deref()) {
        parts.push(format!("in {}", clean(&tilde_home(folder))));
    }
    if r.tokens_in + r.tokens_out > 0 {
        parts.push(format!(
            "tokens: {} in, {} out",
            short_count(r.tokens_in),
            short_count(r.tokens_out)
        ));
    }
    parts
}

/// What went wrong in a step, in the words the detail names it with.
const WRONG: [(StepStatus, &str); 2] = [
    (StepStatus::Failed, "failed"),
    (StepStatus::Unknown, "outcome unknown"),
];

/// Each step that failed and each whose outcome is unknown, by number, so
/// none is hidden however many steps scroll (spec §17.1, §20):
/// `step 3 failed · steps 7, 9 outcome unknown`; none if all went well.
fn went_wrong(steps: &[StepInfo]) -> Option<String> {
    let mut parts = Vec::new();
    for (status, what) in WRONG {
        let numbers: Vec<String> = steps
            .iter()
            .filter(|s| s.status == status)
            .map(|s| s.n.to_string())
            .collect();
        match numbers.as_slice() {
            [] => {}
            [one] => parts.push(format!("step {one} {what}")),
            many => parts.push(format!("steps {} {what}", many.join(", "))),
        }
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The line that stands for the `which` steps (`earlier` or `later`) that
/// don't fit, with how many of them went wrong:
/// `… 80 earlier steps · 2 failed · 1 outcome unknown`.
fn cut(steps: &[StepInfo], which: &str, t: &Theme) -> Row {
    let mut parts = vec![match steps.len() {
        1 => format!("… 1 {which} step"),
        n => format!("… {n} {which} steps"),
    }];
    for (status, what) in WRONG {
        match steps.iter().filter(|s| s.status == status).count() {
            0 => {}
            n => parts.push(format!("{n} {what}")),
        }
    }
    let style = if parts.len() > 1 { t.bad } else { t.muted };
    Row::text(0, parts.join(" · "), style)
}

/// The step number column: the largest number and a blank, at least 4
/// cells, so the verbs line up and step 1000 doesn't run into its verb.
pub(super) fn number_width(steps: &[StepInfo]) -> usize {
    let largest = steps.iter().map(|s| s.n).max().unwrap_or_default();
    (largest.to_string().len() + 1).max(4)
}

/// A step: its number in a column `number` wide, what kind of thing it
/// did, and to what.
pub(super) fn step(s: &StepInfo, t: &Theme, number: usize, width: usize) -> Row {
    let summary = s.summary.as_deref().unwrap_or_default();
    let (verb, target, style) = match s.kind {
        StepKind::ToolCall => {
            let (verb, target) = words(s.tool.as_deref().unwrap_or_default(), summary);
            (verb, target, t.text)
        }
        StepKind::ModelCall => ("model".into(), clean(summary).replace('\n', " "), t.muted),
    };
    let (status, status_style) = match s.status {
        StepStatus::Finished => ("", t.muted),
        StepStatus::Started => (" · ● running", t.good),
        StepStatus::Failed => (" · failed", t.bad),
        StepStatus::Unknown => (" · outcome unknown", t.bad),
    };
    let room = width.saturating_sub(number + 9 + wide(status));
    Row::new(
        0,
        vec![
            Span::styled(format!("{:<number$}", s.n), t.muted),
            Span::styled(format!("{:<9}", tail_cut(&verb, 8)), t.muted),
            Span::styled(tail_cut(&target, room), style),
            Span::styled(status, status_style),
        ],
    )
}

#[cfg(test)]
mod tests;
