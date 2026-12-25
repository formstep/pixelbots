//! The chat sidebar (spec §17.2, mockup `Main`): what waits on you,
//! `# all`, the projects, then each bot with its spark and, unless it's
//! idle, what it's doing in words, with its run's number when the chat
//! shows its details. The spark's shape is the status's glyph, so the words
//! don't repeat one. When the chats don't all fit, the open one stays in
//! view and a line above and below says how many are left out.

use super::avatar;
use super::chrome::{Grip, edge};
use super::rows::{Row, paint_targets};
use super::text::tail_cut;
use super::{MARGIN, PICKED, Theme};
use crate::tui::app::{App, Focus, Screen};
use crate::tui::spots::{self, Pane, Target};
use crate::tui::wheel;
use forge::columns::wide;
use forge_proto::{BotInfo, BotStatus};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

/// The fewest lines a cut list says its counts in: one for each end and
/// one for the current chat.
const COUNTED: usize = 3;

/// The sidebar in `area`; `rule` is the column of its edge, which you can
/// drag.
pub(super) fn sidebar(frame: &mut Frame<'_>, app: &App, t: &Theme, [area, rule]: [Rect; 2]) {
    listed(frame, app, t, area);
    let grip = if app.panes.dragging {
        Grip::Held
    } else {
        Grip::Free
    };
    edge(frame, t, rule, grip);
    // The column on each side is easier to hit.
    let near = Rect {
        x: rule.x.saturating_sub(1),
        width: 3,
        ..rule
    };
    app.spots.note(near, Target::Edge);
}

/// Its rows: Waiting, `# all`, the projects and the bots.
fn listed(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let width = area.width.saturating_sub(MARGIN * 2);
    let top = usize::from(super::roomy(app, area));
    let mut rows = vec![Row::blank(); top];
    rows.extend([waiting(app, t, width), Row::blank()]);
    let room = usize::from(area.height).saturating_sub(rows.len());
    // A second line for what a bot is doing when they all fit, with one to
    // spare; else it goes beside the name, so every bot shows on a small
    // terminal (spec §17.4).
    let busy = app.bots.iter().filter(|b| b.status != BotStatus::Idle);
    let close = list(app, t, area.width, false);
    let roomy = close.rows.len() + busy.count() < room;
    let list = if roomy {
        list(app, t, area.width, true)
    } else {
        close
    };
    rows.extend(list.fitted(app, room, t));
    paint_targets(frame, &app.spots, area, &rows);
    app.spots.pane(area, Pane::Sidebar);
}

/// `# all`, then the projects and the bots under their headings, however
/// many rows they take.
struct List {
    rows: Vec<Row>,
    /// The row each chat starts on.
    starts: Vec<usize>,
    /// The row of the current chat, also while Waiting is open over it;
    /// the first when the list doesn't have it.
    at: usize,
}

impl List {
    /// The rows that show in `room` lines: all when they fit, else those
    /// you turned the wheel to or that keep the current chat in view,
    /// between lines that say how many chats are above and below.
    fn fitted(self, app: &App, room: usize, t: &Theme) -> Vec<Row> {
        let window = match app.sidebar_from {
            Some(from) => self.window_from(from, room),
            None => self.window(room),
        };
        app.spots.scrolled(spots::List::Sidebar, window.start);
        let more = |way: &str, hidden: Range<usize>, page: isize| {
            let n = self.starts.iter().filter(|s| hidden.contains(s)).count();
            let said = n > 0 && room >= COUNTED;
            said.then(|| {
                let more = Row::text(MARGIN, format!("{way} {n} more"), t.muted);
                more.on(Target::More(page))
            })
        };
        let page = wheel::page(window.len());
        let above = more("↑", 0..window.start, -page);
        let below = more("↓", window.end..self.rows.len(), page);
        let kept = self.rows.into_iter().skip(window.start).take(window.len());
        above.into_iter().chain(kept).chain(below).collect()
    }

    /// Which rows show in `room` lines from row `from` on, less a line for
    /// each end that is cut, and to the end at the most.
    fn window_from(&self, from: usize, room: usize) -> Range<usize> {
        let len = self.rows.len();
        if len <= room || room < COUNTED {
            self.window(room)
        } else if from == 0 {
            0..room - 1
        } else if from + room > len {
            len + 1 - room..len
        } else {
            from..from + room - 2
        }
    }

