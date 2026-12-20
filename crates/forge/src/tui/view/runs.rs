//! The Runs screen (spec §10.4, mockup `Runs`): its tabs, the runs by day,
//! and the selected run with its steps beside them, or under them where the
//! terminal is narrow. It always shows its details (spec §17.1): each step,
//! where a run works, its tokens and the log tab. Steps that don't fit
//! scroll under a line that names each one that went wrong. The log tab is
//! drawn by `log`, the automations tab by `automations`.

use super::Theme;
use super::chrome::{hrule, tabs, vrule};
use super::rows::{Row, paint};
use super::text::{clock, day, day_label, short_count, tail_cut, tilde_home, wrap};
use crate::tui::activity::words;
use crate::tui::app::{App, RunsTab};
use forge::columns::wide;
use forge::text::clean;
use forge_proto::{RunDetail, RunStatus, RunSummary, StepInfo, StepKind, StepStatus};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use std::fmt::Write as _;

/// Blank columns left and right of each pane.
pub(super) const MARGIN: u16 = 2;
/// The list's width when the detail stands beside it.
const LIST: u16 = 60;
/// The columns of a run's line: `run #153`, the bot, its status.
const NUMBER: usize = 10;
const BOT: usize = 16;
const STATUS: usize = 15;

pub(super) fn runs(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let (head, panes) = Panes::new(area);
    tab_row(frame, app, t, inside(head));
    match app.runs_tab {
        RunsTab::Log => super::log::log(frame, app, t, inside(panes.body)),
        RunsTab::Runs => panes.draw(
            frame,
            t,
            |width| list_rows(app, t, width),
            |area| detail_rows(app, t, area),
        ),
        RunsTab::Automations => panes.draw(
            frame,
            t,
            |width| super::automations::list_rows(app, t, width),
            |area| super::automations::detail_rows(app, t, area),
        ),
    }
}

/// Where a tab draws its list and the detail of what's selected in it.
struct Panes {
    /// All of the screen, and what's under the tabs.
    area: Rect,
    body: Rect,
    pad: u16,
}

impl Panes {
    /// The screen's `area` as the tabs' row and the panes under it.
    fn new(area: Rect) -> (Rect, Self) {
        let pad = u16::from(area.height >= super::ROOMY);
        let [_, head, body] = Layout::vertical([
            Constraint::Length(pad),
            Constraint::Length(2),
            Constraint::Min(0),
        ])
        .areas(area);
        (head, Self { area, body, pad })
    }

    /// Whether the detail stands beside the list, not under it.
    fn side_by_side(&self) -> bool {
        self.area.width >= 110
    }

    /// Where the list goes, the rule between, and the detail, without its
    /// margins: beside the list, or under it where the terminal is narrow,
    /// the list keeping the rows it `wanted`, up to half.
    fn areas(&self, wanted: impl Fn(u16) -> usize) -> [Rect; 3] {
        let Self { area, body, pad } = *self;
        let [list, rule, detail] = if self.side_by_side() {
            let [list, rule, detail] = Layout::horizontal([
                Constraint::Length(LIST),
                Constraint::Length(1),
                Constraint::Min(0),
            ])
            .areas(area);
            let list = Rect {
                y: body.y,
                height: body.height,
                ..list
            };
            let detail = Rect {
                y: detail.y + pad,
                height: detail.height.saturating_sub(pad),
                ..detail
            };
            [list, rule, detail]
        } else {
            let wanted = u16::try_from(wanted(body.width)).unwrap_or(u16::MAX);
            Layout::vertical([
                Constraint::Length(wanted.min(body.height / 2)),
                Constraint::Length(1),
                Constraint::Min(0),
            ])
            .areas(body)
        };
        [list, rule, inside(detail)]
    }

