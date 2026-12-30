//! What came of a key on one of the factory page's routines (card #88):
//! of `space` or `r` under the line of the one it's about, and what's about
//! all of them held above the list; on screen whatever the list's length
//! and whichever line is picked, and gone when it should be.

use crate::tui::app::{App, Effect, Focus, Msg, Part, Screen};
use crate::tui::factory::Item;
use crate::tui::keys::tests::{press, run};
use crate::tui::mouse::tests::click_on;
use crate::tui::routines::tests::routine;
use crate::tui::routines::{RoutineCall, RoutinesMsg};
use crate::tui::theme::Theme;
use crate::tui::view::header;
use crate::tui::view::tests::{app, buffer};
use forge_proto::{
    FireOutcome, FiredRun, RoutineFire, RoutineList, RoutineSwitch, RoutinesPaused, RunStatus,
};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Modifier;
use std::ops::Range;

/// Why nothing was done while forged isn't there.
pub(in crate::tui::view) const UNREACHED: &str =
    "forge: can't reach forged: No such file or directory (os error 2)";

/// The column a result starts in: the one after the names.
const FROM: u16 = 21;
/// The page's first column beside the sidebar.
const PAGE: u16 = 30;
/// Alone, beside the sidebar, and with a detail beside it too.
const SIZES: [(u16, u16); 4] = [(60, 20), (80, 24), (130, 50), (160, 50)];

pub(in crate::tui::view) fn name(n: usize) -> String {
    format!("routine-{n}")
}

/// What last happened to each routine, now by the clock of a new [`App`].
pub(in crate::tui::view) fn fired() -> RoutineFire {
    RoutineFire {
        event: "commit c41e7a2".into(),
        outcome: FireOutcome::Started,
        run: Some(FiredRun {
            number: 17,
            status: RunStatus::Completed,
        }),
        workflow_run: None,
        fired_at_ms: 0,
    }
}

/// 15 routines started by a commit, all on.
fn listed() -> RoutineList {
    let on = |n| {
        let mut on = routine(&name(n), RoutineSwitch::On);
        on.last = Some(fired());
        on
    };
    RoutineList {
        host: Some("erik-mbp".into()),
        here: true,
        this_mac: Some("erik-mbp".into()),
        paused_at_ms: None,
        routines: (1..=15).map(on).collect(),
    }
}

/// The factory page in a terminal `size` big, with the keys on number
/// `picked` of 15 routines.
pub(in crate::tui::view) fn fifteen((width, height): (u16, u16), picked: usize) -> App {
    let mut app = app();
    app.update(Msg::Resized { width, height });
    app.open_part(Part::Routines);
    list(&mut app, |_| {});
    app.pick_item_of_factory(Item::Routine(name(picked)));
    // As it's drawn before a key is pressed on it.
    pane(&app);
    app
}

/// Lists the routines again, after `change`.
pub(in crate::tui::view) fn list(app: &mut App, change: impl FnOnce(&mut RoutineList)) {
    let mut list = app.routines.list.clone().unwrap_or_else(listed);
    change(&mut list);
    app.update(Msg::Routines(RoutinesMsg::Listed(list)));
}

pub(in crate::tui::view) fn did(app: &mut App, call: RoutineCall, note: &str) {
    app.update(Msg::Routines(RoutinesMsg::Did(call, note.into())));
}

pub(in crate::tui::view) fn failed(app: &mut App, call: RoutineCall, why: &str) {
    app.update(Msg::Routines(RoutinesMsg::Failed(call, why.into())));
}

/// `/routines pause-all` done, and the list as it's loaded again.
pub(in crate::tui::view) fn pause(app: &mut App) {
    let note = forge::routines::paused(
        &RoutinesPaused {
            under_way: Vec::new(),
            workflow_runs: Vec::new(),
        },
        forge::routines::RESUME,
    );
    did(app, RoutineCall::PauseAll, &note);
    list(app, |l| l.paused_at_ms = Some(5));
}

fn off(n: usize) -> RoutineCall {
    RoutineCall::SwitchOff(name(n))
}

/// A reason of `rows` rows at 60 columns, under a line or above the list.
fn long(rows: usize) -> String {
    let words: Vec<String> = (1..=rows)
        .map(|n| format!("part-{n:02}-of-a-longer-reason"))
        .collect();
    words.join("\n")
}

/// The columns of the list's pane: all of the page, or beside the detail,
/// and the page beside the sidebar where there's one.
fn across(drawn: &Buffer) -> Range<u16> {
    let end = drawn.area.width;
    let from = if end >= 110 { PAGE } else { 0 };
    if end - from >= 110 {
        from..from + 60
    } else {
        from..end
    }
}

