//! The completion list (spec §6.4, §17.3, mockup `Palette`): a panel over
//! the bottom of the chat or of a page, above the composer, with what
//! you're typing could become, the picked one lit. Commands show in their groups under
//! what you typed; a command's arguments, the bots an `@` could ask and
//! what a `!` could run are a plain list, a line each.

use super::Theme;
use super::avatar;
use super::rows::{Row, note_targets, paint};
use super::text::{cell, tail_cut};
use crate::tui::app::App;
use crate::tui::commands::{self, Command, Group};
use crate::tui::completion::{Completion, Item, Kind, What};
use crate::tui::spots::{Pane, Target};
use forge::columns::wide;
use forge::text::clean;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::widgets::Clear;

/// Blank columns inside the panel, left and right: its text starts on
/// the edge the messages' and the composer's text is on.
const PAD: u16 = 2;
/// The column a command's words start in, after its name and arguments.
const NAME: usize = 25;
/// Columns between the two columns of groups.
const GAP: u16 = 4;
/// The narrowest a column of groups gets before there's only one.
const COLUMN: u16 = 51;

/// The commands the list shows, as the palette groups them.
struct Palette {
    /// The word typed after `/`.
    word: String,
    shown: Vec<&'static Command>,
    /// The one Enter runs, an index into `shown`.
    selected: usize,
}

/// The most lines a plain list shows; the rest scroll.
const LIST_LINES: usize = 8;
/// The rows from which a list has a blank row at its top and bottom;
/// with fewer, words come before space.
const ROOMY: u16 = 14;

/// Draw the list at the bottom of `area`; the rows of it that it takes.
pub(super) fn palette(
    frame: &mut Frame<'_>,
    app: &App,
    list: &Completion,
    t: &Theme,
    area: Rect,
) -> Rect {
    let rows = match list.what {
        What::Commands => {
            let p = Palette {
                word: list.word.clone(),
                shown: list
                    .items
                    .iter()
                    .filter_map(|item| commands::named(&item.insert))
                    .collect(),
                selected: list.selected,
            };
            let (rows, picked) = rows(&p, t, area.width);
            fitted(rows, picked, usize::from(area.height), t)
        }
        What::Arguments | What::Mentions | What::References | What::Shell => {
            let height = usize::from(area.height).min(LIST_LINES);
            let mut rows = plain(app, list, t, area.width, height);
            if area.height >= ROOMY {
                rows.insert(0, Row::blank());
                rows.push(Row::blank());
            }
            rows
        }
    };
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
    app.spots.pane(panel, Pane::Completions);
    app.spots.note(panel, Target::Covered);
    note_targets(&app.spots, panel, &rows);
    panel
}

/// A plain list in at most `height` lines, scrolled so the picked item
/// shows: each item's mark, its label and what it is. When they don't all
/// fit, a line says how many are above and one how many are below, as
/// the lines left over allow.
fn plain(app: &App, list: &Completion, t: &Theme, width: u16, height: usize) -> Vec<Row> {
    let inner = usize::from(width.saturating_sub(PAD * 2));
    let marks = list.items.iter().any(|item| item.kind == Kind::Bot);
    // A mark and the space after it.
    let inner = inner.saturating_sub(if marks { 2 } else { 0 });
    // A label may be a bot's, a workflow's or a file's name, from outside.
    let widest = list.items.iter().map(|i| wide(&clean(&i.label))).max();
    // Labels share a column, at most three fifths of the line.
    let label = (widest.unwrap_or(0) + 3).min(inner * 3 / 5).max(4);
    let window = shown(list.items.len(), list.selected, height);
    let (above, below) = window.hidden(list.items.len(), height);
    let page = (window.end - window.start).cast_signed();
    let mut rows = Vec::new();
    if above > 0 {
        let more = Row::text(PAD, format!("↑ {above} more"), t.muted);
        rows.push(more.on(Target::More(-page)));
    }
    rows.extend(
        list.items
            .iter()
            .enumerate()
            .skip(window.start)
            .take(window.end - window.start)
            .map(|(i, item)| {
                let picked = i == list.selected;
                let mut spans = Vec::new();
                if marks {
                    spans.extend([mark(app, item, t), Span::raw(" ")]);
                }
                let room = inner.saturating_sub(label);
                spans.extend([
                    Span::styled(cell(&clean(&item.label), label), t.text),
                    Span::styled(
                        tail_cut(&clean(&item.about), room),
                        if picked { t.text } else { t.muted },
                    ),
                ]);
                let row = Row::new(PAD, spans).on(Target::Offer(item.insert.clone()));
                if picked {
                    row.fill(0, width, t.picked)
                } else {
                    row
                }
            }),
    );
    if below > 0 {
        let more = Row::text(PAD, format!("↓ {below} more"), t.muted);
        rows.push(more.on(Target::More(page)));
    }
    rows
}

