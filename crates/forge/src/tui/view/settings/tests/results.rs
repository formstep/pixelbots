//! What came of `⏎` on a routine, as Settings shows it on its line
//! (card #82): in view whatever the list's length and wherever the page
//! was, on the right line, and gone when it should be.

use super::{on_factory, page_text, press};
use crate::tui::app::{App, Focus, Msg, Screen};
use crate::tui::mouse::tests::click_on;
use crate::tui::routines::{RoutineCall, RoutinesMsg};
use crate::tui::settings::lines::Line;
use crate::tui::settings::lines::tests::{project, routine};
use crate::tui::theme::Theme;
use crate::tui::view::tests::buffer;
use forge_proto::{RoutineList, RoutineSwitch};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Modifier;

/// Why nothing was done while forged isn't there.
pub(in crate::tui::view) const UNREACHED: &str =
    "forge: can't reach forged: No such file or directory (os error 2)";

/// The column values start in.
const VALUE: u16 = 31;

/// The factory with 15 projects and 15 routines, all on.
pub(in crate::tui::view) fn fifteen_of_each() -> App {
    let mut app = on_factory();
    let projects = (1..=15).map(|n| project(&format!("project-{n}"), n == 1));
    app.update(Msg::Projects(Ok(projects.collect())));
    let on = |n| routine(&format!("routine-{n}"), RoutineSwitch::On);
    app.update(Msg::Routines(RoutinesMsg::Listed(RoutineList {
        host: Some("erik-mbp".into()),
        here: true,
        this_mac: Some("erik-mbp".into()),
        paused_at_ms: None,
        routines: (1..=15).map(on).collect(),
    })));
    app
}

pub(in crate::tui::view) fn routine_line(n: usize) -> Line {
    Line::Routine(format!("routine-{n}"))
}

/// `⏎` on `line`, which the keys are put on first.
pub(in crate::tui::view) fn ask(app: &mut App, line: &Line) {
    app.settings.selected = line.clone();
    assert_eq!(press(app, KeyCode::Enter).len(), 1, "asked on {line:?}");
}

/// forged's answer to `⏎` on `line`: done, or `Err` and why not.
pub(in crate::tui::view) fn answer(app: &mut App, line: &Line, came: Result<(), &str>) {
    let call = RoutineCall::SwitchOff(name(line).to_string());
    app.update(Msg::Routines(match came {
        Ok(()) => RoutinesMsg::Did(call, format!("{} is off on this Mac", name(line))),
        Err(why) => RoutinesMsg::Failed(call, why.into()),
    }));
}

/// A reason of `rows` rows in the value column of 60 columns.
fn long(rows: usize) -> String {
    let words: Vec<String> = (1..=rows)
        .map(|n| format!("part-{n:02}-of-the-reason"))
        .collect();
    words.join(" ")
}

/// A factory with a few of each, and a result of 30 rows at 60 columns,
/// with the keys on the first line of all.
pub(super) fn tall() -> App {
    let mut app = on_factory();
    let line = Line::Routine("review-on-commit".into());
    ask(&mut app, &line);
    answer(&mut app, &line, Err(&long(30)));
    app.settings.selected = Line::default();
    app
}

fn sized(app: &mut App, (width, height): (u16, u16)) {
    app.update(Msg::Resized { width, height });
}

/// Where the page starts: beside the sidebar and its edge, where there's
/// room for them, else under the header.
fn page(drawn: &Buffer) -> (u16, u16) {
    if drawn.area.width < 110 {
        (0, 2)
    } else {
        (30, 0)
    }
}

/// Row `y` of the page, from its column `from`.
fn cells(drawn: &Buffer, y: u16, from: u16) -> String {
    let row: String = (page(drawn).0 + from..drawn.area.width)
        .map(|x| drawn[(x, y)].symbol())
        .collect();
    row.trim_end().to_string()
}

/// The rows on screen of the line named `name`: its first, and those
/// under it that hold only a value.
fn rows_of(drawn: &Buffer, name: &str) -> Vec<u16> {
    // Under the page is its prompt.
    let body = page(drawn).1..drawn.area.height - 4;
    let named = |y: &u16| {
        let row = cells(drawn, *y, 3);
        row == name || row.starts_with(&format!("{name}  "))
    };
    let Some(first) = body.clone().find(named) else {
        return Vec::new();
    };
    let value_only = |y: &u16| {
        let row = cells(drawn, *y, 0);
        row.len() - row.trim_start().len() == usize::from(VALUE)
    };
    let more = (first + 1..body.end).take_while(value_only);
    std::iter::once(first).chain(more).collect()
}

/// The value the line named `name` shows on screen, its rows joined.
fn value(app: &App, name: &str) -> String {
    let drawn = buffer(app, &Theme::plain(), app.panes.width, app.panes.height);
    let rows = rows_of(&drawn, name).into_iter();
    let rows: Vec<String> = rows.map(|y| cells(&drawn, y, VALUE)).collect();
    rows.join(" ").trim().to_string()
}