    /// The list, with its selected line in view, and the detail. `list`
    /// gives its rows and the one selected.
    fn draw(
        &self,
        frame: &mut Frame<'_>,
        t: &Theme,
        list: impl Fn(u16) -> (Vec<Row>, usize),
        detail: impl Fn(Rect) -> Vec<Row>,
    ) {
        let [list_area, rule, detail_area] = self.areas(|width| list(width).0.len());
        if self.side_by_side() {
            vrule(frame, t, rule);
        } else {
            hrule(frame, t, rule);
        }
        let (rows, selected) = list(list_area.width);
        // The line selected and the one under it stay in view; no row
        // goes above while there's room below.
        let height = usize::from(list_area.height);
        let start = (selected + 2)
            .saturating_sub(height)
            .min(rows.len().saturating_sub(height));
        paint(frame, list_area, &rows[start..]);
        paint(frame, detail_area, &detail(detail_area));
    }
}

/// `area` without its side margins.
fn inside(area: Rect) -> Rect {
    Rect {
        x: area.x + MARGIN.min(area.width),
        width: area.width.saturating_sub(MARGIN * 2),
        ..area
    }
}

/// The tabs, the current one underlined, and the log's search beside them.
fn tab_row(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let names = RunsTab::ALL.map(RunsTab::name);
    let at = RunsTab::ALL.iter().position(|tab| *tab == app.runs_tab);
    let (mut spans, (from, width)) = tabs(&names, at.unwrap_or_default(), t);
    if app.runs_tab == RunsTab::Automations && app.automations.list.is_some() {
        spans.push(Span::styled(
            format!("   {} on", app.automations.on()),
            t.muted,
        ));
    }
    if app.runs_tab == RunsTab::Log {
        match (&app.log.typing, app.log.search.as_str()) {
            (Some(typed), _) => {
                spans.push(Span::styled("   find: ", t.muted));
                spans.push(Span::styled(format!("{typed}▍"), t.text));
            }
            (None, "") => {}
            (None, search) => spans.push(Span::styled(format!("   find: {search}"), t.muted)),
        }
    }
    let under = Line::from(vec![
        Span::raw(" ".repeat(from)),
        Span::styled("━".repeat(usize::from(width)), t.accent),
    ]);
    paint(
        frame,
        area,
        &[Row::line(Line::from(spans)), Row::line(under)],
    );
}

/// The list's rows in a pane `width` wide, and the row the selected run
/// starts on.
fn list_rows(app: &App, t: &Theme, width: u16) -> (Vec<Row>, usize) {
    if app.runs.is_empty() {
        let empty = "No runs yet. Ask a bot something in chat (g c).";
        return (vec![Row::text(MARGIN, empty, t.muted)], 0);
    }
    let today = day(jiff::Timestamp::now().as_millisecond());
    let inner = usize::from(width.saturating_sub(MARGIN * 2));
    let mut rows = Vec::new();
    let mut selected = 0;
    let mut shown_day = None;
    for (i, r) in app.runs.iter().enumerate() {
        let on = day(r.created_at_ms);
        if shown_day != Some(on) {
            if !rows.is_empty() {
                rows.push(Row::blank());
            }
            let label = match (on, today) {
                (Some(on), Some(today)) => day_label(on, today),
                _ => String::new(),
            };
            rows.push(Row::text(MARGIN, label, t.muted));
            shown_day = Some(on);
        }
        let picked = i == app.run_cursor;
        if picked {
            selected = rows.len();
        }
        for row in [
            run_line(r, picked, t, inner),
            Row::text(MARGIN, about(r, inner), t.muted),
        ] {
            rows.push(if picked {
                row.fill(1, width.saturating_sub(2), t.selected)
            } else {
                row
            });
        }
    }
    (rows, selected)
}

/// `run #153  qa  ● running  11:10`, the time at the right edge.
fn run_line(r: &RunSummary, selected: bool, t: &Theme, width: usize) -> Row {
    let look = forge::glyphs::run(forge::cards::shown(r.status, r.wait_reason));
    let time = clock(r.created_at_ms);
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
        Span::styled(format!("{:<bot$}", tail_cut(&r.bot, bot - 1)), t.strong),
        Span::styled(format!("{} ", look.glyph), t.tone(look.tone)),
        Span::styled(r.status.to_string(), t.text),
    ];
    let used: usize = spans.iter().map(Span::width).sum();
    if used + 1 + wide(&time) <= width {
        spans.push(Span::raw(" ".repeat(width - used - wide(&time))));
        spans.push(Span::styled(time, t.muted));
    }
    Row::new(MARGIN, spans)
}

