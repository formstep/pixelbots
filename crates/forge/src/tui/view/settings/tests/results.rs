//! What came of `⏎` on a project or an automation, as Settings shows it on
//! its line (card #82): in view whatever the list's length and wherever
//! the page was, on the right line, and gone when it should be.

use super::{on_factory, page_text, press};
use crate::tui::app::{App, Focus, Msg, Screen};
use crate::tui::automations::{AutomationCall, AutomationsMsg};
use crate::tui::mouse::tests::click_on;
use crate::tui::settings::lines::Line;
use crate::tui::settings::lines::tests::automation;
use crate::tui::theme::Theme;
use crate::tui::view::tests::buffer;
use forge_proto::{AutomationList, AutomationSwitch, ProjectInfo};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Modifier;

/// Why an older forged can't change the default.
pub(in crate::tui::view) const OLDER: &str =
    "this forged can't change the default project yet; restart it with `forge daemon restart`";
/// Why nothing was done while forged isn't there.
pub(in crate::tui::view) const UNREACHED: &str =
    "forge: can't reach forged: No such file or directory (os error 2)";

/// The column values start in.
const VALUE: u16 = 31;

fn project(n: usize) -> ProjectInfo {
    ProjectInfo {
        id: format!("project-{n}"),
        path: format!("/code/project-{n}"),
        default: n == 1,
    }
}

/// The factory with 15 projects, the first the default, and 15
/// automations, all on.
pub(in crate::tui::view) fn fifteen_of_each() -> App {
    let mut app = on_factory();
    app.update(Msg::Projects(Ok((1..=15).map(project).collect())));
    let on = |n| automation(&format!("automation-{n}"), AutomationSwitch::On);
    app.update(Msg::Automations(AutomationsMsg::Listed(AutomationList {
        host: Some("erik-mbp".into()),
        here: true,
        this_mac: Some("erik-mbp".into()),
        paused_at_ms: None,
        automations: (1..=15).map(on).collect(),
    })));
    app
}

pub(in crate::tui::view) fn project_line(n: usize) -> Line {
    Line::Project(format!("project-{n}"))
}

pub(in crate::tui::view) fn automation_line(n: usize) -> Line {
    Line::Automation(format!("automation-{n}"))
}

/// `⏎` on `line`, which the keys are put on first.
pub(in crate::tui::view) fn ask(app: &mut App, line: &Line) {
    app.settings.selected = line.clone();
    assert_eq!(press(app, KeyCode::Enter).len(), 1, "asked on {line:?}");
}

/// forged's answer to `⏎` on `line`: done, or `Err` and why not.
pub(in crate::tui::view) fn answer(app: &mut App, line: &Line, came: Result<(), &str>) {
    match (line, came) {
        (Line::Project(id), came) => {
            let now = ProjectInfo {
                id: id.clone(),
                path: format!("/code/{id}"),
                default: true,
            };
            let came = came.map(|()| now).map_err(String::from);
            app.update(Msg::DefaultProject(came));
        }
        (Line::Automation(name), came) => {
            let call = AutomationCall::SwitchOff(name.clone());
            app.update(Msg::Automations(match came {
                Ok(()) => AutomationsMsg::Did(call, format!("{name} is off on this Mac")),
                Err(why) => AutomationsMsg::Failed(call, why.into()),
            }));
        }
        (line, _) => panic!("⏎ on {line:?} has no answer here"),
    }
}

/// A reason of `rows` rows in the value column of 60 columns.
fn long(rows: usize) -> String {
    let words: Vec<String> = (1..=rows)
        .map(|n| format!("part-{n:02}-of-the-reason"))
        .collect();
    words.join(" ")
}

/// A factory with a few of each, and in both parts a result of 30 rows at
/// 60 columns, with the keys on the first line of all.
pub(super) fn tall() -> App {
    let mut app = on_factory();
    for line in [
        Line::Project("docs".into()),
        Line::Automation("review-on-commit".into()),
    ] {
        ask(&mut app, &line);
        answer(&mut app, &line, Err(&long(30)));
    }
    app.settings.selected = Line::default();
    app
}

fn sized(app: &mut App, (width, height): (u16, u16)) {
    app.update(Msg::Resized { width, height });
}

fn cells(drawn: &Buffer, y: u16, from: u16) -> String {
    let row: String = (from..drawn.area.width)
        .map(|x| drawn[(x, y)].symbol())
        .collect();
    row.trim_end().to_string()
}

/// The rows on screen of the line named `name`: its first, and those
/// under it that hold only a value.
fn rows_of(drawn: &Buffer, name: &str) -> Vec<u16> {
    // Under the page is its prompt.
    let body = 2..drawn.area.height - 4;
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
        Line::Project(name) | Line::Automation(name) => name,
        line => panic!("{line:?} has no result"),
    }
}

