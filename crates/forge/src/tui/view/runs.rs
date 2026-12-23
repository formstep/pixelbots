//! The Runs screen (spec §10.4, mockup `Runs`): its tabs, the runs by day,
//! and the selected run with its steps beside them, or under them where the
//! terminal is narrow. It always shows its details (spec §17.1): each step,
//! where a run works, its tokens and the log tab. Steps that don't fit
//! scroll under a line that names each one that went wrong. The log tab is
//! drawn by `log`, the automations tab by `automations`.

use super::chrome::{Grip, TAB_GAP, edge, hrule, note_tabs, tabs};
use super::rows::{Row, paint, paint_targets};
use super::text::{clock, day, day_label, short_count, tail_cut, tilde_home, wrap};
use super::{BESIDE, MARGIN, PICKED, Theme, inside, list_and_detail};
use crate::tui::activity::words;
use crate::tui::app::{App, RunsTab};
use crate::tui::spots::{List, Listed, Pane, Target};
use crate::tui::wheel;
use forge::columns::wide;
use forge::text::clean;
use forge_proto::{RunDetail, RunStatus, RunSummary, StepInfo, StepKind, StepStatus};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use std::fmt::Write as _;
use std::ops::Range;

/// The list's width when the detail stands beside it.
const LIST: u16 = 60;
/// The columns of a run's line: `run #153`, the bot, its status.
const NUMBER: usize = 10;
const BOT: usize = 16;
const STATUS: usize = 15;

pub(super) fn runs(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let (head, panes) = Panes::new(app, area);
    tab_row(frame, app, t, inside(head));
    match app.runs_tab {
        RunsTab::Log => super::log::log(frame, app, t, panes.body),
        RunsTab::Runs => panes.for_steps().draw(
            frame,
            app,
            t,
            List::Runs,
            |t, width| listing(app, t, width),
            |area| detail_rows(app, t, area, panes.pad),
        ),
        RunsTab::Automations => panes.draw(
            frame,
            app,
            t,
            List::Automations,
            |t, width| super::automations::listing(app, t, width),
            |area| super::automations::detail_rows(app, t, area),
        ),
    }
}

/// A tab's list, as its pane draws it.
pub(super) struct Listing {
    /// What stands above the list and doesn't scroll with it.
    pub held: Vec<Row>,
    /// The list, which scrolls.
    pub rows: Vec<Row>,
    /// The rows of the picked line in it, to keep in view.
    pub picked: Range<usize>,
    /// How many of the list's rows the pane makes room for under what's
    /// held, though that's more than the tab gives it otherwise.
    pub needs: usize,
    /// What the pane ends in where the picked line alone is taller than it;
    /// none if that needs no saying.
    pub cut: Option<Row>,
}

impl Listing {
    /// `rows` with none to pick, all of them needed.
    pub fn unpicked(held: Vec<Row>, rows: Vec<Row>) -> Self {
        let needs = rows.len();
        Self {
            held,
            rows,
            picked: 0..0,
            needs,
            cut: None,
        }
    }

    /// The rows above the list: what's held, and a blank one after it.
    fn above(&self) -> usize {
        let gap = !self.held.is_empty() && !self.rows.is_empty();
        self.held.len() + usize::from(gap)
    }

    /// What's held, in a pane `height` tall: the picked line keeps its
    /// rows, so that the keys never act on one you can't see, and `…` says
    /// where the rest is cut.
    fn held_in(&self, height: usize, t: &Theme) -> Vec<Row> {
        let room = height.saturating_sub(self.picked.len());
        let mut held = self.held.clone();
        if held.len() > room {
            held.truncate(room.saturating_sub(1));
            held.extend((room > 0).then(|| Row::text(MARGIN, "…", t.muted)));
        }
        held.resize(self.above().min(room), Row::blank());
        held
    }

