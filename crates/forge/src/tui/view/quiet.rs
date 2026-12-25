//! The page of the quiet projects (spec §17.2): the sidebar, then those it
//! leaves out, the last used first with the day each was, and under them
//! what the picked one is about.

use super::ask::WIDEST;
use super::chat::panes;
use super::rows::{Row, paint_targets};
use super::sidebar::sidebar;
use super::text::{day, day_label, tail_cut, wrap};
use super::{Theme, inside};
use crate::tui::app::App;
use crate::tui::spots::{List, Listed, Pane};
use forge::columns::wide;
use forge::text::clean;
use forge_proto::ProjectInfo;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use std::ops::Range;

/// Blank columns before the page's text and after it, as Waiting's.
const PAD: u16 = 2;
/// The picked one's mark; the names follow.
const MARK: u16 = 2;
/// The fewest rows of a cut list that spare one to count the rest.
const COUNTED: usize = 3;

pub(super) fn quiet(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [side, rule, main] = panes(app, area);
    if side.width > 0 {
        sidebar(frame, app, t, [side, rule]);
    }
    let inner = inside(main);
    let inner = Rect {
        width: inner.width.min(WIDEST),
        ..inner
    };
    let pad = usize::from(main.height >= super::ROOMY);
    let height = usize::from(inner.height).saturating_sub(pad);
    let projects: Vec<&ProjectInfo> = app.quiet_projects().collect();
    let Some(picked) = app.quiet_picked() else {
        return;
    };
    let at = projects.iter().position(|p| p.name == picked.name);
    let at = at.unwrap_or(0);
    let about = about(picked, t, inner.width, height / 2);

    let left = height.saturating_sub(about.len()).max(1);
    let counted = projects.len() > left && left >= COUNTED;
    let shown = projects.len().min(left - usize::from(counted));
    let from = app
        .spots
        .top(List::Quiet, at..at + 1, projects.len(), shown);
    let window = from..from + shown;
    let mut rows = vec![Row::blank(); pad];
    rows.extend(projects[window.clone()].iter().map(|project| {
        let picked = project.name == picked.name;
        line(project, picked, inner.width, t)
    }));
    if counted {
        rows.push(rest(&projects, &window, t));
    }
    let list = Rect {
        height: u16::try_from(rows.len()).unwrap_or(u16::MAX),
        ..inner
    };
    app.spots.pane(list.intersection(inner), Pane::List);
    rows.extend(about);
    paint_targets(frame, &app.spots, inner, &rows);
}

/// One of them, and the day it was last used.
fn line(project: &ProjectInfo, picked: bool, width: u16, t: &Theme) -> Row {
    let today = day(jiff::Timestamp::now().as_millisecond());
    let used = day(project.last_at_ms).zip(today);
    let used = used.map_or_else(String::new, |(on, today)| day_label(on, today));
    let room = usize::from(width.saturating_sub(PAD * 2 + MARK));
    let name = tail_cut(&clean(&project.name), room.saturating_sub(wide(&used) + 1));
    let gap = room.saturating_sub(wide(&name) + wide(&used));
    let (mark, style) = if picked {
        ("› ", t.strong)
    } else {
        ("  ", t.text)
    };
    let row = Row::new(
        PAD,
        vec![
            Span::styled(mark, t.accent),
            Span::styled(name, style),
            Span::raw(" ".repeat(gap)),
            Span::styled(used, t.muted),
        ],
    );
    let row = row.on(Listed::Quiet(project.name.clone()));
    if picked {
        row.fill(0, width, t.picked)
    } else {
        row
    }
}

/// How many are above and below the ones `shown`; a click goes on to the
/// next one down, or up from the end.
fn rest(projects: &[&ProjectInfo], shown: &Range<usize>, t: &Theme) -> Row {
    let next = projects.get(shown.end);
    let next = next.unwrap_or(&projects[shown.start.saturating_sub(1)]);
    let counts = super::text::left_out(shown.start, projects.len() - shown.end);
    Row::text(PAD + MARK, counts, t.muted).on(Listed::Quiet(next.name.clone()))
}

/// What `project` is about under a blank row, in `most` rows.
fn about(project: &ProjectInfo, t: &Theme, width: u16, most: usize) -> Vec<Row> {
    if project.about.is_empty() || most < 2 {
        return Vec::new();
    }
    let width = usize::from(width.saturating_sub(PAD * 2)).max(10);
    let lines = wrap(&clean(&project.about), width);
    let lines = super::text::first_lines(lines, most - 1, width);
    let lines = lines.into_iter().map(|line| Row::text(PAD, line, t.text));
    std::iter::once(Row::blank()).chain(lines).collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, screen};
    use crate::tui::app::{App, Msg};
    use crate::tui::mouse::tests::click_on;
    use crate::tui::projects::tests::{listed, project, shop};
    use forge_proto::ProjectInfo;

    /// `count` quiet projects, on their page.
    fn page(count: i64) -> App {
        let mut app = app();
        let quiet = (1..=count).map(|n| ProjectInfo {
            quiet: true,
            about: format!("What number {n} is about.\u{1b}[2J"),
            // 2026-12-01 at noon, and a day more for each.
            last_at_ms: 1_796_126_400_000 + n * 86_400_000,
            ..project(&format!("old-{n}"), &[])
        });
        app.update(listed([shop(&[])].into_iter().chain(quiet).collect()));
        app.go_to_quiet();
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        app
    }

    #[test]
    fn it_lists_the_last_used_first_with_its_day_and_what_the_picked_is_about() {
        let text = screen(&page(3), 80, 24);
        let rows: Vec<&str> = text.lines().skip(2).take(5).collect();
        let name = |row: usize| rows[row].split('│').nth(1).unwrap_or("").trim();
        assert!(name(0).starts_with("› old-3"), "{text}");
        assert!(name(0).ends_with("dec 4"), "{text}");
        assert!(name(1).starts_with("old-2"), "{text}");
        assert_eq!(name(3), "");
        assert_eq!(name(4), "What number 3 is about.", "{text}");
        assert!(text.contains(" › 3 quiet"), "{text}");
        // Without a sidebar it has the whole width.
        assert!(screen(&page(3), 60, 20).contains("\n     › old-3"));
    }

    #[test]
    fn a_click_picks_and_a_second_opens_and_the_count_goes_on() {
        let mut app = page(40);
        let text = screen(&app, 80, 24);
        assert!(text.contains("       ↓ 23 more"), "{text}");
        click_on(&mut app, " more");
        let picked = |app: &App| app.quiet_picked().map(|p| p.name.clone());
        assert_eq!(picked(&app), Some("old-23".into()));
        let text = screen(&app, 80, 24);
        assert!(text.contains("       ↑ 1 more · ↓ 22 more"), "{text}");
        assert_eq!(click_on(&mut app, "old-30"), []);
        assert_eq!(app.current, "all");
        click_on(&mut app, "old-30");
        assert_eq!(app.current, "old-30");
    }
}