/// The rows of the list's pane, the first under the header and the way
/// back, down to the prompt's rule.
fn rows(app: &App, theme: &Theme) -> (Buffer, u16, Vec<String>) {
    let drawn = buffer(app, theme, app.panes.width, app.panes.height);
    let row = |y| -> String {
        let cells = across(&drawn).map(|x| drawn[(x, y)].symbol());
        cells.collect::<String>().trim_end().to_string()
    };
    let tall = u16::from(app.panes.height >= 34);
    // A narrow header leaves the factory's name to the page.
    let named = u16::from(header::left_out(app, app.panes.width).is_some());
    let head = 2 + 2 * tall + named;
    let way_back = row(head).starts_with("   activity · ");
    let first = head + if way_back { 1 + tall } else { 0 };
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

/// Where the line of routine `n` stands in `pane`, and how many rows
/// under it are its result.
fn own(pane: &[String], n: usize) -> Option<(usize, usize)> {
    let starts = format!("{} ", name(n));
    let named = |row: &String| row.trim_start_matches([' ', '›']).starts_with(&starts);
    let at = pane.iter().position(named)?;
    let blank = |row: &&String| row.len() - row.trim_start().len() == usize::from(FROM);
    Some((at, pane[at + 1..].iter().take_while(blank).count()))
}

/// The result under the line of routine `n`, its rows joined.
fn result(app: &App, n: usize) -> Option<String> {
    let pane = pane(app);
    let (at, more) = own(&pane, n)?;
    let rows = pane[at + 1..=at + more].iter().map(|row| row.trim());
    Some(rows.collect::<Vec<_>>().join(" "))
}

/// Whether row `y` of the pane is lit from edge to edge.
fn lit(drawn: &Buffer, theme: &Theme, y: u16) -> bool {
    across(drawn).all(|x| {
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
                    RoutineCall::RunNow(name(n)),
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
                    let x = across(&drawn).start + FROM;
                    assert_eq!(drawn[(x, y)].fg, fg, "{at}: its color");
                }
            }
        }
    }
}

/// A name too long for its column is cut there, and what came of the key
/// still starts in the column after it, whole and without the name.
#[test]
fn a_result_under_a_long_name_is_whole_in_its_column() {
    let long_name = "look-through-every-open-pull-request-of-the-shop-each-morning";
    for size in SIZES {
        for (came, said) in [
            (Ok("is off on this Mac"), "is off on this Mac".to_string()),
            (Err(UNREACHED), format!("× {UNREACHED}")),
        ] {
            let mut app = fifteen(size, 8);
            list(&mut app, |l| l.routines[7].name = long_name.into());
            app.pick_item_of_factory(Item::Routine(long_name.into()));
            let call = RoutineCall::SwitchOff(long_name.into());
            match came {
                Ok(note) => did(&mut app, call, &format!("{long_name} {note}")),
                Err(why) => failed(&mut app, call, why),
            }
            let theme = Theme::color();
            let (drawn, first, pane) = rows(&app, &theme);
            let at = pane.iter().position(|row| row.contains("look-through"));
            let at = at.unwrap_or_else(|| panic!("{size:?}: {pane:?}"));
            assert!(pane[at].contains('…'), "{size:?}: {pane:?}");
            // The widest the names' column gets, after the mark.
            let column = 3 + 4 + 24;
            let under = |row: &&String| {
                let row: Vec<char> = row.chars().collect();
                row.len() > column && row[..column].iter().all(|c| *c == ' ')
            };
            let its: Vec<&String> = pane[at + 1..].iter().take_while(under).collect();
            let words: Vec<&str> = its.iter().map(|row| row.trim()).collect();
            assert_eq!(words.join(" "), said, "{size:?}: {pane:?}");
            for row in at..=at + its.len() {
                let y = first + u16::try_from(row).expect("a row");
                assert!(lit(&drawn, &theme, y), "{size:?}: row {row}");
            }
        }
    }
}

#[test]
fn a_one_row_result_adds_one_row() {
    let mut app = fifteen((130, 50), 15);
    let before = pane(&app).iter().filter(|r| !r.is_empty()).count();
    did(&mut app, off(8), "routine-8 is off on this Mac");
    let after = pane(&app).iter().filter(|r| !r.is_empty()).count();
    assert_eq!(after, before + 1);
}