    /// The rows to keep in view in `room` rows: the picked line's, with
    /// the one under a line of one row, and the heading or the line above
    /// it if that still fits.
    fn keep(&self, room: usize) -> Range<usize> {
        let Range { start, end } = self.picked;
        let end = end.max(start + 2);
        start.saturating_sub(usize::from(room > end - start))..end
    }

    /// The list from row `start` on, in `room` rows.
    fn rows_in(&self, start: usize, room: usize) -> Vec<Row> {
        let mut rows = self.rows[start..].to_vec();
        // In a single row the line itself says more than that it's cut.
        if let Some(cut) = self.cut.as_ref()
            && (2..self.picked.len()).contains(&room)
        {
            rows.truncate(room - 1);
            rows.push(cut.clone());
        }
        rows
    }
}

/// Where a tab draws its list and the detail of what's selected in it.
#[derive(Clone, Copy)]
struct Panes {
    /// All of the screen, and what's under the tabs.
    area: Rect,
    body: Rect,
    pad: u16,
    /// The most rows the list keeps when the detail is under it.
    most: u16,
}

impl Panes {
    /// The screen's `area` as the tabs' row and the panes under it, the
    /// list keeping up to half of them when the detail is under it.
    fn new(app: &App, area: Rect) -> (Rect, Self) {
        let pad = u16::from(super::roomy(app, area));
        let [_, head, body] = Layout::vertical([
            Constraint::Length(pad),
            Constraint::Length(2 + pad),
            Constraint::Min(0),
        ])
        .areas(area);
        let most = body.height / 2;
        (
            head,
            Self {
                area,
                body,
                pad,
                most,
            },
        )
    }

    /// The panes for a run and its steps: on a short terminal the list
    /// keeps up to a third, so a step and its cut line still fit under
    /// many runs and a taint line.
    fn for_steps(self) -> Self {
        let most = if self.pad > 0 {
            self.most
        } else {
            self.body.height / 3
        };
        Self { most, ..self }
    }

    /// Whether the detail stands beside the list, not under it.
    fn side_by_side(&self) -> bool {
        self.area.width >= BESIDE
    }

    /// Where the list goes, the rule between, and the detail, without its
    /// margins: beside the list, or under it where the terminal is narrow,
    /// the `list` keeping the rows it has, up to `most` or to what it
    /// needs, and always leaving the rule its row.
    fn areas(&self, list: impl Fn(u16) -> Listing) -> [Rect; 3] {
        let Self {
            area,
            body,
            pad,
            most,
        } = *self;
        let [list, rule, detail] = if self.side_by_side() {
            list_and_detail(area, body, pad, LIST)
        } else {
            let list = list(body.width);
            let rows = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
            let needs = rows(list.above() + list.needs);
            let most = most.max(needs).min(body.height.saturating_sub(1));
            Layout::vertical([
                Constraint::Length(rows(list.above() + list.rows.len()).min(most)),
                Constraint::Length(1),
                Constraint::Min(0),
            ])
            .areas(body)
        };
        [list, rule, inside(detail)]
    }

    /// The list, with its picked line in view under what's held above it,
    /// and the detail.
    fn draw(
        &self,
        frame: &mut Frame<'_>,
        app: &App,
        t: &Theme,
        kind: List,
        list: impl Fn(&Theme, u16) -> Listing,
        detail: impl Fn(Rect) -> Vec<Row>,
    ) {
        let [list_area, rule, detail_area] = self.areas(|width| list(t, width));
        let list = list(t, list_area.width);
        let height = usize::from(list_area.height);
        let mut rows = list.held_in(height, t);
        let room = height.saturating_sub(rows.len());
        let keep = list.keep(room);
        let start = app.spots.top(kind, keep, list.rows.len(), room);
        rows.extend(list.rows_in(start, room));
        paint_targets(frame, &app.spots, list_area, &rows);
        if self.side_by_side() {
            edge(frame, t, rule, Grip::Free);
        } else {
            hrule(frame, t, rule);
        }
        paint_targets(frame, &app.spots, detail_area, &detail(detail_area));
        app.spots.pane(list_area, Pane::List);
        app.spots.pane(detail_area, Pane::Text);
    }
}