    /// Which rows show in `room` lines, less a line for each end that is
    /// cut. From the top until the current chat would pass the foot, then
    /// with it on the last row; to the end once a single row is below it,
    /// as that row takes no more than the line that would count it. The
    /// palette's window goes to its end sooner, which would move the row
    /// you're on from the foot to the top.
    fn window(&self, room: usize) -> Range<usize> {
        let len = self.rows.len();
        let end = self.at + 1;
        if len <= room {
            0..len
        } else if room < COUNTED {
            end.saturating_sub(room)..end
        } else if end < room {
            0..room - 1
        } else if end + 1 >= len {
            len + 1 - room..len
        } else {
            end + 2 - room..end
        }
    }
}

/// What the chat `name` is listed under: `#all` stands above them all.
fn heading(name: &str) -> Option<&'static str> {
    match name {
        "all" => None,
        bot if bot.starts_with('@') => Some("bots"),
        _ => Some("projects"),
    }
}

/// Every chat, each bot on two lines when the sidebar is `roomy`, in a
/// sidebar `across` columns wide.
fn list(app: &App, t: &Theme, across: u16, roomy: bool) -> List {
    let width = across.saturating_sub(MARGIN * 2);
    let navigating = app.focus == Focus::Navigating && app.screen == Screen::Chat;
    let mut rows = Vec::new();
    let mut starts = Vec::new();
    let mut at = 0;
    let mut under = None;
    for name in &app.sidebar_rows() {
        let heading = heading(name);
        if heading != under {
            rows.push(Row::blank());
            rows.extend(heading.map(|heading| Row::text(MARGIN, heading, t.muted)));
            under = heading;
        }
        starts.push(rows.len());
        let current = *name == app.current;
        if current {
            at = rows.len();
        }
        // While Waiting is open, it is what's open.
        let open = current && app.screen != Screen::Waiting;
        let cursor = navigating && open;
        let bot = name
            .strip_prefix('@')
            .and_then(|id| app.bots.iter().find(|b| b.id == id));
        let lines = match bot {
            Some(bot) if roomy => two_lines(app, bot, t, width),
            Some(bot) => vec![one_line(app, bot, t, width)],
            None => vec![Line::silent(vec![
                Span::styled("# ", if open { t.accent } else { t.muted }),
                Span::styled(tail_cut(name, usize::from(width).saturating_sub(2)), t.text),
            ])],
        };
        for (n, line) in lines.into_iter().enumerate() {
            let mut row = Row::new(MARGIN, line.spans).on(Target::Chat(name.clone()));
            // That it reads for your `@all` isn't said here.
            if let Some(bot) = bot.filter(|b| line.says_work && !app.only_reads(b)) {
                row = row.saying_work_of(&bot.id);
            }
            // The row ↑/↓ move from, while you navigate.
            if cursor && n == 0 {
                row = row.marked(PICKED, t.accent);
            }
            if open {
                row = row.fill(0, across, t.picked);
            }
            rows.push(row);
        }
    }
    List { rows, starts, at }
}

/// `◆ waiting`, lit while something waits: how many, the header says.
/// Marked and filled like an open chat while Waiting is open.
fn waiting(app: &App, t: &Theme, width: u16) -> Row {
    let open = app.screen == Screen::Waiting;
    let spans = if app.waiting() == 0 {
        vec![Span::styled("◆ waiting", t.muted)]
    } else {
        vec![
            Span::styled("◆", t.accent),
            Span::styled(" waiting", t.strong),
        ]
    };
    let row = Row::new(MARGIN, spans).on(Target::Waiting);
    if open {
        let across = width.saturating_add(MARGIN * 2);
        row.marked(PICKED, t.accent).fill(0, across, t.picked)
    } else {
        row
    }
}

/// The bot's avatar and the space after it; its name follows.
fn avatar(app: &App, bot: &BotInfo, t: &Theme) -> Vec<Span<'static>> {
    let mut spans = avatar::line(app, t, &bot.id);
    spans.push(Span::raw(" "));
    spans
}

