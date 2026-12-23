//! What came of a key on the automations tab (card #88): of `space` or `r`
//! under the line of the automation it's about, and what's about all of
//! them held above the list; on screen whatever the list's length and
//! whichever line is picked, and gone when it should be.

use crate::tui::app::{App, Effect, Focus, Msg, RunsTab, Screen};
use crate::tui::automations::{AutomationCall, AutomationsMsg};
use crate::tui::keys::tests::{press, run};
use crate::tui::mouse::tests::click_on;
use crate::tui::settings::lines::Line;
use crate::tui::settings::lines::tests::automation;
use crate::tui::theme::Theme;
use crate::tui::view::tests::{app, buffer};
use forge_proto::{
    AutomationFire, AutomationList, AutomationSwitch, AutomationsPaused, FireOutcome, FiredRun,
    RunStatus,
};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Modifier;

/// Why nothing was done while forged isn't there.
pub(in crate::tui::view) const UNREACHED: &str =
    "forge: can't reach forged: No such file or directory (os error 2)";

/// The column a result starts in.
const FROM: u16 = 25;
const SIZES: [(u16, u16); 3] = [(60, 20), (80, 24), (130, 50)];

pub(in crate::tui::view) fn name(n: usize) -> String {
    format!("automation-{n}")
}

/// What last happened to each automation, now.
pub(in crate::tui::view) fn fired() -> AutomationFire {
    AutomationFire {
        event: "commit c41e7a2".into(),
        outcome: FireOutcome::Started,
        run: Some(FiredRun {
            number: 17,
            status: RunStatus::Completed,
        }),
        workflow_run: None,
        fired_at_ms: jiff::Timestamp::now().as_millisecond(),
    }
}

/// 15 automations started by a commit, all on.
fn listed() -> AutomationList {
    let on = |n| {
        let mut on = automation(&name(n), AutomationSwitch::On);
        on.last = Some(fired());
        on
    };
    AutomationList {
        host: Some("erik-mbp".into()),
        here: true,
        this_mac: Some("erik-mbp".into()),
        paused_at_ms: None,
        automations: (1..=15).map(on).collect(),
    }
}

/// The tab in a terminal `size` big, with the keys on number `picked` of
/// 15 automations.
pub(in crate::tui::view) fn fifteen((width, height): (u16, u16), picked: usize) -> App {
    let mut app = app();
    app.update(Msg::Resized { width, height });
    app.runs_tab = RunsTab::Automations;
    app.show(Screen::Runs, Focus::Within);
    list(&mut app, |_| {});
    app.automations.pick(&name(picked));
    // As it's drawn before a key is pressed on it.
    pane(&app);
    app
}

/// Lists the automations again, after `change`.
pub(in crate::tui::view) fn list(app: &mut App, change: impl FnOnce(&mut AutomationList)) {
    let mut list = app.automations.list.clone().unwrap_or_else(listed);
    change(&mut list);
    app.update(Msg::Automations(AutomationsMsg::Listed(list)));
}

pub(in crate::tui::view) fn did(app: &mut App, call: AutomationCall, note: &str) {
    app.update(Msg::Automations(AutomationsMsg::Did(call, note.into())));
}

pub(in crate::tui::view) fn failed(app: &mut App, call: AutomationCall, why: &str) {
    app.update(Msg::Automations(AutomationsMsg::Failed(call, why.into())));
}

/// `/automate pause-all` done, and the list as it's loaded again.
pub(in crate::tui::view) fn pause(app: &mut App) {
    let note = forge::automations::paused(&AutomationsPaused {
        under_way: Vec::new(),
        workflow_runs: Vec::new(),
    });
    did(app, AutomationCall::PauseAll, &note);
    list(app, |l| l.paused_at_ms = Some(5));
}

fn off(n: usize) -> AutomationCall {
    AutomationCall::SwitchOff(name(n))
}

/// A reason of `rows` rows at 60 columns, under a line or above the list.
fn long(rows: usize) -> String {
    let words: Vec<String> = (1..=rows)
        .map(|n| format!("part-{n:02}-of-a-longer-reason"))
        .collect();
    words.join("\n")
}

