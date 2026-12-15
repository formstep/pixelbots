//! The command palette (spec §6.4, mockup `Palette`): a panel over the
//! bottom of the chat, above the composer, with the commands what you
//! typed could be, in their groups, the picked one lit.

use super::Theme;
use super::rows::{Row, paint};
use super::text::{cell, tail_cut};
use crate::tui::commands::{Command, Group};
use crate::tui::keys::palette::Palette;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::widgets::Clear;
use unicode_width::UnicodeWidthStr;

/// Blank columns inside the panel, left and right.
const PAD: u16 = 2;
/// The column a command's words start in, after its name and arguments.
const NAME: usize = 25;
/// Columns between the two columns of groups.
const GAP: u16 = 4;
/// The narrowest a column of groups gets before there's only one.
const COLUMN: u16 = 51;

/// Draw the palette at the bottom of `area`.
pub(super) fn palette(frame: &mut Frame<'_>, p: &Palette, t: &Theme, area: Rect) {
    let rows = rows(p, t, area.width);
    let height = u16::try_from(rows.len())
        .unwrap_or(u16::MAX)
        .min(area.height);
    let panel = Rect {
        y: area.bottom() - height,
        height,
        ..area
    };
    frame.render_widget(Clear, panel);
    frame.buffer_mut().set_style(panel, t.panel);
    paint(frame, panel, &rows);
}

/// The panel's lines, `width` wide.
fn rows(p: &Palette, t: &Theme, width: u16) -> Vec<Row> {
    let inner = width.saturating_sub(PAD * 2);
    let count = match p.shown.len() {
        0 => format!("no command starts with /{}", p.word),
        1 => "1 command".to_string(),
        n => format!("{n} commands · type to filter"),
    };
    let typed = format!("/{}", p.word);
    let room = usize::from(inner).saturating_sub(typed.width() + 1);
    let count = tail_cut(&count, room);
    let gap = usize::from(inner).saturating_sub(typed.width() + count.width());
    let mut rows = vec![
        Row::blank(),
        Row::new(
            PAD,
            vec![
                Span::styled(typed, t.accent),
                Span::raw(" ".repeat(gap)),
                Span::styled(count, t.muted),
            ],
        ),
        Row::text(PAD, "─".repeat(usize::from(inner)), t.rule),
    ];
    let two = inner >= COLUMN * 2 + GAP;
    let column = if two { (inner - GAP) / 2 } else { inner };
    let groups = groups(p);
    let (left, right) = if two {
        split(&groups)
    } else {
        (groups.as_slice(), &[][..])
    };
    let left = lines(left, p, t, column);
    let right = lines(right, p, t, column);
    for i in 0..left.len().max(right.len()) {
        let mut row = Row::new(PAD, Vec::new());
        for (at, side) in [(PAD, left.get(i)), (PAD + column + GAP, right.get(i))] {
            let Some(line) = side else { continue };
            let used: usize = row.line.spans.iter().map(|s| s.content.width()).sum();
            let to = usize::from(at).saturating_sub(used);
            row.line.spans.push(Span::raw(" ".repeat(to)));
            row.line.spans.extend(line.spans.clone());
            if line.picked {
                row = row.fill(at, column, t.picked);
            }
        }
        rows.push(row);
    }
    rows.push(Row::blank());
    rows
}

/// One line of a column: a group's title, a command, or a blank.
#[derive(Debug, Clone, Default)]
struct Slot {
    spans: Vec<Span<'static>>,
    picked: bool,
}