/// A run's second line: where it came from and what holds it up.
fn about(r: &RunSummary, width: usize) -> String {
    let mut parts = vec![format!("from {}", place(&r.channel))];
    parts.extend(r.project.clone());
    if let Some(why) = r.wait_reason {
        parts.push(format!("waits: {why}"));
    }
    if r.tainted {
        parts.push("! tainted".into());
    }
    if let Some(error) = &r.error {
        parts.push(clean(error).replace('\n', " "));
    }
    let indent = " ".repeat(NUMBER);
    format!(
        "{indent}{}",
        tail_cut(&parts.join(" · "), width.saturating_sub(NUMBER))
    )
}

fn place(channel: &str) -> String {
    match channel.strip_prefix('@') {
        Some(bot) => format!("{bot} chat"),
        None => format!("#{channel}"),
    }
}

/// The selected run: what became of it, who and when, its steps, and what
/// you can do with it.
fn detail_rows(app: &App, t: &Theme, area: Rect) -> Vec<Row> {
    Detail::of(app, t, area).map_or_else(Vec::new, |d| d.rows(t, app.steps_from))
}

/// Which of the selected run's steps the Runs tab shows in a screen body
/// `area`, as it's laid out now; none on another tab, or with no run.
pub(super) fn window(app: &App, area: Rect) -> Option<Window> {
    if app.runs_tab != RunsTab::Runs {
        return None;
    }
    let t = Theme::plain();
    let (_, panes) = Panes::new(area);
    let [_, _, detail] = panes.areas(|width| list_rows(app, &t, width).0.len());
    Detail::of(app, &t, detail).map(|d| d.window(app.steps_from))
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
    /// The selected run's detail in `area`, if a run is selected.
    fn of(app: &'a App, t: &Theme, area: Rect) -> Option<Self> {
        let r = app.selected_run()?;
        let width = usize::from(area.width).max(10);
        let detail = app.detail.as_ref().filter(|d| d.run.number == r.number);
        // The loaded run is the newer word on its status.
        let r = detail.map_or(r, |d| &d.run);
        let mut top = vec![Row::text(
            0,
            format!("run #{} {}", r.number, became(r.status)),
            t.strong,
        )];
        let said = |top: &mut Vec<Row>, text: &str, style| {
            top.extend(
                wrap(text, width)
                    .into_iter()
                    .map(|l| Row::text(0, l, style)),
            );
        };
        said(&mut top, &who(r), t.muted);
        said(&mut top, &spent(r, detail), t.muted);
        if let Some(error) = &r.error {
            said(&mut top, &clean(error), t.bad);
        }
        if r.tainted {
            said(&mut top, &tainted(r), t.accent);
        }
        top.push(Row::blank());
        let steps = detail.map_or(&[][..], |d| &d.steps);
        match detail {
            None => said(&mut top, "loading its steps…", t.muted),
            Some(_) if steps.is_empty() => said(&mut top, "no steps yet", t.muted),
            Some(_) => {
                said(&mut top, &heading(steps.len()), t.muted);
                if let Some(wrong) = went_wrong(steps) {
                    said(&mut top, &wrong, t.bad);
                }
            }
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
        Some(Self {
            top,
            steps,
            bottom,
            width,
            height: usize::from(area.height),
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
        let mut rows = self.top;
        if from > 0 {
            rows.push(cut(&self.steps[..from], "earlier", t));
        }
        let width = self.width;
        rows.extend(self.steps[from..to].iter().map(|s| step(s, t, width)));
        if to < self.steps.len() {
            rows.push(cut(&self.steps[to..], "later", t));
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
}

impl Window {
    /// `len` steps in `room` rows from step index `at`, or the newest at
    /// the bottom. Each side that's cut takes a row for its line; one step
    /// shows however little room there is.
    fn new(len: usize, room: usize, at: Option<usize>) -> Self {
        let last = if len <= room {
            0
        } else {
            len - room.saturating_sub(1).clamp(1, len)
        };
        let from = at.map_or(last, |at| at.min(last));
        let to = if from == last {
            len
        } else {
            let lines = if from == 0 { 1 } else { 2 };
            (from + room.saturating_sub(lines).max(1)).min(len)
        };
        Self { from, to, last }
    }

    /// Whether every step shows.
    pub(super) fn fits(&self) -> bool {
        self.last == 0
    }

    /// The first step shown a page on (`down`) or back: the steps shown
    /// but one, so one carries over. `None` is the newest at the bottom,
    /// which then follows new steps.
    pub(super) fn paged(&self, down: bool) -> Option<usize> {
        if self.fits() {
            return None;
        }
        let page = (self.to - self.from).saturating_sub(1).max(1);
        if down {
            Some(self.from + page).filter(|from| *from < self.last)
        } else {
            Some(self.from.saturating_sub(page))
        }
    }
}

/// What tainted a run (spec §16.1), and what that means for it.
fn tainted(r: &RunSummary) -> String {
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

/// What became of a run, after `run #N`.
fn became(status: RunStatus) -> &'static str {
    match status {
        RunStatus::Proposed => "is proposed",
        RunStatus::Queued => "is queued",
        RunStatus::Running => "is running",
        RunStatus::Waiting => "is waiting",
        RunStatus::Completed => "completed",
        RunStatus::Failed => "failed",
        RunStatus::Cancelled => "was cancelled",
        RunStatus::Rejected => "was rejected",
        RunStatus::Suspended => "is suspended",
        RunStatus::Interrupted => "was interrupted",
    }
}

/// `developer · started 23:12 from developer chat · stopped 23:41`.
fn who(r: &RunSummary) -> String {
    let mut line = format!(
        "{} · started {} from {}",
        clean(&r.bot),
        clock(r.created_at_ms),
        place(&r.channel)
    );
    let ended = match r.status {
        RunStatus::Completed => Some("finished"),
        RunStatus::Failed
        | RunStatus::Cancelled
        | RunStatus::Rejected
        | RunStatus::Suspended
        | RunStatus::Interrupted => Some("stopped"),
        RunStatus::Waiting => Some("waiting since"),
        RunStatus::Proposed | RunStatus::Queued | RunStatus::Running => None,
    };
    if let Some(ended) = ended {
        let _ = write!(line, " · {ended} {}", clock(r.updated_at_ms));
    }
    if let Some(why) = r.wait_reason {
        let _ = write!(line, " for: {why}");
    }
    line
}

/// Where the run works and what it has used.
fn spent(r: &RunSummary, detail: Option<&RunDetail>) -> String {
    let mut parts = Vec::new();
    if let Some(folder) = detail.and_then(|d| d.workspace.as_deref()) {
        parts.push(format!("in {}", tilde_home(folder)));
    }
    parts.push(format!(
        "tokens: {} in, {} out",
        short_count(r.tokens_in),
        short_count(r.tokens_out)
    ));
    parts.join(" · ")
}

/// What went wrong in a step, in the words the detail names it with.
const WRONG: [(StepStatus, &str); 2] = [
    (StepStatus::Failed, "failed"),
    (StepStatus::Unknown, "outcome unknown"),
];

/// Over the steps: `107 steps, saved as they ran`.
fn heading(n: usize) -> String {
    match n {
        1 => "1 step, saved as it ran".into(),
        n => format!("{n} steps, saved as they ran"),
    }
}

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

/// A step: its number, what kind of thing it did, and to what.
fn step(s: &StepInfo, t: &Theme, width: usize) -> Row {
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
    let room = width.saturating_sub(4 + 9 + wide(status));
    Row::new(
        0,
        vec![
            Span::styled(format!("{:<4}", s.n), t.muted),
            Span::styled(format!("{:<9}", tail_cut(&verb, 8)), t.muted),
            Span::styled(tail_cut(&target, room), style),
            Span::styled(status, status_style),
        ],
    )
}

#[cfg(test)]
mod tests;