/// The width of the list's pane: all of the screen, or beside the detail.
fn across(drawn: &Buffer) -> u16 {
    if drawn.area.width >= 110 {
        60
    } else {
        drawn.area.width
    }
}

/// The rows of the list's pane, the first under the tabs.
fn rows(app: &App, theme: &Theme) -> (Buffer, u16, Vec<String>) {
    let drawn = buffer(app, theme, app.panes.width, app.panes.height);
    let first = if app.panes.height >= 34 { 6 } else { 4 };
    let row = |y| -> String {
        let cells = (0..across(&drawn)).map(|x| drawn[(x, y)].symbol());
        cells.collect::<String>().trim_end().to_string()
    };
    let body = (first..app.panes.height - 2).map(row);
    let rows = body.take_while(|row| !row.starts_with('─')).collect();
    (drawn, first, rows)
}

fn pane(app: &App) -> Vec<String> {
    rows(app, &Theme::plain()).2
}

/// The list's pane in words, however they wrapped.
fn words(app: &App) -> String {
    let rows = pane(app).join(" ");
    rows.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where the line of automation `n` stands in `pane`, and how many rows
/// under it are its result.
fn own(pane: &[String], n: usize) -> Option<(usize, usize)> {
    let starts = format!("{} ", name(n));
    let at = pane
        .iter()
        .position(|row| row.get(3..).is_some_and(|r| r.starts_with(&starts)))
        .or_else(|| {
            // `›` takes more bytes than the blank it stands for.
            let picked = format!(" › {starts}");
            pane.iter().position(|row| row.starts_with(&picked))
        })?;
    let blank = |row: &&String| row.len() - row.trim_start().len() == usize::from(FROM);
    Some((at, pane[at + 1..].iter().take_while(blank).count()))
}

/// The result under the line of automation `n`, its rows joined.
fn result(app: &App, n: usize) -> Option<String> {
    let pane = pane(app);
    let (at, more) = own(&pane, n)?;
    let rows = pane[at + 1..=at + more].iter().map(|row| row.trim());
    Some(rows.collect::<Vec<_>>().join(" "))
}

/// Whether row `y` of the pane is lit from edge to edge.
fn lit(drawn: &Buffer, theme: &Theme, y: u16) -> bool {
    (0..across(drawn)).all(|x| {
        let cell = &drawn[(x, y)];
        theme.picked.bg.is_some_and(|bg| cell.bg == bg)
            || cell.modifier.contains(Modifier::REVERSED)
    })
}

#[test]
fn the_picked_line_and_its_whole_result_are_on_screen_lit_at_every_size() {
    for size in SIZES {
        for n in [1, 8, 15] {
            for (call, came, said) in [
                (off(n), Ok("it is off on this Mac"), "it is off on this Mac"),
                (
                    AutomationCall::RunNow(name(n)),
                    Ok("reviewer started as run #212"),
                    "reviewer started as run #212",
                ),
                (off(n), Err(UNREACHED), &format!("× {UNREACHED}")),
            ] {
                let mut app = fifteen(size, n);
                match came {
                    Ok(note) => did(&mut app, call, note),
                    Err(why) => failed(&mut app, call, why),
                }
                let at = format!("{size:?}, {n}, {came:?}");
                assert_eq!(result(&app, n).as_deref(), Some(said), "{at}");
                for theme in [Theme::color(), Theme::plain()] {
                    let (drawn, first, pane) = rows(&app, &theme);
                    let (line, more) = own(&pane, n).expect("on screen");
                    let ys = (first..).zip(0..pane.len());
                    for (y, row) in ys {
                        let its = (line..=line + more).contains(&row);
                        assert_eq!(lit(&drawn, &theme, y), its, "{at}: row {row}");
                    }
                    let y = first + u16::try_from(line + more).expect("a row");
                    let style = if came.is_ok() { theme.muted } else { theme.bad };
                    let fg = style.fg.unwrap_or_default();
                    assert_eq!(drawn[(FROM, y)].fg, fg, "{at}: its color");
                }
            }
        }
    }
}

#[test]
fn a_one_row_result_adds_one_row() {
    let mut app = fifteen((130, 50), 15);
    let before = pane(&app).iter().filter(|r| !r.is_empty()).count();
    did(&mut app, off(8), "automation-8 is off on this Mac");
    let after = pane(&app).iter().filter(|r| !r.is_empty()).count();
    assert_eq!(after, before + 1);
}

#[test]
fn the_pane_grows_for_a_long_reason_and_leaves_the_rule_its_row() {
    // Under the tabs are 14 rows at 60×22, and half of them are the list's.
    for n in [1, 8, 15] {
        let mut app = fifteen((60, 22), n);
        assert_eq!(pane(&app).len(), 7);
        failed(&mut app, off(n), &long(6));
        let said = format!("× {}", long(6).replace('\n', " "));
        assert_eq!(result(&app, n), Some(said), "{n}");
        let shown = pane(&app);
        assert_eq!(shown.len(), 8, "one above, the line and six rows");
        assert_eq!(own(&shown, n), Some((1, 6)), "{n}");
    }
}

/// It says that it's cut, on a row lit like the ones above it; one that
/// just fits is whole.
#[test]
fn a_reason_taller_than_the_pane_ends_in_an_ellipsis() {
    for n in [1, 8, 15] {
        let mut app = fifteen((60, 22), n);
        failed(&mut app, off(n), &long(40));
        for theme in [Theme::color(), Theme::plain()] {
            let (drawn, first, shown) = rows(&app, &theme);
            assert_eq!(shown.len(), 13, "all but the rule's row");
            assert_eq!(own(&shown, n), Some((0, 12)), "its line first");
            assert!(shown[11].ends_with("part-11-of-a-longer-reason"), "{n}");
            assert_eq!(shown[12].trim(), "…", "{n}");
            assert!((first..first + 13).all(|y| lit(&drawn, &theme, y)), "{n}");
            let fg = theme.muted.fg.unwrap_or_default();
            assert_eq!(drawn[(FROM, first + 12)].fg, fg, "{n}");
        }
        app.focus = Focus::Navigating;
        click_on(&mut app, "   …");
        assert!(app.focus == Focus::Within, "the list has the keys");

        failed(&mut app, off(n), &long(12));
        let shown = pane(&app);
        assert!(shown[12].ends_with("part-12-of-a-longer-reason"), "{n}");
    }
}

/// With a single row for the list, the line picked is worth more than
/// that its result is cut.
#[test]
fn a_pane_of_one_row_shows_the_picked_line() {
    let mut app = fifteen((60, 22), 15);
    failed(&mut app, off(15), &long(3));
    app.update(Msg::Resized {
        width: 60,
        height: 10,
    });
    assert_eq!(own(&pane(&app), 15), Some((0, 0)), "{:?}", pane(&app));
}

/// What's about all of them is in view, and the picked line too.
fn assert_held(app: &App, said: &str, at: &str) {
    let shown = words(app);
    assert!(shown.starts_with(said), "{at}: {shown}");
    assert!(own(&pane(app), 15).is_some(), "{at}: {shown}");
}

#[test]
fn what_is_about_all_of_them_stands_above_the_list_whatever_is_picked() {
    for size in SIZES {
        let mut app = fifteen(size, 15);
        pause(&mut app);
        let told = "No automation starts anything until you let them again (`resume-all`).";
        assert_held(&app, told, "paused");
        assert!(!words(&app).contains("None starts"), "it says the same");
        press(&mut app, KeyCode::Down);
        let none = "None starts anything here: paused, all of them, until you let them start \
                    again.";
        assert_held(&app, none, "the next key");
        assert!(!words(&app).contains(told));

        did(&mut app, AutomationCall::ResumeAll, "They start again.");
        list(&mut app, |l| l.paused_at_ms = None);
        assert_held(&app, "They start again.", "resumed");
        assert!(!words(&app).contains("None starts"), "resumed");

        failed(&mut app, AutomationCall::PauseAll, "forge: no");
        assert_held(&app, "× forge: no", "not paused");
        press(&mut app, KeyCode::Down);
        failed(&mut app, AutomationCall::Load, "forge: broken");
        assert_held(&app, "× forge: broken", "unreadable");
    }
}

#[test]
fn a_pause_that_worked_leaves_other_reasons_none_starts() {
    let mut app = fifteen((80, 24), 15);
    let none = "None starts anything here: they run on kari-mbp";
    did(&mut app, AutomationCall::PauseAll, "All paused.");
    list(&mut app, |l| {
        l.host = Some("kari-mbp".into());
        l.here = false;
    });
    assert_held(
        &app,
        &format!("All paused. {none}"),
        "not paused in the list",
    );
    failed(&mut app, AutomationCall::PauseAll, "no");
    list(&mut app, |l| l.paused_at_ms = Some(5));
    assert_held(&app, "× no None starts anything here: paused", "it failed");
}

#[test]
fn what_is_held_stands_in_order_with_one_blank_row_after() {
    let mut app = fifteen((80, 24), 15);
    failed(&mut app, AutomationCall::ResumeAll, "not resumed");
    list(&mut app, |l| l.paused_at_ms = Some(5));
    failed(&mut app, AutomationCall::Load, "not listed");
    let shown = pane(&app);
    let held = [
        "   × not listed",
        "   × not resumed",
        "   None starts anything here: paused, all of them, until you let them start",
        "   again.",
        "",
    ];
    assert_eq!(shown[..5], held);
    assert!(!shown[5].is_empty(), "one blank row");
    let theme = Theme::color();
    let (drawn, first, _) = rows(&app, &theme);
    let colors = [0, 1, 2].map(|y| Some(drawn[(3, first + y)].fg));
    assert_eq!(colors, [theme.bad.fg, theme.bad.fg, theme.accent.fg]);
}

/// With no room for both, what's held gives way: no key acts on a line
/// you can't see.
#[test]
fn what_is_held_never_takes_the_picked_lines_rows() {
    let mut app = fifteen((60, 22), 15);
    failed(&mut app, off(15), &long(3));
    failed(&mut app, AutomationCall::Load, &long(30));
    let shown = pane(&app);
    assert_eq!(shown.len(), 13);
    assert_eq!(own(&shown, 15), Some((9, 3)), "{shown:?}");
    assert_eq!(shown[8], "   …", "it says it's cut");
    assert!(shown[7].contains("part-08"), "{shown:?}");

    // With no list there's no line to leave room for.
    let mut app = fifteen((60, 22), 15);
    app.automations.list = None;
    failed(&mut app, AutomationCall::Load, &long(30));
    let shown = pane(&app);
    assert_eq!((shown.len(), shown[12].as_str()), (13, "   …"));
}

/// Automation 8 switched off with the keys on it, and `said` of it.
fn on_eight() -> App {
    let mut app = fifteen((130, 50), 8);
    failed(&mut app, off(8), "no");
    assert_eq!(result(&app, 8).as_deref(), Some("× no"));
    app
}

#[test]
fn a_result_stays_until_the_next_space_or_r() {
    let mut app = on_eight();
    for key in [KeyCode::Up, KeyCode::Down, KeyCode::Down, KeyCode::Esc] {
        press(&mut app, key);
        assert_eq!(result(&app, 8).as_deref(), Some("× no"), "{key:?}");
    }
    list(&mut app, |_| {});
    assert_eq!(result(&app, 8).as_deref(), Some("× no"), "listed again");

    for key in [KeyCode::Char(' '), KeyCode::Char('r')] {
        for moved in [false, true] {
            let mut app = on_eight();
            if moved {
                press(&mut app, KeyCode::Down);
            }
            assert_eq!(press(&mut app, key).len(), 1, "it asks");
            assert_eq!(result(&app, 8).as_deref(), Some(""), "{key:?}, {moved}");
        }
    }
}

type Opens = fn(&mut App) -> Vec<Effect>;

#[test]
fn a_result_goes_when_the_tab_opens_and_what_is_about_all_does_not() {
    let opens: [(&str, Opens); 3] = [
        ("the screen", |app| app.show(Screen::Runs, Focus::Within)),
        ("the tab", |app| app.show_runs_tab(RunsTab::Automations)),
        ("/automations", App::open_automations),
    ];
    for (how, open) in opens {
        let mut app = on_eight();
        open(&mut app);
        assert_eq!(result(&app, 8).as_deref(), Some(""), "{how}");

        did(&mut app, AutomationCall::ResumeAll, "They start again.");
        open(&mut app);
        assert!(words(&app).starts_with("They start again."), "{how}");
        press(&mut app, KeyCode::Down);
        assert!(!words(&app).contains("They start again."), "{how}");
    }
}

#[test]
fn a_switch_in_settings_ends_a_result_here() {
    let mut app = on_eight();
    app.show(Screen::Settings, Focus::Within);
    app.settings.selected = Line::Automation(name(3));
    assert_eq!(press(&mut app, KeyCode::Enter).len(), 1, "it asks");
    app.show(Screen::Runs, Focus::Within);
    assert_eq!(result(&app, 8).as_deref(), Some(""));
}

#[test]
fn a_late_answer_stands_where_you_asked_and_the_keys_stay() {
    let mut app = fifteen((80, 24), 8);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Down);
    did(&mut app, off(8), "automation-8 is off on this Mac");
    let current = app.automations.current().map(|a| a.name.clone());
    assert_eq!(current, Some(name(9)));
    let said = "automation-8 is off on this Mac";
    assert_eq!(result(&app, 8).as_deref(), Some(said));
    assert_eq!(result(&app, 9).as_deref(), Some(""));
    let theme = Theme::plain();
    let (drawn, first, pane) = rows(&app, &theme);
    let (at, _) = own(&pane, 8).expect("on screen");
    let under = first + u16::try_from(at + 1).expect("a row");
    assert!(!lit(&drawn, &theme, under), "only the picked line is lit");
}