/// It says that it's cut, on a row lit like the ones above it; one that
/// just fits is whole.
#[test]
fn a_reason_taller_than_the_pane_ends_in_an_ellipsis() {
    for n in [1, 8, 15] {
        let mut app = fifteen((60, 22), n);
        failed(&mut app, off(n), &long(40));
        let last = pane(&app).len() - 1;
        for theme in [Theme::color(), Theme::plain()] {
            let (drawn, first, shown) = rows(&app, &theme);
            assert_eq!(own(&shown, n), Some((0, last)), "its line first");
            let cut = format!("part-{:02}-of-a-longer-reason", last - 1);
            assert!(shown[last - 1].ends_with(&cut), "{n}: {shown:?}");
            assert_eq!(shown[last].trim(), "…", "{n}");
            let end = first + u16::try_from(last).expect("a row");
            assert!((first..=end).all(|y| lit(&drawn, &theme, y)), "{n}");
            let fg = theme.muted.fg.unwrap_or_default();
            assert_eq!(drawn[(FROM, end)].fg, fg, "{n}");
        }
        app.put_keys(Focus::Navigating);
        click_on(&mut app, "   …");
        assert!(app.focus() == Focus::Within, "the list has the keys");

        failed(&mut app, off(n), &long(last));
        let shown = pane(&app);
        let whole = format!("part-{last:02}-of-a-longer-reason");
        assert!(shown[last].ends_with(&whole), "{n}: {shown:?}");
    }
}

/// With little room for the list, the line picked is worth more than what's
/// above it or that its result is cut.
#[test]
fn a_pane_of_a_few_rows_shows_the_picked_line() {
    let mut app = fifteen((60, 22), 15);
    failed(&mut app, off(15), &long(12));
    let mut least = usize::MAX;
    for height in 6..14 {
        app.update(Msg::Resized { width: 60, height });
        let shown = pane(&app);
        if shown.is_empty() {
            continue;
        }
        let (at, more) = own(&shown, 15).unwrap_or_else(|| panic!("{height}: {shown:?}"));
        assert_eq!((at, more), (0, shown.len() - 1), "{height}: {shown:?}");
        least = least.min(shown.len());
    }
    assert_eq!(least, 1, "down to a single row");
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
        let told = "No routine starts anything until you let them again (`/routines resume-all`).";
        assert_held(&app, told, "paused");
        assert!(!words(&app).contains("None starts"), "it says the same");
        press(&mut app, KeyCode::Down);
        let none = "None starts anything here: paused, all of them, until you let them start \
                    again (`/routines resume-all`).";
        assert_held(&app, none, "the next key");
        assert!(!words(&app).contains(told));

        did(&mut app, RoutineCall::ResumeAll, "They start again.");
        list(&mut app, |l| l.paused_at_ms = None);
        assert_held(&app, "They start again.", "resumed");
        assert!(!words(&app).contains("None starts"), "resumed");

        failed(&mut app, RoutineCall::PauseAll, "forge: no");
        assert_held(&app, "× forge: no", "not paused");
        press(&mut app, KeyCode::Down);
        failed(&mut app, RoutineCall::Load, "forge: broken");
        assert_held(&app, "× forge: broken", "unreadable");
    }
}

#[test]
fn a_pause_that_worked_leaves_other_reasons_none_starts() {
    let mut app = fifteen((80, 24), 15);
    let none = "None starts anything here: they run on kari-mbp";
    did(&mut app, RoutineCall::PauseAll, "All paused.");
    list(&mut app, |l| {
        l.host = Some("kari-mbp".into());
        l.here = false;
    });
    assert_held(
        &app,
        &format!("All paused. {none}"),
        "not paused in the list",
    );
    failed(&mut app, RoutineCall::PauseAll, "no");
    list(&mut app, |l| l.paused_at_ms = Some(5));
    assert_held(&app, "× no None starts anything here: paused", "it failed");
}

#[test]
fn what_is_held_stands_in_order_over_the_list() {
    // A tall page has a blank row under the header, and one before the list.
    for (size, tall) in [((80, 24), false), ((80, 50), true)] {
        let mut app = fifteen(size, 15);
        failed(&mut app, RoutineCall::ResumeAll, "not resumed");
        list(&mut app, |l| l.paused_at_ms = Some(5));
        failed(&mut app, RoutineCall::Load, "not listed");
        let shown = pane(&app);
        let held = [
            "   × not listed",
            "   × not resumed",
            "   None starts anything here: paused, all of them, until you let them start",
            "   again (`/routines resume-all`).",
        ];
        assert_eq!(shown[..4], held);
        assert_eq!(shown[4].is_empty(), tall, "{shown:?}");
        let theme = Theme::color();
        let (drawn, first, _) = rows(&app, &theme);
        let colors = [0, 1, 2].map(|y| Some(drawn[(3, first + y)].fg));
        assert_eq!(colors, [theme.bad.fg, theme.bad.fg, theme.accent.fg]);
    }
}