#[test]
fn the_picked_line_and_its_whole_result_are_on_screen_lit_at_every_size() {
    for size in [(60, 20), (80, 24), (130, 50)] {
        for line in [2, 8, 15]
            .map(project_line)
            .into_iter()
            .chain([1, 8, 15].map(automation_line))
        {
            for failed in [false, true] {
                let mut app = fifteen_of_each();
                sized(&mut app, size);
                ask(&mut app, &line);
                let (came, said) = match (&line, failed) {
                    (Line::Project(id), false) => {
                        (Ok(()), format!("{id} is the default on this Mac now."))
                    }
                    (Line::Project(_), true) => (Err(OLDER), format!("× {OLDER}")),
                    (line, false) => (Ok(()), format!("on {} is off on this Mac", name(line))),
                    (_, true) => (Err(UNREACHED), format!("on × {UNREACHED}")),
                };
                answer(&mut app, &line, came);
                let at = format!("{size:?}, {line:?}, failed: {failed}");
                let on = app.settings_line();
                assert_eq!(value(&app, name(&on)), said, "{at}");

                for theme in [Theme::color(), Theme::plain()] {
                    let drawn = buffer(&app, &theme, size.0, size.1);
                    for y in rows_of(&drawn, name(&on)) {
                        for x in [0, VALUE, size.0 - 1] {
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
    let theme = Theme::color();
    for line in [project_line(8), automation_line(8)] {
        for (came, style) in [(Ok(()), theme.muted), (Err(UNREACHED), theme.bad)] {
            let mut app = fifteen_of_each();
            ask(&mut app, &line);
            answer(&mut app, &line, came);
            let drawn = buffer(&app, &theme, 80, 24);
            let rows = rows_of(&drawn, name(&app.settings_line()));
            let last = *rows.last().expect("its row is on screen");
            assert_eq!(Some(drawn[(VALUE, last)].fg), style.fg, "{line:?}");
        }
    }
}

#[test]
fn a_result_adds_only_the_rows_that_dont_fit_beside_the_name() {
    for (line, came, more) in [
        (project_line(15), Ok(()), 0),
        (project_line(15), Err(OLDER), 1),
        (automation_line(15), Ok(()), 1),
    ] {
        let mut app = fifteen_of_each();
        sized(&mut app, (80, 24));
        // On the same part before and after: its help is counted in both.
        app.settings.selected = line.clone();
        let before = page_text(&app).0.len();
        ask(&mut app, &line);
        answer(&mut app, &line, came);
        let after = page_text(&app).0.len();
        assert_eq!(after, before + more, "{line:?}, {came:?}");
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
    for line in [project_line(15), automation_line(15)] {
        let mut app = clicked_at_the_bottom(&line);
        let placed = app.settings.read;
        press(&mut app, KeyCode::Enter);
        answer(&mut app, &line, Err("no"));
        assert!(value(&app, name(&line)).ends_with("× no"));
        assert_eq!(
            app.settings.read, placed,
            "{line:?}: in view, nothing moves"
        );

        let mut app = clicked_at_the_bottom(&line);
        press(&mut app, KeyCode::Enter);
        // Two of its words fit a row here.
        let why = long(18);
        answer(&mut app, &line, Err(&why));
        assert!(value(&app, name(&line)).ends_with(&why), "{line:?}: whole");
        assert_eq!(app.settings.read, None, "{line:?}: it had to move");
    }
}

#[test]
fn a_page_read_on_past_the_picked_line_stays_when_the_answer_comes() {
    for line in [project_line(8), automation_line(8)] {
        let mut app = fifteen_of_each();
        sized(&mut app, (80, 24));
        ask(&mut app, &line);
        app.settings.read = Some(0);
        answer(&mut app, &line, Err(OLDER));
        assert_eq!(app.settings.read, Some(0), "{line:?}");
    }
}

/// The list may name the new default before the answer comes: the keys go
/// to the old one then, and the page with them.
#[test]
fn a_list_that_moves_the_keys_off_a_clicked_page_takes_the_page_along() {
    let mut app = clicked_at_the_bottom(&project_line(15));
    // Read on a little, so that the first project isn't on screen.
    app.settings.read = app.settings.read.map(|top| top + 4);
    press(&mut app, KeyCode::Enter);
    let listed = (1..=15).map(|n| ProjectInfo {
        default: n == 15,
        ..project(n)
    });
    app.update(Msg::Projects(Ok(listed.collect())));
    assert_eq!(app.settings_line(), project_line(1));
    answer(&mut app, &project_line(15), Ok(()));
    let said = "project-15 is the default on this Mac now.";
    assert_eq!(value(&app, "project-1"), said);
}

/// The rows of a result that goes on `⏎` don't take the line you pressed
/// it on off the screen.
#[test]
fn a_result_that_goes_above_a_clicked_line_leaves_that_line_on_screen() {
    for [above, line] in [
        [project_line(3), project_line(9)],
        [automation_line(3), automation_line(9)],
    ] {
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
        assert!(crate::tui::view::settings_picked_shown(&app), "{line:?}");
        answer(&mut app, &line, Err("no"));
        assert!(value(&app, name(&line)).ends_with("× no"), "{line:?}");
    }
}

#[test]
fn a_failure_and_a_switch_stand_where_you_asked_though_the_keys_moved_on() {
    for (line, came, said) in [
        (project_line(8), Err(OLDER), format!("× {OLDER}")),
        (
            automation_line(8),
            Ok(()),
            "on automation-8 is off on this Mac".into(),
        ),
        (automation_line(8), Err("no"), "on × no".into()),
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
fn a_new_default_stands_on_the_project_the_keys_are_on_or_on_its_own_row() {
    let said = "project-8 is the default on this Mac now.";
    for (moved_to, on, shown) in [
        (project_line(8), "project-1", said.to_string()),
        (project_line(10), "project-10", said.to_string()),
        (automation_line(1), "project-8", format!("default {said}")),
    ] {
        let mut app = fifteen_of_each();
        sized(&mut app, (130, 60));
        ask(&mut app, &project_line(8));
        app.settings.selected = moved_to.clone();
        answer(&mut app, &project_line(8), Ok(()));
        assert_eq!(value(&app, on), shown, "the keys on {moved_to:?}");
        let (page, _) = page_text(&app);
        let times = page.iter().filter(|r| r.contains(said)).count();
        assert_eq!(times, 1, "once: {page:?}");
    }
}

#[test]
fn a_result_stays_until_the_next_enter_in_its_part_or_until_settings_opens() {
    let results = || {
        let mut app = fifteen_of_each();
        sized(&mut app, (130, 62));
        for line in [project_line(8), automation_line(8)] {
            ask(&mut app, &line);
            answer(&mut app, &line, Err("no"));
        }
        app
    };
    let shown = |app: &App| ["project-8", "automation-8"].map(|n| value(app, n).ends_with("× no"));
    let mut app = results();
    assert_eq!(shown(&app), [true, true], "each part keeps its own");
    for key in [KeyCode::Up, KeyCode::Up, KeyCode::Down, KeyCode::Down] {
        press(&mut app, key);
        assert_eq!(shown(&app), [true, true], "{key:?} moves only the keys");
    }
    for key in [KeyCode::Enter, KeyCode::Char(' ')] {
        for (line, left) in [
            (project_line(3), [false, true]),
            (automation_line(3), [true, false]),
        ] {
            let mut app = results();
            app.settings.selected = line.clone();
            press(&mut app, key);
            assert_eq!(shown(&app), left, "{key:?} on {line:?}");
        }
    }
    app.show(Screen::Settings, Focus::Within);
    assert_eq!(shown(&app), [false, false], "opened again");
}

#[test]
fn only_what_came_of_a_switch_shows_in_settings() {
    let mut app = fifteen_of_each();
    sized(&mut app, (130, 60));
    ask(&mut app, &automation_line(8));
    answer(&mut app, &automation_line(8), Ok(()));
    let before = page_text(&app).0;
    for call in [
        AutomationCall::RunNow("automation-8".into()),
        AutomationCall::PauseAll,
        AutomationCall::ResumeAll,
    ] {
        let did = AutomationsMsg::Did(call.clone(), "done elsewhere".into());
        app.update(Msg::Automations(did));
        assert_eq!(page_text(&app).0, before, "{call:?} done");
        let failed = AutomationsMsg::Failed(call.clone(), "not done".into());
        app.update(Msg::Automations(failed));
        assert_eq!(page_text(&app).0, before, "{call:?} failed");
    }
}

#[test]
fn a_result_taller_than_the_screen_is_read_to_its_end_with_down() {
    for line in [project_line(8), automation_line(8), automation_line(15)] {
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
fn a_result_stands_under_a_long_name_and_after_the_folder() {
    let id = "a-project-with-a-name-over-26-cells";
    let mut app = fifteen_of_each();
    sized(&mut app, (80, 24));
    let mut listed: Vec<ProjectInfo> = (1..=3).map(project).collect();
    listed[1].id = id.into();
    listed[1].path = "/code/long".into();
    app.update(Msg::Projects(Ok(listed)));
    let line = Line::Project(id.into());
    ask(&mut app, &line);
    answer(&mut app, &line, Err("line one\nline two"));
    let value_rows = |app: &App| -> Vec<String> {
        let drawn = buffer(app, &Theme::plain(), 80, 24);
        let rows = rows_of(&drawn, id).into_iter().skip(1);
        rows.map(|y| cells(&drawn, y, 0).trim_start().to_string())
            .collect()
    };
    assert_eq!(value_rows(&app), ["× line one", "line two"]);
    app.switch_details_of(Screen::Settings);
    assert_eq!(value_rows(&app), ["/code/long", "× line one", "line two"]);
}