/// What stands before an item's label: a bot's spark, or nothing.
fn mark(app: &App, item: &Item, t: &Theme) -> Span<'static> {
    match item.kind {
        Kind::Bot => avatar::mark(app, t, item.label.trim_start_matches('@')),
        _ => Span::raw(" "),
    }
}

/// The lines above the commands: a blank, what you typed, a rule.
const HEAD: usize = 3;

/// `rows` cut to `height` lines when the panel is too short for them: the
/// commands scroll so the picked one shows, with a line saying how many
/// lines are above it and below it, and the head stays while there's
/// room for it and three lines of commands.
fn fitted(mut rows: Vec<Row>, picked: Option<usize>, height: usize, t: &Theme) -> Vec<Row> {
    if rows.len() <= height {
        return rows;
    }
    let head = if height >= HEAD + 3 { HEAD } else { 0 };
    let mut body = rows.split_off(head);
    let at = picked.map_or(0, |at| at.saturating_sub(head));
    let foot = usize::from(height >= usize::from(ROOMY));
    if foot > 0 {
        // The blank row the panel ends in stays its last.
        body.pop();
    }
    let room = height - head - foot;
    let window = shown(body.len(), at, room);
    let (above, below) = window.hidden(body.len(), room);
    let page = (window.end - window.start).cast_signed();
    if above > 0 {
        let more = Row::text(PAD, format!("↑ {above} more lines"), t.muted);
        rows.push(more.on(Target::More(-page)));
    }
    rows.extend(
        body.into_iter()
            .skip(window.start)
            .take(window.end - window.start),
    );
    if below > 0 {
        let more = format!("↓ {below} more lines · ↓ or type to see them");
        rows.push(Row::text(PAD, more, t.muted).on(Target::More(page)));
    }
    if foot > 0 {
        rows.push(Row::blank());
    }
    rows
}

/// The lines `start..end` of a list that a window shows.
#[derive(Debug, PartialEq, Eq)]
struct Shown {
    start: usize,
    end: usize,
}

impl Shown {
    /// How many of `len` lines are hidden above the window and below it,
    /// each 0 when `room` leaves no line to say so. What's below is said
    /// first; what's above, if a line is left for it.
    fn hidden(&self, len: usize, room: usize) -> (usize, usize) {
        let count = self.end - self.start;
        let below = if self.end < len && count < room {
            len - self.end
        } else {
            0
        };
        let above = if self.start > 0 && count + usize::from(below > 0) < room {
            self.start
        } else {
            0
        };
        (above, below)
    }
}

/// Which of `len` lines show in `room` lines so line `at` does, sitting
/// just above the line that says what's below. A line each is left to say
/// what's above and below; in two lines only what's below gets one, in
/// one line neither does.
fn shown(len: usize, at: usize, room: usize) -> Shown {
    let at = at.min(len.saturating_sub(1));
    if len <= room {
        return Shown { start: 0, end: len };
    }
    // Only what's below is hidden: the last line says so.
    if at + 1 < room {
        return Shown {
            start: 0,
            end: room - 1,
        };
    }
    // Only what's above is hidden: the first line says so.
    if room > 1 && at + room > len {
        return Shown {
            start: len + 1 - room,
            end: len,
        };
    }
    let marks = room.saturating_sub(1).min(2);
    let end = at + 1;
    Shown {
        start: end - (room - marks),
        end,
    }
}