/// A line of the sidebar.
struct Line {
    spans: Vec<Span<'static>>,
    /// Whether it says all of what its bot does.
    says_work: bool,
}

impl Line {
    fn silent(spans: Vec<Span<'static>>) -> Self {
        let says_work = false;
        Self { spans, says_work }
    }
}

/// A bot with room: its avatar and name, then what it's doing on a line
/// of its own. An idle bot is its name alone; its still spark says so.
fn two_lines(app: &App, bot: &BotInfo, t: &Theme, width: u16) -> Vec<Line> {
    let room = usize::from(width).saturating_sub(avatar::WIDTH);
    let mut first = avatar(app, bot, t);
    first.push(Span::styled(tail_cut(&bot.id, room), t.strong));
    let doing = doing(app, bot, t);
    let mut lines = vec![Line {
        spans: first,
        says_work: doing.is_none(),
    }];
    if let Some((status, style)) = status(app, bot, t) {
        let spans = vec![
            Span::raw(" ".repeat(avatar::WIDTH)),
            Span::styled(tail_cut(&status, room), style),
        ];
        let says_work = doing.is_some_and(|(words, _)| wide(&words) <= room);
        lines.push(Line { spans, says_work });
    }
    lines
}

/// A bot on one line: its avatar, its name, and its status unless idle.
fn one_line(app: &App, bot: &BotInfo, t: &Theme, width: u16) -> Line {
    let room = usize::from(width).saturating_sub(avatar::WIDTH);
    let name = tail_cut(&bot.id, room);
    let left = room.saturating_sub(wide(&name) + 1);
    let mut spans = avatar(app, bot, t);
    spans.push(Span::styled(name, t.strong));
    if let Some((status, style)) = status(app, bot, t)
        && left >= 3
    {
        spans.push(Span::styled(format!(" {}", tail_cut(&status, left)), style));
    }
    // An idle bot's name alone says so.
    let says_work = doing(app, bot, t).is_none_or(|(words, _)| wide(&words) <= left);
    Line { spans, says_work }
}

/// What a bot is doing, in words (spec §17.2), then the notes waiting for
/// it (` · 1 note`); the glyph that goes with them is its avatar's shape.
/// Nothing for an idle bot with no notes.
fn status(app: &App, bot: &BotInfo, t: &Theme) -> Option<(String, Style)> {
    let notes = match bot.notes {
        0 => None,
        1 => Some("1 note".to_string()),
        n => Some(format!("{n} notes")),
    };
    match (doing(app, bot, t), notes) {
        (Some((words, style)), Some(notes)) => Some((format!("{words} · {notes}"), style)),
        (None, Some(notes)) => Some((notes, t.muted)),
        (doing, None) => doing,
    }
}

