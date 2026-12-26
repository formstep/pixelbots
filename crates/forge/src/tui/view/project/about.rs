//! What a project is about, over the whole width (spec §17.2): its folder and
//! its bots first, so that long instructions never push them away, and under
//! them the instructions its bots work by. It's read on row by row.

use super::super::chat::MEASURE;
use super::super::reading::{Reading, Whole};
use super::super::rows::{Row, paint_targets};
use super::super::text::{tail_cut, wrap};
use super::super::words::Words;
use super::super::{Theme, avatar, inside, roomy};
use crate::tui::app::App;
use crate::tui::spots::Pane;
use forge::columns::wide;
use forge::text::{clean, one_line, tilde_home};
use forge_proto::ProjectInfo;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The columns of a fact's name, `folder`, with the blank ones after it.
const NAME: u16 = 9;
/// The blank columns between two bots.
const BETWEEN: usize = 3;

pub(in crate::tui::view) fn about(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let pad = usize::from(roomy(app, area));
    let text = inside(area);
    let mut rows = vec![Row::blank(); pad];
    rows.push(title(app, t, "about", usize::from(text.width)));
    rows.extend(vec![Row::blank(); pad]);
    let height = usize::from(area.height).saturating_sub(rows.len());
    let size = (usize::from(text.width), height);
    rows.extend(whole(app, t, text.width).rows(app.pages.about_from, size, t));
    app.spots.pane(area, Pane::Text);
    paint_targets(frame, &app.spots, text, &rows);
}

/// `shop · about`: over what opens from a project's page, whose it is.
pub(in crate::tui::view) fn title(app: &App, t: &Theme, of: &str, width: usize) -> Row {
    let of = format!(" · {of}");
    let name = tail_cut(&one_line(&app.current), width.saturating_sub(wide(&of)));
    let spans = vec![Span::styled(name, t.strong), Span::styled(of, t.muted)];
    Row::new(0, spans)
}

/// Which of its rows show in `area`.
pub(in crate::tui::view) fn reading(app: &App, area: Rect) -> Reading {
    let taken = 1 + 2 * u16::from(roomy(app, area));
    let height = usize::from(area.height.saturating_sub(taken));
    let t = Theme::shown(app.settings.colored());
    whole(app, &t, inside(area).width).reading(height, app.pages.about_from)
}

/// All of it but its title, in rows `width` columns wide.
fn whole(app: &App, t: &Theme, width: u16) -> Whole {
    let Some(project) = app.projects.named(&app.current) else {
        let says = super::cut_off(app).unwrap_or_else(|| "loading…".into());
        let lines = wrap(&says, usize::from(width).max(1)).into_iter();
        let rows = lines.map(|line| Row::text(0, line, t.muted));
        return Whole::new(rows.collect(), Vec::new());
    };
    let mut rows = folder(project, t, width);
    rows.extend(bots(app, project, t, width));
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
        rows.extend(words.page());
    }
    Whole::new(rows, Vec::new())
}

/// Where its bots work on this Mac.
fn folder(project: &ProjectInfo, t: &Theme, width: u16) -> Vec<Row> {
    let (says, style) = match (&project.path, &project.folder) {
        (Some(path), _) => (tilde_home(path), t.text),
        (None, Some(folder)) => (format!("{folder} isn't linked here"), t.accent),
        (None, None) => ("none: its bots work without files".into(), t.muted),
    };
    let room = usize::from(width.saturating_sub(NAME)).max(1);
    let lines = wrap(&one_line(&says), room).into_iter();
    let lines = lines.map(|line| vec![Span::styled(line, style)]);
    named("folder", lines.collect(), t)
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
        let name = format!(" {}", app.shown_as(bot));
        let its = 1 + wide(&name);
        if used > 0 && used + BETWEEN + its > room {
            lines.push(Vec::new());
            used = 0;
        }
        let line = lines.last_mut().expect("there is always a line");
        if used > 0 {
            line.push(Span::raw(" ".repeat(BETWEEN)));
            used += BETWEEN;
        }
        line.extend([avatar::mark(app, t, bot), Span::styled(name, t.text)]);
        used += its;
    }
    if used == 0 {
        lines = vec![vec![Span::styled("none yet", t.muted)]];
    }
    named("bots", lines, t)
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
