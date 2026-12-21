//! The mouse over every screen as it's drawn: wherever the pointer is, it
//! only looks. It answers no ask, starts nothing and writes nothing.

use super::pages::screens;
use super::*;
use crate::tui::app::{Effect, Request};
use crate::tui::automations::AutomationCall;
use crate::tui::files::FilesCall;
use crate::tui::view::tests::screen;
use crate::tui::wheel::Turn;
use ratatui::layout::Position;

/// Whether `effect` only reads.
fn reads(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Request(
            Request::LoadRun(_)
                | Request::LoadOlder { .. }
                | Request::Files(FilesCall::Get(_))
                | Request::Automations(AutomationCall::LoadHappened(_))
        )
    )
}

/// What the wheel leaves as it is: who has the keys, what you wrote, the
/// asks and the settings.
fn kept(app: &App) -> String {
    format!(
        "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        (app.screen, app.focus, app.runs_tab, &app.current),
        app.composer,
        app.composer.text(),
        app.asks.iter().map(|a| a.id).collect::<Vec<_>>(),
        app.settings.colors,
        app.mouse_captured,
        app.panes,
        app.board.open,
    )
}

#[test]
fn the_wheel_only_looks_wherever_it_turns() {
    for (width, height) in [(164, 44), (60, 20)] {
        for (name, mut app) in screens() {
            app.update(Msg::Resized { width, height });
            screen(&app, width, height);
            let before = kept(&app);
            for (column, row) in (0..width).flat_map(|x| (0..height).map(move |y| (x, y))) {
                // Every pane is wider and taller than this.
                if column % 7 > 0 || row % 2 > 0 {
                    continue;
                }
                for notches in [-1, 2, -3, 1] {
                    let at = Position::new(column, row);
                    let effects = app.wheel(Turn { at, notches });
                    assert!(effects.iter().all(reads), "{name} {at}: {effects:?}");
                }
            }
            assert_eq!(kept(&app), before, "{name} at {width}×{height}");
        }
    }
}
