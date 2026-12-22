//! `/install`'s form in the chat (spec §13.2): the template's preview as
//! rows, of which the chat shows a window that scrolls. A line of one of
//! the template's files is cut to the width as it is, spaces and all, and
//! each of its rows starts with the gutter, so none passes for Forge's.
//!
//! A template's files hold up to 16 MB, so the rows are laid out once for
//! each width and for whether files are shown in full, kept in the form,
//! and only the window drawn is styled.

use super::Theme;
use super::rows::Row;
use super::text::wrap;
use crate::tui::install::{FormRow, InstallForm, Stage};
use forge::columns::cut;
use forge::templates::{GUTTER, Shown, Tone, shown};
use forge::text::{closed_up, one_line};
use ratatui::text::Span;
use std::rc::Rc;

/// The form's rows at `width` columns, laid out once and kept.
fn laid(form: &InstallForm, width: u16) -> Rc<[FormRow]> {
    if let Some(rows) = form.laid.get(form, form.files, width) {
        return rows;
    }
    let rows: Rc<[FormRow]> = lay_out(form, usize::from(width)).into();
    form.laid.keep(form, form.files, width, Rc::clone(&rows));
    rows
}

fn lay_out(form: &InstallForm, width: usize) -> Vec<FormRow> {
    let preview = match &form.stage {
        Stage::Fetching => {
            let what = format!(
                "Fetching {} to show what it would install…",
                one_line(&form.asked.url)
            );
            return wrap(&what, width)
                .into_iter()
                .map(|l| row(0, Tone::Muted, false, l))
                .collect();
        }
        Stage::Shown(p) | Stage::Narrowing(p) | Stage::Installing(p) => p,
    };
    let files = if form.files {
        Shown::InFull
    } else {
        Shown::Paths
    };
    let mut rows = Vec::new();
    // What became of your change to a bot, first, where you look.
    let said = narrowing_said(form);
    for text in &said {
        let indent = text.len() - text.trim_start().len();
        rows.extend(hung(indent, Tone::Warn, text.trim_start(), width));
    }
    if !said.is_empty() {
        rows.push(row(0, Tone::Plain, false, String::new()));
    }
    for line in shown(preview, files) {
        let indent = usize::from(line.indent).min(width / 2);
        if line.tone == Tone::File {
            let room = width.saturating_sub(indent + GUTTER.chars().count()).max(1);
            // Cut where the width ends and nowhere else: its spaces are
            // what the file holds.
            for piece in cut(&line.text.replace('\t', "    "), room) {
                rows.push(row(indent, Tone::File, true, piece.into()));
            }
            continue;
        }
        rows.extend(hung(indent, line.tone, &line.text, width));
    }
    if matches!(form.stage, Stage::Installing(_)) {
        rows.push(row(0, Tone::Plain, false, String::new()));
        rows.push(row(0, Tone::Muted, false, "Installing…".into()));
    }
    rows
}

fn row(indent: usize, tone: Tone, gutter: bool, text: String) -> FormRow {
    FormRow {
        indent: u16::try_from(indent).unwrap_or(0),
        tone,
        gutter,
        text,
    }
}

/// `text` in rows of `width` columns, from the column `indent`. A row it
/// wraps onto hangs a column in: no line of Forge's starts there, so none
/// it holds passes for one.
fn hung(indent: usize, tone: Tone, text: &str, width: usize) -> impl Iterator<Item = FormRow> {
    let room = width.saturating_sub(indent + 1).max(1);
    let rows = wrap(text, room).into_iter().enumerate();
    rows.map(move |(i, piece)| row(indent + usize::from(i > 0), tone, false, piece))
}

/// What became of your change to a bot's permissions, in lines: that it's
/// being checked, or why it wasn't taken, each reason set in.
fn narrowing_said(form: &InstallForm) -> Vec<String> {
    match (&form.stage, &form.narrowing) {
        (Stage::Narrowing(_), Some(n)) => vec![format!(
            "Checking what you changed in {}'s permissions…",
            one_line(&n.bot)
        )],
        (Stage::Shown(_), Some(n)) => n.refused.as_deref().map_or_else(Vec::new, |why| {
            let first = format!(
                "Your change to {}'s permissions wasn't taken (p to edit it again):",
                one_line(&n.bot)
            );
            let why = why
                .lines()
                .map(|l| format!("  {}", closed_up(&one_line(l)).trim()));
            std::iter::once(first).chain(why).collect()
        }),
        _ => Vec::new(),
    }
}

fn styled(r: &FormRow, t: &Theme) -> Row {
    let style = match r.tone {
        Tone::Title | Tone::Heading => t.strong,
        Tone::Plain | Tone::File => t.text,
        Tone::Muted => t.muted,
        Tone::Warn => t.bad,
    };
    if r.gutter {
        let spans = vec![
            Span::styled(GUTTER, t.muted),
            Span::styled(r.text.clone(), style),
        ];
        return Row::new(r.indent, spans);
    }
    Row::text(r.indent, r.text.clone(), style)
}

/// How many rows the form takes at `width` columns.
pub(super) fn count(form: &InstallForm, width: u16) -> usize {
    laid(form, width).len()
}

/// The rows the chat shows of the form at `width` columns, in `room` rows
/// from its `top`: when some are left below, the last says how many.
pub(super) fn window(form: &InstallForm, width: u16, room: usize, t: &Theme) -> Vec<Row> {
    let all = laid(form, width);
    if room == 0 {
        return Vec::new();
    }
    let top = form.top;
    if top + room >= all.len() {
        let from = all.len().saturating_sub(room).min(top);
        return all[from..].iter().map(|r| styled(r, t)).collect();
    }
    let left = all.len() - (top + room - 1);
    let mut rows: Vec<Row> = all[top..top + room - 1]
        .iter()
        .map(|r| styled(r, t))
        .collect();
    let more = format!("↓ {left} more rows: read on to install");
    rows.push(Row::text(0, more, t.muted));
    rows
}
