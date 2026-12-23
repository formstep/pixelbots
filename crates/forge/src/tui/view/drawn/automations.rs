//! The automations tab as drawn with what came of a key (card #88,
//! designer's sketch for card #90): the last of 15 automations picked, and
//! a switch that worked, a failure, a run started by hand and all of them
//! paused, each at 80×24 and 60×20, in color and with `NO_COLOR`; and the
//! same beside the detail, where the sketch has no frame.

use super::*;
use crate::tui::automations::{AutomationCall, AutomationsMsg};
use crate::tui::view::automations::results::{
    UNREACHED, did, failed, fifteen, fired, list, name, pause,
};
use forge_proto::AutomationSwitch;

const SIZES: [(u16, u16); 2] = [(80, 24), (60, 20)];

/// The tab with the last of 15 picked, and what last happened to it.
fn last_picked(size: (u16, u16)) -> App {
    let mut app = fifteen(size, 15);
    let happened = AutomationsMsg::Happened(name(15), vec![fired()]);
    app.update(Msg::Automations(happened));
    app
}

/// Prints `app` in color and without, each time as the sketch has it, and
/// returns each drawing's rows.
fn print(what: &str, app: &App) -> [Vec<String>; 2] {
    let (width, height) = (app.panes.width, app.panes.height);
    let shown = app.automations.current().expect("one is picked");
    let at = shown.last.as_ref().expect("it ran").fired_at_ms;
    let time = clock(at).replace(&clock(1), "01:00");
    [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")].map(|(theme, colors)| {
        let drawn = rows(&buffer(app, &theme, width, height)).into_iter();
        let drawn: Vec<String> = drawn.map(|row| row.replace(&time, "11:17")).collect();
        println!(
            "\n== {what}, {width}×{height}, {colors}\n{}",
            drawn.join("\n")
        );
        drawn
    })
}

/// The lines `of` automations not picked, and the last one, which is,
/// switched as `state` says.
fn lines(of: std::ops::RangeInclusive<usize>, state: &str) -> String {
    let row = |mark, n, state| {
        let name = format!("automation-{n}");
        format!(" {mark} {name:<22}{:<14}{state}  last 11:17", "reviewer")
    };
    let mut rows: Vec<String> = of.map(|n| row(' ', n, "on")).collect();
    rows.push(row('›', 15, state));
    rows.join("\n")
}

/// The list's pane is `sketch` in both drawings, from under the tabs to
/// the rule over the detail.
fn assert_drawn(what: &str, app: &App, sketch: &str) {
    for drawn in print(what, app) {
        let end = 4 + sketch.lines().count();
        assert_eq!(drawn[4..end].join("\n"), sketch, "{what}");
        assert!(drawn[end].starts_with('─'), "{what}: {}", drawn[end]);
    }
}

mod the_automations_tab_as_drawn {
    use super::*;

    #[test]
    fn a_switch_that_worked() {
        let told = "   automation-15 · off\n   defined in automations/automation-15.toml";
        // What last happened comes before where it's defined.
        let told_60 = "   automation-15 · off\n   …\n";
        for (size, of, detail) in [(SIZES[0], 9..=14, told), (SIZES[1], 11..=14, told_60)] {
            let mut app = last_picked(size);
            let call = AutomationCall::SwitchOff(name(15));
            did(&mut app, call, "automation-15 is off on this Mac");
            list(&mut app, |l| {
                l.automations[14].switch = AutomationSwitch::Off;
            });
            let said = "                         automation-15 is off on this Mac";
            let sketch = format!("{}\n{said}", lines(of, "off"));
            assert_drawn("a switch that worked", &app, &sketch);
            for drawn in print("its detail", &app) {
                assert_holds(&drawn, detail, "the detail");
                let recent = "   recent\n   11:17           commit c41e7a2 · run #17 completed";
                assert_holds(&drawn, recent, "what last happened");
            }
        }
    }

    #[test]
    fn a_failure() {
        let wide = "
                         × forge: can't reach forged: No such file or
                         directory (os error 2)";
        let narrow = "
                         × forge: can't reach forged: No
                         such file or directory (os error
                         2)";
        for (size, of, said) in [(SIZES[0], 10..=14, wide), (SIZES[1], 13..=14, narrow)] {
            let mut app = last_picked(size);
            failed(&mut app, AutomationCall::SwitchOff(name(15)), UNREACHED);
            let sketch = lines(of, "on") + said;
            assert_drawn("a failure", &app, &sketch);
        }
    }

    #[test]
    fn a_run_started_by_hand() {
        for (size, of) in [(SIZES[0], 9..=14), (SIZES[1], 11..=14)] {
            let mut app = last_picked(size);
            let call = AutomationCall::RunNow(name(15));
            did(&mut app, call, "reviewer started as run #212");
            let said = "                         reviewer started as run #212";
            let sketch = format!("{}\n{said}", lines(of, "on"));
            assert_drawn("a run started by hand", &app, &sketch);
        }
    }

    #[test]
    fn all_paused_and_after_the_next_key() {
        let wide = "   No automation starts anything until you let them again (`resume-all`).\n\n";
        let narrow = "   No automation starts anything until you let them again
   (`resume-all`).\n\n";
        let none = "   None starts anything here: paused, all of them, until you let them start
   again.\n\n";
        let none_narrow = "   None starts anything here: paused, all of them, until
   you let them start again.\n\n";
        for (size, told, of, then, of_then) in [
            (SIZES[0], wide, 10..=14, none, 11..=14),
            (SIZES[1], narrow, 13..=14, none_narrow, 13..=14),
        ] {
            let mut app = last_picked(size);
            pause(&mut app);
            let sketch = format!("{told}{}", lines(of, "on"));
            assert_drawn("all paused", &app, &sketch);
            press(&mut app, KeyCode::Down);
            let sketch = format!("{then}{}", lines(of_then, "on"));
            assert_drawn("all paused, after the next key", &app, &sketch);
        }
    }

    #[test]
    fn beside_the_detail() {
        let mut app = last_picked((130, 50));
        failed(&mut app, AutomationCall::SwitchOff(name(15)), UNREACHED);
        for drawn in print("a failure", &app) {
            let shown = |row: &str| drawn.iter().any(|r| r.contains(row));
            assert!(shown("  × forge: can't reach forged: No "), "{drawn:?}");
        }
        pause(&mut app);
        print("all paused", &app);
    }

    /// Where what's held and the picked line don't both fit, which the
    /// sketch leaves open.
    #[test]
    fn a_reason_too_long_for_the_pane() {
        let mut app = last_picked(SIZES[1]);
        let why = "forge.toml can't be read: ".to_string() + &"a long reason ".repeat(60);
        failed(&mut app, AutomationCall::Load, why.trim());
        failed(&mut app, AutomationCall::SwitchOff(name(15)), UNREACHED);
        for drawn in print("why there's no list, cut", &app) {
            let end = "   …\n › automation-15         reviewer      on  last 11:17";
            assert_holds(&drawn, end, "the picked line keeps its rows");
        }
    }
}
