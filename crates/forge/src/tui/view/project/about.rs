//! What a project is about, over the whole width (spec §17.2): its folder,
//! that it's the main one if it is, its bots, its routines and what its runs used first, so that long instructions
//! never push them away, and under them the instructions its bots work by.
//! It's read on row by row.

use super::super::chat::MEASURE;
use super::super::reading::{Reading, Whole};
use super::super::rows::{Row, paint_targets};
use super::super::text::{short_count, wrap, wrap_styled};
use super::super::words::Words;
use super::super::{Theme, airy, avatar, inside};
use crate::tui::app::App;
use crate::tui::spots::Pane;
use forge::columns::wide;
use forge::routines::{RESUME, none_start, starts};
use forge::text::{clean, one_line, tilde_home};
use forge::when::near;
use forge_proto::{ProjectInfo, RoutineAction, RoutineInfo, RoutineSwitch, UsageSummary};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// The columns of a fact's name, `folder`, with the blank ones after it.
const NAME: u16 = 9;
/// The blank columns between two bots.
const BETWEEN: usize = 3;
/// How much further in a routine's rows after its first start.
const SET_IN: usize = 2;

pub(in crate::tui::view) fn about(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let pad = usize::from(airy(app, area));
    let text = inside(area);
    let mut rows = vec![Row::blank(); pad];
    let height = usize::from(area.height).saturating_sub(rows.len());
    let size = (usize::from(text.width), height);
    rows.extend(whole(app, t, text.width).rows(app.pages.about_from, size, t));
    app.spots.pane(area, Pane::Text);
    paint_targets(frame, &app.spots, text, &rows);
}

/// Which of its rows show in `area`.
pub(in crate::tui::view) fn reading(app: &App, area: Rect) -> Reading {
    let taken = u16::from(airy(app, area));
    let height = usize::from(area.height.saturating_sub(taken));
    let t = Theme::shown(app.settings.colored());
    whole(app, &t, inside(area).width).reading(height, app.pages.about_from)
}

/// All of it, in rows `width` columns wide.
fn whole(app: &App, t: &Theme, width: u16) -> Whole {
    let Some(project) = app.projects.named(&app.current) else {
        let says = super::cut_off(app).unwrap_or_else(|| "loading…".into());
        let lines = wrap(&says, usize::from(width).max(1)).into_iter();
        let rows = lines.map(|line| Row::text(0, line, t.muted));
        return Whole::new(rows.collect(), Vec::new());
    };
    let mut rows = folder(project, t, width);
    if project.main {
        let says = "work that names no project comes here";
        rows.extend(wrapped("main", says, t.text, t, width));
    }
    rows.extend(bots(app, project, t, width));
    rows.extend(routines(app, t, width));
    rows.extend(used(app, t, width));
    rows.push(Row::blank());
    let text = clean(project.about.trim());
    if text.is_empty() {
        rows.push(Row::text(0, "nothing written yet", t.muted));
    } else {
        let words = Words {
            text: &text,
            links: app.links(&text),
            you: Vec::new(),
            t,
            width: usize::from(width.min(MEASURE)),
        };
        rows.extend(words.page().into_iter().map(|mut row| {
            for span in &mut row.line.spans {
                span.style.fg = t.muted.fg;
            }
            row
        }));
    }
    Whole::new(rows, Vec::new())
}

/// Where its bots work on this Mac, or how to say where that is.
fn folder(project: &ProjectInfo, t: &Theme, width: u16) -> Vec<Row> {
    let (says, style) = match (&project.path, &project.folder) {
        (Some(path), _) => (tilde_home(path), t.text),
        (None, Some(folder)) => {
            let link = format!("`forge folder link {folder} <path>` links it");
            (format!("{folder} isn't linked here: {link}"), t.accent)
        }
        (None, None) => ("none: its bots work without files".into(), t.muted),
    };
    wrapped("folder", &one_line(&says), style, t, width)
}