#[test]
fn a_result_about_one_that_is_gone_stands_above_the_list() {
    let mut app = fifteen((80, 24), 15);
    failed(&mut app, off(3), "no such automation");
    assert_eq!(result(&app, 15).as_deref(), Some(""));
    list(&mut app, |l| l.automations.retain(|a| a.name != name(3)));
    assert_held(&app, "× no such automation automation-", "gone");
    press(&mut app, KeyCode::Up);
    assert!(words(&app).starts_with("× no such"), "moving leaves it");

    app.automations.list = None;
    let shown = pane(&app);
    assert_eq!(shown, ["   × no such automation"], "nothing listed yet");
}

/// What forged says can hold a file's or a program's words.
#[test]
fn no_control_codes_are_drawn_with_what_forged_said() {
    let mut app = fifteen((80, 24), 15);
    did(&mut app, off(15), "it's \u{1b}[31moff");
    assert_eq!(result(&app, 15).as_deref(), Some("it's off"));
    failed(&mut app, off(15), "\u{1b}[2Jforge: no");
    assert_eq!(result(&app, 15).as_deref(), Some("× forge: no"));
}

#[test]
fn a_click_on_a_result_picks_its_automation() {
    let mut app = fifteen((80, 24), 8);
    failed(&mut app, off(8), UNREACHED);
    press(&mut app, KeyCode::Down);
    click_on(&mut app, "directory (os error 2)");
    let current = app.automations.current().map(|a| a.name.clone());
    assert_eq!(current, Some(name(8)));
}

#[test]
fn windows_of_a_few_cells_are_drawn() {
    let mut app = fifteen((80, 24), 15);
    app.update(Msg::Runs(vec![run(1, "all", RunStatus::Completed)]));
    failed(&mut app, off(15), &long(3));
    let mut held = fifteen((80, 24), 15);
    pause(&mut held);
    failed(&mut held, AutomationCall::Load, UNREACHED);
    for app in [&mut app, &mut held] {
        for tab in [RunsTab::Automations, RunsTab::Runs] {
            app.runs_tab = tab;
            for width in (1..40).chain([110, 111]) {
                for height in 1..12 {
                    buffer(app, &Theme::plain(), width, height);
                }
            }
        }
    }
}