/// The shown commands by group, in the palette's order.
fn groups(p: &Palette) -> Vec<(Group, Vec<(usize, &'static Command)>)> {
    let mut out: Vec<(Group, Vec<(usize, &'static Command)>)> = Vec::new();
    for (i, c) in p.shown.iter().enumerate() {
        match out.last_mut() {
            Some((group, list)) if *group == c.group => list.push((i, c)),
            _ => out.push((c.group, vec![(i, c)])),
        }
    }
    out
}

/// Groups of shown commands, each with its place in the palette's order.
type Groups = [(Group, Vec<(usize, &'static Command)>)];

/// The groups for the left column and the right, about as tall.
fn split(groups: &Groups) -> (&Groups, &Groups) {
    let height = |g: &Groups| {
        g.iter().map(|(_, list)| list.len() + 1).sum::<usize>() + g.len().saturating_sub(1)
    };
    let at = (1..groups.len())
        .min_by_key(|&n| height(&groups[..n]).max(height(&groups[n..])))
        .unwrap_or(groups.len());
    groups.split_at(at)
}

/// A column's lines: each group's title, its commands, a blank between.
fn lines(groups: &Groups, p: &Palette, t: &Theme, width: u16) -> Vec<Slot> {
    let mut out = Vec::new();
    for (n, (group, list)) in groups.iter().enumerate() {
        if n > 0 {
            out.push(Slot::default());
        }
        out.push(Slot {
            spans: vec![Span::styled(group.title(), t.muted)],
            picked: false,
        });
        for &(i, command) in list {
            out.push(command_line(command, i == p.selected, t, width));
        }
    }
    out
}

/// `/name args   what it does`, the args and words muted unless picked.
fn command_line(c: &Command, picked: bool, t: &Theme, width: u16) -> Slot {
    let name = format!("/{}", c.name);
    let args = c.args.replace(['<', '>'], "");
    let head = if args.is_empty() {
        name.clone()
    } else {
        format!("{name} {args}")
    };
    let head = cell(&head, NAME);
    let cut = if head.is_char_boundary(name.len()) {
        name.len()
    } else {
        head.len()
    };
    let (name_part, args_part) = head.split_at(cut);
    let about = tail_cut(c.about, usize::from(width).saturating_sub(NAME));
    let words = if picked { t.text } else { t.muted };
    Slot {
        spans: vec![
            Span::styled(name_part.to_string(), t.text),
            Span::styled(args_part.to_string(), t.muted),
            Span::styled(about, words),
        ],
        picked,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, buffer, screen};
    use crate::tui::keys::tests::type_text;
    use crate::tui::theme::Theme;

    #[test]
    fn the_palette_lists_every_command_in_its_groups() {
        let mut app = app();
        type_text(&mut app, "/");
        let text = screen(&app, 164, 40);
        for want in [
            "9 commands · type to filter",
            "runs and automations",
            "/resume run",
            "resume a stopped run",
            "forge",
            "/new-channel name bots…",
            "add a channel",
            "/git [restore snapshot]",
            "↑/↓ select",
            "tab fill in",
            "⏎ run",
            "esc close",
        ] {
            assert!(text.contains(want), "no {want:?} in:\n{text}");
        }
        // Two columns at the canvas's size: git sits beside the runs.
        let row = |s: &str| text.lines().position(|l| l.contains(s)).unwrap();
        assert_eq!(row("/runs"), row("/git [restore"), "\n{text}");
    }

    #[test]
    fn typing_narrows_it_and_the_picked_one_is_lit() {
        let mut app = app();
        type_text(&mut app, "/new");
        let text = screen(&app, 164, 40);
        assert!(text.contains("1 command"), "{text}");
        assert!(text.contains("/new-channel"), "{text}");
        assert!(!text.contains("/resume"), "{text}");
        let lit = buffer(&app, &Theme::color(), 164, 40);
        let at = text
            .lines()
            .position(|l| l.contains("/new-channel name"))
            .unwrap();
        let picked = Theme::color().picked.bg;
        let row: Vec<_> = (0..164)
            .map(|x| lit[(x, u16::try_from(at).unwrap())].bg)
            .collect();
        assert!(row.contains(&picked.unwrap()), "the picked row is lit");

        type_text(&mut app, "z");
        let text = screen(&app, 164, 40);
        assert!(text.contains("no command starts with /newz"), "{text}");
    }

    #[test]
    fn a_narrow_terminal_gets_one_column() {
        let mut app = app();
        type_text(&mut app, "/");
        let text = screen(&app, 90, 40);
        let row = |s: &str| text.lines().position(|l| l.contains(s)).unwrap();
        assert!(row("/git [restore") > row("/discard"), "\n{text}");
    }
}