/// The bots that read its chat, who leads first, each name whole.
fn bots(app: &App, project: &ProjectInfo, t: &Theme, width: u16) -> Vec<Row> {
    let lead = app.lead();
    let others = project.bots.iter().map(String::as_str);
    let others = others.filter(|bot| Some(*bot) != lead);
    let room = usize::from(width.saturating_sub(NAME));
    let mut lines = vec![Vec::new()];
    let mut used = 0;
    for bot in lead.into_iter().chain(others) {
        let its = [
            avatar::still(app, t, bot),
            Span::styled(format!(" {}", clean(bot)), t.text),
        ];
        let taken: usize = its.iter().map(Span::width).sum();
        if used > 0 && used + BETWEEN + taken > room {
            lines.push(Vec::new());
            used = 0;
        }
        let line = lines.last_mut().expect("there is always a line");
        if used > 0 {
            line.push(Span::raw(" ".repeat(BETWEEN)));
            used += BETWEEN;
        }
        line.extend(its);
        used += taken;
    }
    if used == 0 {
        lines = vec![vec![Span::styled("none yet", t.muted)]];
    }
    named("bots", lines, t)
}

/// Its routines, one after another: when each starts next, or what starts
/// it, and whom. Over them stands why none does, if none does.
fn routines(app: &App, t: &Theme, width: u16) -> Vec<Row> {
    let tab = &app.routines;
    let Some(list) = &tab.list else {
        let why = tab.unlisted().filter(|_| app.is_connected());
        // The chat has it as a notice, after the name every notice has.
        let why = why.map(|why| why.strip_prefix("forge: ").unwrap_or(why));
        return why.map_or_else(Vec::new, |why| unread("routines", why, t, width));
    };
    let its = app.routines_of_project();
    if its.is_empty() {
        return Vec::new();
    }
    let room = usize::from(width.saturating_sub(NAME)).max(1);
    let mut lines = Vec::new();
    if let Some(why) = none_start(list, RESUME) {
        let says = format!("None starts anything here: {}.", clean(&why));
        let says = wrap(&says, room).into_iter();
        lines.extend(says.map(|line| vec![Span::styled(line, t.accent)]));
    }
    for routine in its {
        lines.extend(facts(&routine_facts(app, routine, t), t, room));
    }
    named("routines", lines, t)
}

/// `nightly-e2e`, `next mon 09:00`, `starts qa`; of one that's off, only
/// that it is.
fn routine_facts(app: &App, routine: &RoutineInfo, t: &Theme) -> Vec<(String, Style)> {
    let name = (one_line(&routine.name), t.text);
    let state = app.routines.switch_word(routine);
    let when = match routine.switch {
        RoutineSwitch::Off => return vec![name, (state.into(), t.muted)],
        RoutineSwitch::Tripped => return vec![name, (state.into(), t.bad)],
        RoutineSwitch::On if app.routines.paused() => (state.into(), t.muted),
        RoutineSwitch::On => {
            let next = routine.next_ms.map(|at| near(at, app.now_ms));
            let when = next.map(|at| format!("next {at}"));
            (when.unwrap_or_else(|| one_line(&routine.when)), t.text)
        }
    };
    let starts = match &routine.action {
        RoutineAction::Bot { bot } => clean(bot),
        RoutineAction::Workflow { .. } => starts(routine),
    };
    vec![name, when, (format!("starts {starts}"), t.text)]
}

/// `facts` with ` · ` between them, in rows `room` wide: broken after a `·`,
/// in a fact only where it's too long for a row by itself, and set in after
/// the first row so that the next routine's name stands out.
fn facts(facts: &[(String, Style)], t: &Theme, room: usize) -> Vec<Vec<Span<'static>>> {
    let under = room.saturating_sub(SET_IN).max(1);
    let mut lines: Vec<Line<'static>> = Vec::new();
    for (at, (fact, style)) in facts.iter().enumerate() {
        let dot = if at + 1 < facts.len() { " ·" } else { "" };
        let its = wide(fact) + wide(dot);
        let whole = [
            Span::styled(fact.clone(), *style),
            Span::styled(dot, t.text),
        ];
        let row = if lines.len() == 1 { room } else { under };
        let goes_on = |line: &&mut Line<'_>| line.width() + 1 + its <= row;
        if let Some(line) = lines.last_mut().filter(goes_on) {
            line.push_span(" ");
            line.extend(whole);
        } else if its <= if lines.is_empty() { room } else { under } {
            lines.push(Line::from(whole.to_vec()));
        } else {
            lines.extend(wrap_styled(&[(fact, *style), (dot, t.text)], under));
        }
    }
    let set_in = |(at, line): (usize, Line<'static>)| {
        let blank = (at > 0).then(|| Span::raw(" ".repeat(SET_IN)));
        blank.into_iter().chain(line.spans).collect()
    };
    lines.into_iter().enumerate().map(set_in).collect()
}