fn name(line: &Line) -> &str {
    match line {
        Line::Routine(name) => name,
        line => panic!("{line:?} has no result"),
    }
}

#[test]
fn the_picked_line_and_its_whole_result_are_on_screen_lit_at_every_size() {
    for size in [(60, 20), (80, 24), (130, 50)] {
        for line in [1, 8, 15].map(routine_line) {
            for failed in [false, true] {
                let mut app = fifteen_of_each();
                sized(&mut app, size);
                ask(&mut app, &line);
                let (came, said) = if failed {
                    (Err(UNREACHED), format!("on × {UNREACHED}"))
                } else {
                    (Ok(()), format!("on {} is off on this Mac", name(&line)))
                };
                answer(&mut app, &line, came);
                let at = format!("{size:?}, {line:?}, failed: {failed}");
                let on = app.settings_line();
                assert_eq!(value(&app, name(&on)), said, "{at}");

                for theme in [Theme::color(), Theme::plain()] {
                    let drawn = buffer(&app, &theme, size.0, size.1);
                    for y in rows_of(&drawn, name(&on)) {
                        let left = page(&drawn).0;
                        for x in [left, left + VALUE, size.0 - 1] {
                            let cell = &drawn[(x, y)];
                            let lit = theme.picked.bg.is_some_and(|bg| cell.bg == bg)
                                || cell.modifier.contains(Modifier::REVERSED);
                            assert!(lit, "{at}: row {y}, column {x} isn't lit");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_failure_is_coral_and_what_worked_is_muted() {
    let (theme, line) = (Theme::color(), routine_line(8));
    for (came, style) in [(Ok(()), theme.muted), (Err(UNREACHED), theme.bad)] {
        let mut app = fifteen_of_each();
        ask(&mut app, &line);
        answer(&mut app, &line, came);
        let drawn = buffer(&app, &theme, 80, 24);
        let rows = rows_of(&drawn, name(&app.settings_line()));
        let last = *rows.last().expect("its row is on screen");
        assert_eq!(Some(drawn[(VALUE, last)].fg), style.fg, "{came:?}");
    }
}

#[test]
fn a_result_adds_only_the_rows_it_takes() {
    let line = routine_line(15);
    for (came, more) in [(Ok(()), 1), (Err(UNREACHED), 2)] {
        let mut app = fifteen_of_each();
        sized(&mut app, (80, 24));
        // On the same part before and after: its help is counted in both.
        app.settings.selected = line.clone();
        let before = page_text(&app).0.len();
        ask(&mut app, &line);
        answer(&mut app, &line, came);
        let after = page_text(&app).0.len();
        assert_eq!(after, before + more, "{came:?}");
    }
}

/// `line` clicked where it stood on the page's last row, at 80×24.
fn clicked_at_the_bottom(line: &Line) -> App {
    let mut app = fifteen_of_each();
    sized(&mut app, (80, 24));
    app.settings.selected = line.clone();
    let (rows, _) = page_text(&app);
    let at = rows.iter().position(|r| {
        let row = r.trim_start();
        row == name(line) || row.starts_with(&format!("{}  ", name(line)))
    });
    let last = usize::from(crate::tui::view::page(&app).height) - 1;
    app.settings.read = at.map(|at| at - last);
    click_on(&mut app, name(line));
    assert_eq!(app.settings_line(), *line);
    assert!(app.settings.read.is_some(), "the click placed the page");
    app
}

#[test]
fn after_a_click_the_page_moves_only_if_the_result_isnt_whole_on_it() {
    // Two of the long one's words fit a row here.
    let (line, long) = (routine_line(15), long(18));
    for (why, moves) in [("no", false), (long.as_str(), true)] {
        let mut app = clicked_at_the_bottom(&line);
        if !moves {
            // Room for the one row more.
            app.settings.read = app.settings.read.map(|top| top + 1);
        }
        let placed = app.settings.read;
        press(&mut app, KeyCode::Enter);
        answer(&mut app, &line, Err(why));
        assert!(value(&app, name(&line)).ends_with(why), "{why}: whole");
        assert_eq!(app.settings.read, placed.filter(|_| !moves), "{why}");
    }
}

#[test]
fn a_page_read_on_past_the_picked_line_stays_when_the_answer_comes() {
    let (mut app, line) = (fifteen_of_each(), routine_line(8));
    sized(&mut app, (80, 24));
    ask(&mut app, &line);
    app.settings.read = Some(0);
    answer(&mut app, &line, Err(UNREACHED));
    assert_eq!(app.settings.read, Some(0));
}

/// The rows of a result that goes on `⏎` don't take the line you pressed
/// it on off the screen.
#[test]
fn a_result_that_goes_above_a_clicked_line_leaves_that_line_on_screen() {
    let (above, line) = (routine_line(3), routine_line(9));
    let mut app = fifteen_of_each();
    sized(&mut app, (80, 24));
    ask(&mut app, &above);
    answer(&mut app, &above, Err(&long(12)));
    app.settings.selected = line.clone();
    let (rows, _) = page_text(&app);
    app.settings.read = rows
        .iter()
        .position(|r| r.trim_start().starts_with(name(&line)));
    assert!(crate::tui::view::settings_picked_shown(&app));
    press(&mut app, KeyCode::Enter);
    assert!(crate::tui::view::settings_picked_shown(&app));
    answer(&mut app, &line, Err("no"));
    assert!(value(&app, name(&line)).ends_with("× no"));
}

#[test]
fn a_failure_and_a_switch_stand_where_you_asked_though_the_keys_moved_on() {
    let line = routine_line(8);
    for (came, said) in [
        (Ok(()), "on routine-8 is off on this Mac"),
        (Err("no"), "on × no"),
    ] {
        let mut app = fifteen_of_each();
        sized(&mut app, (80, 24));
        ask(&mut app, &line);
        press(&mut app, KeyCode::Down);
        let on = app.settings_line();
        assert_ne!(on, line);
        answer(&mut app, &line, came);
        assert_eq!(app.settings_line(), on, "the keys stay");
        assert_eq!(value(&app, name(&line)), said);
        assert!(!value(&app, name(&on)).contains(' '), "not on {on:?}");
    }
}

#[test]
fn a_result_stays_until_the_next_enter_in_its_part_or_until_settings_opens() {
    let result = || {
        let mut app = fifteen_of_each();
        sized(&mut app, (130, 62));
        ask(&mut app, &routine_line(8));
        answer(&mut app, &routine_line(8), Err("no"));
        app
    };
    let shown = |app: &App| value(app, "routine-8").ends_with("× no");
    let mut app = result();
    assert!(shown(&app));
    for key in [KeyCode::Up, KeyCode::Up, KeyCode::Down, KeyCode::Down] {
        press(&mut app, key);
        assert!(shown(&app), "{key:?} moves only the keys");
    }
    for key in [KeyCode::Enter, KeyCode::Char(' ')] {
        for (line, stays) in [(Line::default(), true), (routine_line(3), false)] {
            let mut app = result();
            app.settings.selected = line.clone();
            press(&mut app, key);
            assert_eq!(shown(&app), stays, "{key:?} on {line:?}");
        }
    }
    app.show(Screen::Settings, Focus::Within);
    assert!(!shown(&app), "opened again");
}

#[test]
fn only_what_came_of_a_switch_shows_in_settings() {
    let mut app = fifteen_of_each();
    sized(&mut app, (130, 60));
    ask(&mut app, &routine_line(8));
    answer(&mut app, &routine_line(8), Ok(()));
    let before = page_text(&app).0;
    for call in [
        RoutineCall::RunNow("routine-8".into()),
        RoutineCall::PauseAll,
        RoutineCall::ResumeAll,
    ] {
        let did = RoutinesMsg::Did(call.clone(), "done elsewhere".into());
        app.update(Msg::Routines(did));
        assert_eq!(page_text(&app).0, before, "{call:?} done");
        let failed = RoutinesMsg::Failed(call.clone(), "not done".into());
        app.update(Msg::Routines(failed));
        assert_eq!(page_text(&app).0, before, "{call:?} failed");
    }
}

#[test]
fn a_result_taller_than_the_screen_is_read_to_its_end_with_down() {
    for line in [routine_line(8), routine_line(15)] {
        let mut app = fifteen_of_each();
        sized(&mut app, (60, 20));
        ask(&mut app, &line);
        answer(&mut app, &line, Err(&long(20)));
        let drawn = buffer(&app, &Theme::plain(), 60, 20);
        assert_eq!(rows_of(&drawn, name(&line))[0], 2, "on the top row");
        let mut read = String::new();
        for _ in 0..3 {
            let (page, on_screen) = page_text(&app);
            read.push_str(&page[on_screen].join("\n"));
            press(&mut app, KeyCode::Down);
        }
        for part in long(20).split(' ') {
            assert!(read.contains(part), "{line:?}: {part} never shown");
        }
    }
}

#[test]
fn a_result_stands_under_a_long_name_and_after_its_switch() {
    let name = "a-routine-with-a-name-over-26-cells";
    let mut app = fifteen_of_each();
    sized(&mut app, (80, 24));
    let list = app.routines.list.as_mut().expect("listed");
    list.routines[1].name = name.into();
    let line = Line::Routine(name.into());
    ask(&mut app, &line);
    answer(&mut app, &line, Err("line one\nline two"));
    let drawn = buffer(&app, &Theme::plain(), 80, 24);
    let rows = rows_of(&drawn, name).into_iter().skip(1);
    let rows: Vec<String> = rows
        .map(|y| cells(&drawn, y, 0).trim_start().to_string())
        .collect();
    assert_eq!(rows, ["on", "× line one", "line two"]);
}
