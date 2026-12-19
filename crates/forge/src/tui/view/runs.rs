//! The Runs screen (spec §10.4, mockup `Runs`): its tabs, the runs by day,
//! and the selected run with its steps beside them, or under them where the
//! terminal is narrow. With the screen's details off (spec §17.1) a run's
//! steps fold into one line that names what went wrong, and the log tab
//! isn't offered. The log tab is drawn by `log`.

use super::Theme;
use super::chrome::{hrule, tabs, vrule};
use super::rows::{Row, paint};
use super::text::{clock, day, day_label, short_count, tail_cut, tilde_home, wrap};
use crate::tui::activity::words;
use crate::tui::app::{App, RunsTab, Screen};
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
    let pad = u16::from(area.height >= super::ROOMY);
    let [_, head, body] = Layout::vertical([
        Constraint::Length(pad),
        Constraint::Length(2),
        Constraint::Min(0),
    ])
    .areas(area);
    tab_row(frame, app, t, inside(head));
    let panes = Panes { area, body, pad };
    match app.runs_tab {
        RunsTab::Log => super::log::log(frame, app, t, inside(body)),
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
    /// The list, with its selected line in view, and beside it the detail,
    /// or under it where the terminal is narrow. `list` gives its rows and
    /// the one selected.
    fn draw(
        &self,
        frame: &mut Frame<'_>,
        t: &Theme,
        list: impl Fn(u16) -> (Vec<Row>, usize),
        detail: impl Fn(Rect) -> Vec<Row>,
    ) {
        let Self { area, body, pad } = *self;
        let (list_area, detail_area) = if area.width >= 110 {
            let [list, rule, detail] = Layout::horizontal([
                Constraint::Length(LIST),
                Constraint::Length(1),
                Constraint::Min(0),
            ])
            .areas(area);
            vrule(frame, t, rule);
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
            (list, detail)
        } else {
            // The list keeps what it needs, up to half; the rest goes below.
            let wanted = u16::try_from(list(body.width).0.len()).unwrap_or(u16::MAX);
            let [list, rule, detail] = Layout::vertical([
                Constraint::Length(wanted.min(body.height / 2)),
                Constraint::Length(1),
                Constraint::Min(0),
            ])
            .areas(body);
            hrule(frame, t, rule);
            (list, detail)
        };
        let (rows, selected) = list(list_area.width);
        // The line selected and the one under it stay in view; no row
        // goes above while there's room below.
        let height = usize::from(list_area.height);
        let start = (selected + 2)
            .saturating_sub(height)
            .min(rows.len().saturating_sub(height));
        paint(frame, list_area, &rows[start..]);
        let detail_area = inside(detail_area);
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
    let shown = app.runs_tabs();
    let names: Vec<&str> = shown.iter().map(|tab| tab.name()).collect();
    let at = shown.iter().position(|tab| *tab == app.runs_tab);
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
    let Some(r) = app.selected_run() else {
        return Vec::new();
    };
    let width = usize::from(area.width).max(10);
    let detail = app.detail.as_ref().filter(|d| d.run.number == r.number);
    // The loaded run is the newer word on its status.
    let r = detail.map_or(r, |d| &d.run);
    // With details off, the steps fold, and so do where the run works,
    // its tokens and why a taint matters; what went wrong is still named.
    let details = app.details.shows(Screen::Runs);
    let mut rows = vec![Row::text(
        0,
        format!("run #{} {}", r.number, became(r.status)),
        t.strong,
    )];
    for line in wrap(&who(r), width) {
        rows.push(Row::text(0, line, t.muted));
    }
    if details {
        for line in wrap(&spent(r, detail), width) {
            rows.push(Row::text(0, line, t.muted));
        }
    }
    if let Some(error) = &r.error {
        for line in wrap(&clean(error), width) {
            rows.push(Row::text(0, line, t.bad));
        }
    }
    if r.tainted {
        let said = if details {
            tainted(r)
        } else {
            "! tainted".into()
        };
        for line in wrap(&said, width) {
            rows.push(Row::text(0, line, t.accent));
        }
    }
    rows.push(Row::blank());
    match detail {
        None => rows.push(Row::text(0, "loading its steps…", t.muted)),
        Some(d) if d.steps.is_empty() => rows.push(Row::text(0, "no steps yet", t.muted)),
        Some(d) if !details => {
            let style = if d.steps.iter().any(went_wrong) {
                t.bad
            } else {
                t.muted
            };
            for line in wrap(&folded(&d.steps), width) {
                rows.push(Row::text(0, line, style));
            }
        }
        Some(d) => {
            rows.push(Row::text(0, "steps, saved as they ran", t.muted));
            // The newest steps, if they don't all fit.
            let hint = if r.status == RunStatus::Interrupted {
                2
            } else {
                0
            };
            let room = usize::from(area.height)
                .saturating_sub(rows.len() + hint)
                .max(1);
            let hidden = d.steps.len().saturating_sub(room.saturating_sub(1));
            if hidden > 0 && d.steps.len() > room {
                rows.push(earlier(&d.steps[..hidden], t));
                rows.extend(d.steps[hidden..].iter().map(|s| step(s, t, width)));
            } else {
                rows.extend(d.steps.iter().map(|s| step(s, t, width)));
            }
        }
    }
    // What an interrupted run's keys do isn't in the footer's two words;
    // a working run's `^c stop` is, so it isn't said twice.
    let keys: &[(&str, &str)] = match r.status {
        RunStatus::Interrupted => &[
            ("r", " resume from the last saved step · "),
            ("d", " discard"),
        ],
        _ => &[],
    };
    if !keys.is_empty() {
        rows.push(Row::blank());
        let spans = keys
            .iter()
            .flat_map(|(key, what)| [Span::styled(*key, t.strong), Span::styled(*what, t.muted)]);
        rows.push(Row::new(0, spans.collect()));
    }
    rows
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

/// Whether a step failed or its outcome is unknown: what a fold names.
fn went_wrong(s: &StepInfo) -> bool {
    matches!(s.status, StepStatus::Failed | StepStatus::Unknown)
}

/// The steps with details off, in one line: how many, then each that
/// failed and each whose outcome is unknown, by number, since a fold never
/// hides what went wrong (spec §17.1):
/// `12 steps · step 3 failed · steps 7, 9 outcome unknown · v shows them`.
fn folded(steps: &[StepInfo]) -> String {
    let mut parts = vec![match steps.len() {
        1 => "1 step".to_string(),
        n => format!("{n} steps"),
    }];
    for (status, what) in [
        (StepStatus::Failed, "failed"),
        (StepStatus::Unknown, "outcome unknown"),
    ] {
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
    parts.push("v shows them".into());
    parts.join(" · ")
}

/// The line that stands for the steps that don't fit. It still says how many
/// of them have an unknown outcome: every unknown outcome is shown (spec §20).
fn earlier(steps: &[StepInfo], t: &Theme) -> Row {
    let n = steps.len();
    match steps
        .iter()
        .filter(|s| s.status == StepStatus::Unknown)
        .count()
    {
        0 => Row::text(0, format!("… {n} earlier steps"), t.muted),
        unknown => Row::text(
            0,
            format!("… {n} earlier steps · {unknown} with outcome unknown"),
            t.bad,
        ),
    }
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