/// What its runs used today and this week.
fn used(app: &App, t: &Theme, width: u16) -> Vec<Row> {
    let (says, style) = match app.use_of_project() {
        Some(Ok(used)) => (tokens(used), t.text),
        // The footer says that Forge is off.
        _ if !app.is_connected() => return Vec::new(),
        Some(Err(why)) => return unread("used", why, t, width),
        None => ("loading…".into(), t.muted),
    };
    wrapped("used", &says, style, t, width)
}

/// `84k tokens today · 410k this week`, with no `0` in it.
fn tokens(used: &UsageSummary) -> String {
    let today = used.today.tokens;
    let week: u64 = used.week.iter().map(|day| day.used.tokens).sum();
    match (today, week) {
        (0, 0) => "nothing this week".into(),
        (0, week) => format!("nothing today · {} tokens this week", short_count(week)),
        (today, week) => {
            let (today, week) = (short_count(today), short_count(week));
            format!("{today} tokens today · {week} this week")
        }
    }
}

/// Why what stands beside `name` can't be read.
fn unread(name: &str, why: &str, t: &Theme, width: u16) -> Vec<Row> {
    let says = format!("× can't be read: {}", one_line(why));
    wrapped(name, &says, t.bad, t, width)
}

/// `says` beside `name`, wrapped under itself.
fn wrapped(name: &str, says: &str, style: Style, t: &Theme, width: u16) -> Vec<Row> {
    let room = usize::from(width.saturating_sub(NAME)).max(1);
    let lines = wrap(says, room).into_iter();
    let lines = lines.map(|line| vec![Span::styled(line, style)]);
    named(name, lines.collect(), t)
}

/// `lines` with `name` before the first, and those after it under its words.
fn named(name: &str, lines: Vec<Vec<Span<'static>>>, t: &Theme) -> Vec<Row> {
    let columns = usize::from(NAME);
    let lines = lines.into_iter().enumerate().map(|(at, spans)| {
        let name = if at == 0 { name } else { "" };
        let mut all = vec![Span::styled(format!("{name:<columns$}"), t.muted)];
        all.extend(spans);
        Row::new(0, all)
    });
    lines.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Modifier;

    #[test]
    fn the_whole_about_keeps_layout_and_weight_but_no_markup_colors() {
        let mut app = crate::tui::keys::project::tests::on_board();
        let source = "# **Why**\n*Two words* and [a guide](https://example.com).\n- [ ] item\n\n```rs\nlet n = 2;\n```";
        for project in &mut app.projects.list {
            project.about = source.into();
        }
        for t in [Theme::color(), Theme::plain()] {
            let rows = whole(&app, &t, 80).rows(0, (80, 100), &t);
            let from = rows
                .iter()
                .position(|row| row.line.to_string() == "Why")
                .unwrap();
            let words = &rows[from..];
            let shown = words
                .iter()
                .map(|row| row.line.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                shown.contains("───") && shown.contains("• [ ] item"),
                "{shown}"
            );
            assert!(
                shown.contains("let n = 2;") && !shown.contains("```"),
                "{shown}"
            );
            let spans: Vec<_> = words
                .iter()
                .flat_map(|row| &row.line.spans)
                .filter(|s| !s.content.trim().is_empty())
                .collect();
            assert!(spans.iter().all(|s| s.style.fg == t.muted.fg), "{spans:?}");
            assert!(
                spans
                    .iter()
                    .any(|s| s.content == "Why" && s.style.add_modifier.contains(Modifier::BOLD))
            );
            assert!(spans.iter().any(
                |s| s.content == "Two words" && s.style.add_modifier.contains(Modifier::ITALIC)
            ));
        }
        assert!(app.projects.list.iter().all(|p| p.about == source));
    }
}