/// What a bot is doing, in words. Nothing for an idle bot. Its run's
/// number shows with the chat's details on (spec §17.1).
fn doing(app: &App, bot: &BotInfo, t: &Theme) -> Option<(String, Style)> {
    let run = bot.run.filter(|_| app.details.shows(Screen::Chat));
    let words = match (bot.status, run) {
        (BotStatus::Running, Some(n)) => format!("run #{n}"),
        (BotStatus::Running, None) => "working".into(),
        (BotStatus::Queued, Some(n)) => format!("run #{n} queued"),
        (BotStatus::Queued, None) => "queued".into(),
        (BotStatus::Waiting, _) => "asking you".into(),
        (BotStatus::Interrupted, _) => "interrupted".into(),
        (BotStatus::Idle, _) => return None,
    };
    Some((words, t.tone(forge::glyphs::bot(bot.status).tone)))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, bot, buffer, screen, sidebars_edge};
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::app::tests::{message, posted};
    use crate::tui::keys::tests::{crowded, press};
    use ratatui::crossterm::event::KeyCode;

    /// The sidebar's rows at 80 columns by `height`: those between the
    /// header and the prompt, or the footer where there's no prompt.
    fn side(app: &App, height: u16) -> Vec<String> {
        let text = screen(app, 80, height);
        let rows: Vec<&str> = text.lines().collect();
        let divider = sidebars_edge(&text).expect("a sidebar");
        rows[2..rows.len() - 2]
            .iter()
            .take_while(|row| row.chars().nth(divider) == Some('│'))
            .map(|row| row.chars().take(divider).collect::<String>())
            .map(|row| row.trim_end().to_string())
            .collect()
    }

    /// The lines that say how many are left out, with the row each is on.
    fn counts(rows: &[String]) -> Vec<(usize, &str)> {
        let rows = rows.iter().map(|row| row.trim()).enumerate();
        rows.filter(|(_, row)| row.ends_with(" more")).collect()
    }

    #[test]
    fn a_cut_sidebar_keeps_the_open_chat_and_counts_what_is_above_and_below() {
        let mut app = crowded();
        for (open, said, last) in [
            ("all", vec![(19, "↓ 29 more")], "bot-1"),
            (
                "@bot-14",
                vec![(2, "↑ 12 more"), (19, "↓ 16 more")],
                "bot-14",
            ),
            ("@bot-29", vec![(2, "↑ 25 more")], "bot-30"),
            ("@bot-30", vec![(2, "↑ 25 more")], "bot-30"),
            ("gone", vec![(19, "↓ 29 more")], "bot-1"),
        ] {
            app.current = open.into();
            let rows = side(&app, 26);
            assert_eq!(rows.len(), 20);
            assert_eq!(rows[0], "   ◆ waiting", "{open}");
            assert_eq!(counts(&rows), said, "{open}:\n{}", rows.join("\n"));
            let mut bots = rows.iter().filter(|row| row.contains("bot-"));
            let bottom = bots.next_back().expect("a bot");
            assert!(bottom.ends_with(&format!(" {last}")), "{open}: {bottom}");
        }
    }

    /// Waiting has no prompt under it, so a list that's cut shows as many
    /// rows more there as the prompt takes.
    #[test]
    fn waiting_open_over_a_chat_leaves_the_list_where_it_was() {
        let mut app = crowded();
        app.current = "@bot-14".into();
        for (height, more) in [(60, 0), (24, 2)] {
            app.screen = Screen::Chat;
            let before = side(&app, height);
            app.open_waiting();
            let rows = side(&app, height);
            let marked = rows.iter().position(|row| row == " › ◆ waiting");
            let at = marked.expect("Waiting, open");
            if more == 0 {
                assert_eq!(rows[at + 1..before.len()], before[at + 1..], "{height}");
                continue;
            }
            assert_eq!(rows.len(), before.len() + more);
            let ends = |rows: &[String]| rows[rows.len() - 2..].to_vec();
            assert_eq!(ends(&rows), ends(&before), "the open chat at its foot");
        }
    }

    #[test]
    fn a_list_that_just_fits_has_no_counts() {
        // 46 rows of list, 3 above it, 4 of header and footer, 4 of prompt.
        let mut app = crowded();
        for open in ["all", "@bot-30"] {
            app.current = open.into();
            let fits = side(&app, 57);
            assert!(counts(&fits).is_empty(), "{}", fits.join("\n"));
            let top = ["   ◆ waiting", "", "   # all", "", "   projects"];
            assert_eq!(fits[1..6], top.map(String::from));
            assert!(fits[48].ends_with(" bot-30"), "{}", fits.join("\n"));
            assert_eq!(counts(&side(&app, 56)).len(), 1, "a row fewer, {open}");
        }
    }

    #[test]
    fn a_sidebar_too_low_for_the_counts_still_draws_the_open_chat() {
        // One and two lines of list, under ◆ waiting and its blank.
        for height in [9, 10] {
            let mut app = crowded();
            for open in ["all", "@bot-14", "@bot-30"] {
                app.current = open.into();
                let rows = side(&app, height);
                let drawn = rows.join("\n");
                assert_eq!(rows[0], "   ◆ waiting", "{height}, {open}:\n{drawn}");
                assert!(counts(&rows).is_empty(), "{height}, {open}:\n{drawn}");
                let name = format!(" {}", open.trim_start_matches('@'));
                assert!(
                    rows[2..].iter().any(|row| row.ends_with(&name)),
                    "{height}, {open}:\n{drawn}"
                );
            }
        }
    }

    #[test]
    fn moving_through_every_row_always_draws_the_selected_one() {
        let mut app = crowded();
        app.focus = Focus::Navigating;
        let all = app.sidebar_rows();
        assert_eq!(all.len(), 42);
        let there = all.iter().map(|row| (KeyCode::Down, row));
        let back = all.iter().rev().map(|row| (KeyCode::Up, row)).skip(1);
        for (i, (key, row)) in there.chain(back).enumerate() {
            // The first is open already.
            if i > 0 {
                press(&mut app, key);
            }
            assert_eq!(app.current, *row);
            let name = row.trim_start_matches('@');
            for t in [Theme::color(), Theme::plain()] {
                let drawn = buffer(&app, &t, 80, 24);
                let marked: Vec<u16> = (2..22).filter(|y| drawn[(1, *y)].symbol() == "›").collect();
                assert_eq!(marked.len(), 1, "{key:?} to {row}");
                let y = marked[0];
                let words: String = (0..80)
                    .map(|x| drawn[(x, y)].symbol())
                    .take_while(|s| *s != "│" && *s != "├")
                    .collect();
                let drawn_name = words.split_whitespace().last();
                assert_eq!(drawn_name, Some(name), "{key:?} to {row}");
            }
        }
    }

    #[test]
    fn a_narrow_terminal_drops_the_sidebar_and_keeps_the_chat() {
        let mut app = app();
        app.update(posted(1, &message(1, "all", "developer", "bot", "Done.")));
        let text = screen(&app, 60, 20);
        assert!(
            sidebars_edge(&text).is_none() && !text.contains("\n   projects"),
            "{text}"
        );
        assert!(text.contains("# all"), "{text}");
        assert!(
            text.lines()
                .last()
                .unwrap()
                .starts_with("   ⏎ send   esc screens, projects"),
            "how to send and to move stay: {text}"
        );
        assert!(
            text.trim_end().ends_with("● Forge is on"),
            "the state, without the bots: {text}"
        );
        assert!(text.contains("developer"), "{text}");
        assert!(text.contains("Done."), "{text}");
        assert!(text.contains("✢ developer"), "its spark stays: {text}");
    }

    #[test]
    fn a_short_sidebar_gives_each_bot_one_line() {
        let mut app = app();
        let many = (0..9)
            .map(|n| bot(&format!("bot-{n}"), BotStatus::Waiting, None))
            .collect();
        app.update(Msg::Bots(many));
        let text = screen(&app, 120, 24);
        assert!(text.contains("   ✹  bot-8 asking you"), "{text}");
        let tall = screen(&app, 120, 40);
        assert!(tall.contains("   ✹  bot-8  "), "{tall}");
        assert!(tall.contains("      asking you"), "{tall}");
    }

    #[test]
    fn the_sidebar_says_working_or_queued_and_the_run_only_with_details_on() {
        let mut app = app();
        app.update(Msg::Bots(vec![
            bot("developer", BotStatus::Running, Some(3)),
            bot("qa", BotStatus::Queued, Some(4)),
        ]));
        let text = screen(&app, 120, 40);
        assert!(text.contains("      working "), "{text}");
        assert!(text.contains("      queued "), "{text}");
        assert!(!text.contains("run #"), "{text}");
        app.switch_details();
        let text = screen(&app, 120, 40);
        assert!(text.contains("      run #3 "), "{text}");
        assert!(text.contains("      run #4 queued "), "{text}");
    }

    #[test]
    fn the_sidebar_counts_a_bots_waiting_notes() {
        let mut app = app();
        let notes = |mut b: BotInfo, n| {
            b.notes = n;
            b
        };
        app.update(Msg::Bots(vec![
            notes(bot("developer", BotStatus::Running, Some(3)), 2),
            notes(bot("qa", BotStatus::Idle, None), 1),
        ]));
        let text = screen(&app, 120, 40);
        assert!(text.contains("working · 2 notes"), "{text}");
        app.switch_details();
        let text = screen(&app, 120, 40);
        assert!(text.contains("run #3 · 2 notes"), "{text}");
        assert!(
            text.contains("1 note"),
            "an idle bot shows its note: {text}"
        );
    }
}