/// With no room for both, what's held gives way: no key acts on a line
/// you can't see.
#[test]
fn what_is_held_never_takes_the_picked_lines_rows() {
    let mut app = fifteen((60, 22), 15);
    failed(&mut app, off(15), &long(3));
    failed(&mut app, RoutineCall::Load, &long(30));
    let shown = pane(&app);
    let at = shown.len() - 4;
    assert_eq!(own(&shown, 15), Some((at, 3)), "{shown:?}");
    assert_eq!(shown[at - 1], "   …", "it says it's cut");
    assert!(shown[at - 2].contains("-of-a-longer-reason"), "{shown:?}");

    // Where no routine can be listed, it has all the rows there are.
    let mut app = fifteen((60, 22), 15);
    app.routines.list = None;
    failed(&mut app, RoutineCall::Load, &long(30));
    let shown = pane(&app);
    let [.., last, cut] = shown.as_slice() else {
        panic!("{shown:?}");
    };
    assert_eq!(cut, "   …");
    assert!(last.contains("-of-a-longer-reason"), "{shown:?}");
}

/// Routine 8 switched off with the keys on it, and `said` of it.
fn on_eight() -> App {
    let mut app = fifteen((130, 50), 8);
    failed(&mut app, off(8), "no");
    assert_eq!(result(&app, 8).as_deref(), Some("× no"));
    app
}

#[test]
fn a_result_stays_until_the_next_space_or_r() {
    let mut app = on_eight();
    for key in [KeyCode::Up, KeyCode::Down, KeyCode::Down] {
        press(&mut app, key);
        assert_eq!(result(&app, 8).as_deref(), Some("× no"), "{key:?}");
    }
    list(&mut app, |_| {});
    assert_eq!(result(&app, 8).as_deref(), Some("× no"), "listed again");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.factory.part, Part::Overview);
    assert_eq!(app.routines.said_of(&name(8)), None, "another page");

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
fn a_result_goes_when_the_page_opens_and_what_is_about_all_does_not() {
    let opens: [(&str, Opens); 3] = [
        ("the screen", |app| app.show(Screen::Factory, Focus::Within)),
        ("back from the runs", |app| {
            app.show_part(Part::Runs);
            app.show_part(Part::Overview)
        }),
        ("/routines", App::open_routines),
    ];
    for (how, open) in opens {
        let mut app = on_eight();
        open(&mut app);
        assert_eq!(app.routines.said_of(&name(8)), None, "{how}");

        did(&mut app, RoutineCall::ResumeAll, "They start again.");
        open(&mut app);
        assert!(words(&app).starts_with("They start again."), "{how}");
        press(&mut app, KeyCode::Down);
        assert!(!words(&app).contains("They start again."), "{how}");
    }
}

#[test]
fn a_late_answer_stands_where_you_asked_and_the_keys_stay() {
    let mut app = fifteen((80, 24), 8);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Down);
    did(&mut app, off(8), "routine-8 is off on this Mac");
    assert_eq!(app.factory_item(), Some(Item::Routine(name(9))));
    // The line it stands under has the name.
    let said = "is off on this Mac";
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
    failed(&mut app, off(3), "no such routine");
    assert_eq!(result(&app, 15).as_deref(), Some(""));
    list(&mut app, |l| l.routines.retain(|a| a.name != name(3)));
    assert_held(&app, "× no such routine", "gone");
    press(&mut app, KeyCode::Up);
    assert!(words(&app).starts_with("× no such"), "moving leaves it");

    app.routines.list = None;
    let shown = pane(&app);
    assert_eq!(shown[0], "   × no such routine", "nothing listed yet");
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
fn a_click_on_a_result_picks_its_routine() {
    let mut app = fifteen((80, 24), 8);
    failed(&mut app, off(8), UNREACHED);
    press(&mut app, KeyCode::Down);
    click_on(&mut app, "(os error 2)");
    assert_eq!(app.factory_item(), Some(Item::Routine(name(8))));
}

#[test]
fn windows_of_a_few_cells_are_drawn() {
    let mut app = fifteen((80, 24), 15);
    app.update(Msg::Runs(vec![run(1, "all", RunStatus::Completed)]));
    failed(&mut app, off(15), &long(3));
    let mut held = fifteen((80, 24), 15);
    pause(&mut held);
    failed(&mut held, RoutineCall::Load, UNREACHED);
    for app in [&mut app, &mut held] {
        for part in [Part::Overview, Part::Runs, Part::Log] {
            app.factory.part = part;
            for width in (1..40).chain([110, 111]) {
                for height in 1..12 {
                    buffer(app, &Theme::plain(), width, height);
                }
            }
        }
    }
}