/// The tabs, the current one underlined, and the log's search beside them.
fn tab_row(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let names = RunsTab::ALL.map(RunsTab::name);
    let at = RunsTab::ALL.iter().position(|tab| *tab == app.runs_tab);
    let (mut spans, (from, width)) = tabs(&names, at.unwrap_or_default(), t);
    let spots = RunsTab::ALL.map(|tab| (tab.name(), Listed::RunsTab(tab).into()));
    note_tabs(app, area, 0, TAB_GAP, spots);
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

/// The runs by day, in a pane `width` wide.
fn listing(app: &App, t: &Theme, width: u16) -> Listing {
    if app.runs.is_empty() {
        let empty = "No runs yet. Ask a bot something in the chat.";
        return Listing {
            needs: 0,
            ..Listing::unpicked(Vec::new(), vec![Row::text(MARGIN, empty, t.muted)])
        };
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
        let mut line = run_line(r, picked, t, inner);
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
        held: Vec::new(),
        rows,
        picked: selected..selected + 2,
        // The steps need the room more: the list never grows for a run.
        needs: 0,
        cut: None,
    }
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
        Span::styled(
            format!("{:<bot$}", tail_cut(&clean(&r.bot), bot - 1)),
            t.strong,
        ),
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
    parts.extend(r.project.as_deref().map(clean));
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
        Some(bot) => format!("{} chat", clean(bot)),
        None => format!("#{}", clean(channel)),
    }
}

/// The selected run: what became of it, who and when, its steps, and what
/// you can do with it.
fn detail_rows(app: &App, t: &Theme, area: Rect, pad: u16) -> Vec<Row> {
    Detail::of(app, t, area, pad).map_or_else(Vec::new, |d| d.rows(t, app.steps_from))
}

/// Which of the selected run's steps the Runs tab shows in a screen body
/// `area`, as it's laid out now; none on another tab, or with no run.
pub(super) fn window(app: &App, area: Rect) -> Option<Window> {
    if app.runs_tab != RunsTab::Runs {
        return None;
    }
    let t = Theme::plain();
    let (_, panes) = Panes::new(app, area);
    let panes = panes.for_steps();
    let [_, _, detail] = panes.areas(|width| listing(app, &t, width));
    Detail::of(app, &t, detail, panes.pad).map(|d| d.window(app.steps_from))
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
    /// The selected run's detail in `area`, if a run is selected, with
    /// `pad` blank rows between the run's facts and its steps: none on a
    /// short terminal, where words come before space.
    fn of(app: &'a App, t: &Theme, area: Rect, pad: u16) -> Option<Self> {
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
        if let Some(spent) = spent(r, detail) {
            said(&mut top, &spent, t.muted);
        }
        if let Some(error) = &r.error {
            said(&mut top, &clean(error), t.bad);
        }
        if r.tainted {
            said(&mut top, &tainted(r), t.accent);
        }
        top.extend((0..pad).map(|_| Row::blank()));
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

/// Where the run works and what it has used, once it has used any.
fn spent(r: &RunSummary, detail: Option<&RunDetail>) -> Option<String> {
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
    (!parts.is_empty()).then(|| parts.join(" · "))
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

/// The step number column: the largest number and a blank, at least 4
/// cells, so the verbs line up and step 1000 doesn't run into its verb.
fn number_width(steps: &[StepInfo]) -> usize {
    let largest = steps.iter().map(|s| s.n).max().unwrap_or_default();
    (largest.to_string().len() + 1).max(4)
}

/// A step: its number in a column `number` wide, what kind of thing it
/// did, and to what.
fn step(s: &StepInfo, t: &Theme, number: usize, width: usize) -> Row {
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
