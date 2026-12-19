//! `/install`'s form in the chat (spec §13.2): the template's preview as
//! rows, of which the chat shows a window that scrolls. A line of one of
//! the template's files is cut to the width as it is, spaces and all, and
//! each of its rows starts with the gutter, so none passes for Forge's.

use super::Theme;
use super::rows::Row;
use super::text::wrap;
use crate::tui::install::{InstallForm, Stage};
use forge::columns::drawn;
use forge::templates::{GUTTER, Shown, Tone, shown};
use forge::text::one_line;
use ratatui::text::Span;

/// Every row of the form at `width` columns.
pub(super) fn rows(form: &InstallForm, t: &Theme, width: u16) -> Vec<Row> {
    let width = usize::from(width);
    let preview = match &form.stage {
        Stage::Fetching => {
            let what = format!(
                "Fetching {} to show what it would install…",
                one_line(&form.asked.url)
            );
            return wrap(&what, width)
                .into_iter()
                .map(|l| Row::text(0, l, t.muted))
                .collect();
        }
        Stage::Shown(p) | Stage::Installing(p) => p,
    };
    let files = if form.files {
        Shown::InFull
    } else {
        Shown::Paths
    };
    let mut rows = Vec::new();
    for line in shown(preview, files) {
        let indent = usize::from(line.indent).min(width / 2);
        let style = match line.tone {
            Tone::Title | Tone::Heading => t.strong,
            Tone::Plain | Tone::File => t.text,
            Tone::Muted => t.muted,
            Tone::Warn => t.bad,
        };
        let pad = u16::try_from(indent).unwrap_or(0);
        if line.tone == Tone::File {
            let room = width.saturating_sub(indent + GUTTER.chars().count()).max(1);
            for piece in cut(&line.text.replace('\t', "    "), room) {
                rows.push(Row::new(
                    pad,
                    vec![Span::styled(GUTTER, t.muted), Span::styled(piece, style)],
                ));
            }
            continue;
        }
        for piece in wrap(&line.text, width.saturating_sub(indent).max(1)) {
            rows.push(Row::text(pad, piece, style));
        }
    }
    if matches!(form.stage, Stage::Installing(_)) {
        rows.push(Row::blank());
        rows.push(Row::text(0, "Installing…", t.muted));
    }
    rows
}

/// `text` in rows of at most `width` columns, cut where the width ends and
/// nowhere else: its spaces are what the file holds.
fn cut(text: &str, width: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut used = 0;
    for (piece, w) in drawn(text) {
        if used + w > width && used > 0 {
            out.push(String::new());
            used = 0;
        }
        out.last_mut().expect("a row").push_str(piece);
        used += w;
    }
    out
}

/// The rows of `all` the chat shows in `room` rows from `top`: when some
/// are left below, the last says how many.
pub(super) fn window(all: Vec<Row>, top: usize, room: usize, t: &Theme) -> Vec<Row> {
    if room == 0 {
        return Vec::new();
    }
    if top + room >= all.len() {
        let from = all.len().saturating_sub(room).min(top);
        return all.into_iter().skip(from).collect();
    }
    let left = all.len() - (top + room - 1);
    let mut rows: Vec<Row> = all.into_iter().skip(top).take(room - 1).collect();
    let more = format!("↓ {left} more rows: read on to install");
    rows.push(Row::text(0, more, t.muted));
    rows
}

#[cfg(test)]
mod tests {
    use super::cut;

    #[test]
    fn a_files_line_is_cut_where_the_width_ends() {
        assert_eq!(cut("  a  b", 3), ["  a", "  b"]);
        assert_eq!(cut("", 3), [""]);
        assert_eq!(cut("日本語", 4), ["日本", "語"]);
    }
}