/// The panel's lines, `width` wide, and which of them is the picked
/// command's.
fn rows(p: &Palette, t: &Theme, width: u16) -> (Vec<Row>, Option<usize>) {
    let inner = width.saturating_sub(PAD * 2);
    let count = match p.shown.len() {
        0 => format!("no command starts with /{}", p.word),
        1 => "1 command".to_string(),
        n => format!("{n} commands · type to filter"),
    };
    let typed = format!("/{}", p.word);
    let room = usize::from(inner).saturating_sub(wide(&typed) + 1);
    let count = tail_cut(&count, room);
    let gap = usize::from(inner).saturating_sub(wide(&typed) + wide(&count));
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
    let mut picked = None;
    for i in 0..left.len().max(right.len()) {
        let mut row = Row::new(PAD, Vec::new());
        for (at, side) in [(PAD, left.get(i)), (PAD + column + GAP, right.get(i))] {
            let Some(line) = side else { continue };
            let used: usize = row.line.spans.iter().map(|s| wide(&s.content)).sum();
            let to = usize::from(at).saturating_sub(used);
            row.line.spans.push(Span::raw(" ".repeat(to)));
            row.line.spans.extend(line.spans.clone());
            // Across its column and the space beside it.
            let (from, across) = (at - PAD, column + PAD * 2);
            if let Some(command) = line.command {
                let offer = Target::Offer(command.name.to_string());
                row = row.on_part(from, across, offer);
            }
            if line.picked {
                row = row.fill(from, across, t.picked);
                picked = Some(rows.len());
            }
        }
        rows.push(row);
    }
    rows.push(Row::blank());
    (rows, picked)
}

/// One line of a column: a group's title, a command, or a blank.
#[derive(Debug, Clone, Default)]
struct Slot {
    spans: Vec<Span<'static>>,
    command: Option<&'static Command>,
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
            ..Slot::default()
        });
        for &(i, command) in list {
            out.push(command_line(command, i == p.selected, t, width));
        }
    }
    out
}

