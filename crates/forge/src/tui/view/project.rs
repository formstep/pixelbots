//! A project's page (spec §17.2, ADR 54): its name, the rows `chat`, `files`
//! and `about` with what's newest in them, and its cards in [`columns`] under
//! those. Its files and what it's about, opened, are [`files`]' and
//! [`about`]'s to draw.

pub(super) mod about;
mod columns;
pub(super) mod files;

use super::rows::{Row, paint_targets};
use super::text::{tail_cut, tail_cut_whole, wrap_under};
use super::{MARGIN, Theme, avatar, lit, page_prompt, roomy};
use crate::tui::app::{App, Connection};
use crate::tui::messages::{Author, ChatLog};
use crate::tui::project::At;
use crate::tui::spots::{Listed, Pane};
use forge::columns::wide;
use forge::text::{clean, one_line};
use forge_proto::ApprovalInfo;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The columns of a row's name, `chat`, with the blank ones after it.
const NAME: usize = 9;
/// The height from which a blank row parts the rows from the columns.
const APART: u16 = 18;

type Spans = Vec<Span<'static>>;

pub(super) fn project(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let pad = usize::from(roomy(app, area));
    let width = usize::from(area.width.saturating_sub(MARGIN * 2));
    let mut rows = vec![Row::blank(); pad];
    rows.push(name(app, t, width));
    rows.extend(vec![Row::blank(); pad]);
    let room = width.saturating_sub(NAME);
    for at in app.rows_of_project() {
        let (name, says) = match at {
            At::Chat => ("chat", chat(app, t, room)),
            At::Files => ("files", files::in_short(app, t, room)),
            At::About => ("about", vec![about_in_short(app, t, room)]),
            // They stand under the rows.
            At::Cards => continue,
        };
        let mut spans = vec![Span::styled(format!("{name:<NAME$}"), t.muted)];
        spans.extend(says);
        let row = vec![Row::new(MARGIN, spans).on(Listed::Row(at))];
        rows.extend(if app.at() == at {
            lit(app, t, row, area.width)
        } else {
            row
        });
    }
    let apart = area.height + page_prompt::grown(app) >= APART;
    rows.extend(apart.then(Row::blank));
    if app.board.info.is_none() {
        rows.extend(unread(app, t, width));
    }
    app.spots.pane(area, Pane::List);
    paint_targets(frame, &app.spots, area, &rows);
    let taken = u16::try_from(rows.len()).unwrap_or(u16::MAX);
    let under = Rect {
        y: area.y.saturating_add(taken).min(area.bottom()),
        height: area.height.saturating_sub(taken),
        ..area
    };
    columns::columns(frame, app, t, under, pad);
}

/// The project's name, and what the last key on one of its cards came to.
fn name(app: &App, t: &Theme, width: usize) -> Row {
    let name = tail_cut(&one_line(&app.current), width);
    let left = width.saturating_sub(wide(&name) + 3);
    let mut spans = vec![Span::styled(name, t.strong)];
    if let Some(notice) = &app.board.notice {
        let style = if notice.refused { t.bad } else { t.muted };
        let says = tail_cut(&notice.text, left);
        spans.extend([Span::raw("   "), Span::styled(says, style)]);
    }
    Row::new(MARGIN, spans)
}

/// What asks you something in the project's chat, or else who wrote its
/// newest message and how that starts.
fn chat(app: &App, t: &Theme, room: usize) -> Spans {
    let asks = |ask: &&ApprovalInfo| {
        ask.channel.as_deref() == Some(app.current.as_str()) && !app.asks.answering(ask.id)
    };
    if let Some(ask) = app.asks.iter().find(asks) {
        let who = app.shown_as(&ask.requested_by);
        let what = forge::asks::what(ask, &app.leads_chat());
        let says = one_line(&format!("{who} · {what}"));
        let says = tail_cut_whole(&says, room.saturating_sub(2));
        return vec![Span::styled("◆ ", t.accent), Span::styled(says, t.text)];
    }
    let log = app.logs.get(&app.current);
    let said = log.and_then(|log| {
        let mut newest = log.entries.iter().rev();
        newest.find(|said| matches!(said.kind, Author::You | Author::Bot | Author::Unread))
    });
    let Some(said) = said else {
        let loaded = log.is_some_and(ChatLog::is_loaded);
        let says = if loaded {
            "nothing said yet"
        } else {
            loading(app)
        };
        return vec![Span::styled(says, t.muted)];
    };
    let words: Vec<&str> = said.text.split_whitespace().collect();
    let text = one_line(&words.join(" "));
    let (mark, who, style) = match said.kind {
        Author::Unread => (Span::styled("×", t.bad), "didn't load".into(), t.bad),
        Author::You => (Span::raw(""), "you".into(), t.text),
        _ => (
            avatar::mark(app, t, &said.author),
            app.shown_as(&said.author),
            t.text,
        ),
    };
    let before = if mark.width() > 0 { " " } else { "" };
    let says = format!("{before}{who} · {text}");
    let says = tail_cut_whole(&says, room.saturating_sub(mark.width()));
    vec![mark, Span::styled(says, style)]
}

/// The first line of what the project is about.
fn about_in_short(app: &App, t: &Theme, room: usize) -> Span<'static> {
    let Some(project) = app.projects.named(&app.current) else {
        return Span::styled(loading(app), t.muted);
    };
    let about = clean(&project.about);
    match about.lines().map(str::trim).find(|line| !line.is_empty()) {
        Some(line) => Span::styled(tail_cut_whole(line, room), t.text),
        None => Span::styled("nothing written yet", t.muted),
    }
}

/// Why nothing can load now, unless Forge is there or on its way.
fn cut_off(app: &App) -> Option<String> {
    match &app.connection {
        Connection::Lost => {
            Some("Forge stopped, and is starting again. The cards come back with it.".into())
        }
        Connection::AnotherVersion => {
            Some("Another version of Forge runs now. /quit, then open `forge` again.".into())
        }
        Connection::Refused(why) => Some(clean(why)),
        _ => None,
    }
}

/// What a row says that isn't loaded: nothing while it can't be, as why is
/// said under the rows or in the footer.
fn loading(app: &App) -> &'static str {
    match cut_off(app) {
        Some(_) => "",
        None => "loading…",
    }
}

/// What stands for the cards while there are none to show.
fn unread(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let (mark, says, style) = match (cut_off(app), &app.board.failed) {
        (Some(why), _) => ("", why, t.muted),
        (None, Some(why)) => (
            "× ",
            format!("can't read the board: {}", one_line(why)),
            t.bad,
        ),
        (None, None) => ("", "loading…".into(), t.muted),
    };
    let lines = wrap_under(mark, &says, width).into_iter();
    lines.map(|line| Row::text(MARGIN, line, style)).collect()
}

#[cfg(test)]
pub(super) mod tests;