/// `/name args   what it does`, the args and words muted unless picked.
fn command_line(c: &'static Command, picked: bool, t: &Theme, width: u16) -> Slot {
    let name = format!("/{}", c.name);
    let args = c.args.shown();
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
        command: Some(c),
        picked,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, buffer, screen};
    use crate::tui::app::Msg;
    use crate::tui::board::BoardMsg;
    use crate::tui::commands::COMMANDS;
    use crate::tui::keys::tests::type_text;
    use crate::tui::theme::Theme;
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn the_palette_lists_every_command_in_its_groups() {
        let mut app = app();
        type_text(&mut app, "/");
        let text = screen(&app, 164, 40);
        let count = format!("{} commands · type to filter", COMMANDS.len());
        for want in [
            count.as_str(),
            "runs and automations",
            "/resume [run]",
            "resume a stopped run",
            "forge",
            "/new-channel name bots…",
            "/git [restore snapshot]",
            "↑/↓ select",
            "tab fill in",
            "⏎ run",
            "esc close",
        ] {
            assert!(text.contains(want), "no {want:?} in:\n{text}");
        }
        // Two columns at the canvas's size: a group sits beside the board.
        let board = text.lines().find(|l| l.contains("/board")).unwrap();
        assert_eq!(board.matches(" /").count(), 2, "\n{text}");
    }

    #[test]
    fn a_short_terminal_scrolls_the_commands_to_the_picked_one() {
        let mut app = app();
        type_text(&mut app, "/");
        let text = screen(&app, 90, 26);
        assert!(text.contains("/board"), "{text}");
        assert!(!text.contains("/help"), "it doesn't fit: {text}");
        assert!(
            text.contains("more lines · ↓ or type to see them"),
            "{text}"
        );
        // Down to the last command: it shows, lit, nothing is below, and a
        // line says what's above.
        for _ in 1..COMMANDS.len() {
            crate::tui::keys::tests::press(&mut app, KeyCode::Down);
        }
        let text = screen(&app, 90, 26);
        assert!(text.contains("/help"), "{text}");
        assert!(!text.contains("type to see them"), "{text}");
        assert!(!text.contains("/board"), "{text}");
        assert!(text.contains("↑ "), "what's above: {text}");
        assert!(
            text.contains("commands · type to filter"),
            "the head stays: {text}"
        );
    }

    #[test]
    fn however_short_the_terminal_the_picked_command_shows() {
        // At 9 rows the panel has one line; at 12, four.
        for height in 9..=26 {
            let mut app = app();
            type_text(&mut app, "/");
            for step in 0..COMMANDS.len() {
                let list = app.completion().unwrap();
                let name = format!("/{}", list.items[list.selected].insert.trim_end());
                let text = screen(&app, 90, height);
                let shown = text
                    .lines()
                    .any(|l| l.split_whitespace().any(|w| w == name));
                assert!(shown, "no {name} at step {step}, {height} rows:\n{text}");
                crate::tui::keys::tests::press(&mut app, KeyCode::Down);
            }
        }
        // Halfway down a short list, a line says what's above and below.
        let mut app = app();
        type_text(&mut app, "/");
        for _ in 0..COMMANDS.len() / 2 {
            crate::tui::keys::tests::press(&mut app, KeyCode::Down);
        }
        let text = screen(&app, 90, 12);
        assert!(text.contains("↑ "), "what's above: {text}");
        assert!(text.contains("type to see them"), "{text}");
    }

    #[test]
    fn a_window_keeps_the_picked_line_and_room_for_what_is_hidden() {
        use super::{Shown, shown};
        let at = |start, end| Shown { start, end };
        assert_eq!(shown(5, 4, 5), at(0, 5), "it all fits");
        assert_eq!(shown(10, 0, 4), at(0, 3), "a line for what's below");
        assert_eq!(shown(10, 9, 4), at(7, 10), "a line for what's above");
        assert_eq!(shown(10, 5, 4), at(4, 6), "a line for each");
        assert_eq!(shown(10, 5, 2), at(5, 6), "a line for what's below");
        assert_eq!(shown(10, 5, 1), at(5, 6), "only the picked line");
        assert_eq!(shown(10, 9, 1), at(9, 10));
    }

    #[test]
    fn typing_narrows_it_and_the_picked_one_is_lit() {
        let mut app = app();
        type_text(&mut app, "/new-ch");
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
        assert!(text.contains("no command starts with /new-chz"), "{text}");
    }

    /// Card #65: `/new-channel` shows an example, whole, picked or not, in
    /// the smallest terminal and a wide one.
    #[test]
    fn new_channel_shows_a_whole_example() {
        let row = "/new-channel name bots…  e.g. ops qa : logs";
        for (typed, size) in [
            ("/new-ch", (80, 24)),
            ("/new", (80, 24)),
            ("/new-ch", (130, 50)),
            ("/", (130, 50)),
        ] {
            let mut app = app();
            type_text(&mut app, typed);
            let text = screen(&app, size.0, size.1);
            let line = text.lines().find(|l| l.contains("/new-channel"));
            let line = line.unwrap_or_else(|| panic!("{typed} at {size:?}:\n{text}"));
            assert!(
                line.trim_end().ends_with(row),
                "{typed} at {size:?}:\n{text}"
            );
        }
    }

    /// A workflow's name is its file's and its steps are its keys: the
    /// list a command's word is picked from draws neither with the letters
    /// of an escape.
    #[test]
    fn what_a_list_offers_is_drawn_clean() {
        let odd = |word: &str| format!("{word}\u{1b}[2J");
        let mut app = app();
        let build = forge_proto::WorkflowInfo {
            id: odd("build"),
            version: 1,
            input: "card".into(),
            workspace: "branch".into(),
            steps: vec![odd("plan")],
        };
        app.update(Msg::Board(BoardMsg::Workflows(vec![build])));
        type_text(&mut app, "/workflow 61 ");
        let text = screen(&app, 80, 24);
        assert!(text.contains("build   its steps: plan"), "{text}");
        assert!(!text.contains("[2J"), "{text}");
    }

    #[test]
    fn an_at_lists_bots_with_their_sparks_above_the_composer() {
        let mut app = app();
        type_text(&mut app, "ask @");
        for (width, height) in [(60, 20), (80, 24), (164, 40)] {
            let text = screen(&app, width, height);
            let rows: Vec<&str> = text.lines().collect();
            let at = |needle: &str| {
                let found = rows.iter().position(|r| r.contains(needle));
                found.unwrap_or_else(|| panic!("no {needle:?} at {width}x{height}:\n{text}"))
            };
            assert!(rows[at("✢ @developer")].contains("writes and fixes the code"));
            assert_eq!(at("❋ @qa"), at("✢ @developer") + 1, "a line each");
            assert_eq!(at("@you"), at("every bot in this channel") + 1);
            assert!(at("@you") < at("\u{20}ask @"), "over the composer: {text}");
            assert!(text.contains("tab fill in"), "{text}");
        }
        let t = Theme::color();
        let lit = buffer(&app, &t, 80, 24);
        let text = screen(&app, 80, 24);
        let row = |needle: &str| {
            let y = text.lines().position(|l| l.contains(needle)).unwrap();
            u16::try_from(y).unwrap()
        };
        assert_eq!(lit[(40, row("@developer"))].bg, t.picked.bg.unwrap());
        assert_eq!(lit[(40, row("@qa"))].bg, t.panel.bg.unwrap());
        crate::tui::keys::tests::press(&mut app, KeyCode::Down);
        let lit = buffer(&app, &t, 80, 24);
        assert_eq!(lit[(40, row("@qa"))].bg, t.picked.bg.unwrap(), "↓ moves it");
    }

    #[test]
    fn a_long_list_scrolls_to_the_picked_item_and_says_what_is_below() {
        use crate::tui::completion::{Item, Kind};
        let mut app = app();
        type_text(&mut app, "!c");
        let items = (0..20)
            .map(|n| Item {
                from: 0,
                insert: format!("command-{n:02} "),
                label: format!("command-{n:02}"),
                about: "program".into(),
                kind: Kind::Word,
            })
            .collect();
        app.update(crate::tui::app::Msg::ShellCompleted {
            line: "c".into(),
            items,
        });
        let text = screen(&app, 80, 24);
        assert!(text.contains("command-00") && text.contains("command-06"));
        assert!(!text.contains("command-07"), "eight lines at most: {text}");
        assert!(text.contains("↓ 13 more"), "{text}");
        assert!(text.contains("⏎ run   esc close"), "{text}");
        for _ in 0..19 {
            crate::tui::keys::tests::press(&mut app, KeyCode::Down);
        }
        let text = screen(&app, 80, 24);
        assert!(text.contains("command-19"), "{text}");
        assert!(text.contains("↑ 13 more"), "what's above: {text}");
        assert_eq!(text.matches(" more").count(), 1, "nothing below: {text}");
        assert!(text.contains("command-13"), "{text}");
        assert!(!text.contains("command-12"), "{text}");
        // Halfway down, a line says what's above and one what's below.
        for _ in 0..9 {
            crate::tui::keys::tests::press(&mut app, KeyCode::Up);
        }
        let text = screen(&app, 80, 24);
        assert!(
            text.contains("↑ 5 more") && text.contains("↓ 9 more"),
            "{text}"
        );
        assert!(text.contains("command-05") && text.contains("command-10"));
        assert!(!text.contains("command-04") && !text.contains("command-11"));
    }

    #[test]
    fn however_short_the_terminal_the_picked_item_shows() {
        // At 9 rows the panel has one line.
        for height in 9..=24 {
            let mut app = app();
            type_text(&mut app, "ask @");
            let count = app.completion().unwrap().items.len();
            assert!(count > 1, "a list to move through");
            for step in 0..count {
                let list = app.completion().unwrap();
                let label = list.items[list.selected].label.clone();
                let text = screen(&app, 80, height);
                let shown = text
                    .lines()
                    .any(|l| l.split_whitespace().any(|w| w == label));
                assert!(shown, "no {label} at step {step}, {height} rows:\n{text}");
                crate::tui::keys::tests::press(&mut app, KeyCode::Down);
            }
        }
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
