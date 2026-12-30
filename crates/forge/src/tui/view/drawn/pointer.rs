//! The mouse over every screen as it's drawn: wherever the pointer is, it
//! only looks. It answers no ask, starts nothing, changes no setting and
//! writes nothing.

use super::pages::screens;
use super::*;
use crate::tui::app::{Effect, Request};
use crate::tui::board::BoardCall;
use crate::tui::knowledge::KnowledgeCall;
use crate::tui::memory::MemoryCall;
use crate::tui::mouse::tests::click;
use crate::tui::project_files::ProjectFilesCall;
use crate::tui::routines::RoutineCall;
use crate::tui::secrets::SecretCall;
use crate::tui::spots::Target;
use crate::tui::view::tests::screen;
use crate::tui::wheel::Turn;
use ratatui::layout::Position;

/// Whether `effect` only reads.
fn reads(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Request(
            Request::LoadHistory(_)
                | Request::LoadLog(_)
                | Request::LoadOlder { .. }
                | Request::LoadProjects
                | Request::LoadRun(_)
                | Request::LoadRuns
                | Request::LoadUsage
                | Request::LoadUsageOf(_)
                | Request::LoadLimits
                | Request::LoadMacSettings
                | Request::LoadBotsAtOnce
                | Request::Models(crate::tui::settings::models::Call {
                    action: crate::tui::settings::models::Action::Read,
                    ..
                })
                | Request::Board(
                    BoardCall::Load(_)
                        | BoardCall::Boards
                        | BoardCall::Open(_)
                        | BoardCall::Workflows
                )
                | Request::Knowledge(KnowledgeCall::Get(_) | KnowledgeCall::List)
                | Request::Memory(MemoryCall::Load { .. })
                | Request::ProjectFiles(ProjectFilesCall::List(_) | ProjectFilesCall::Read { .. })
                | Request::Routines(RoutineCall::Load | RoutineCall::LoadHappened(_))
                | Request::Secrets(SecretCall::Load)
        )
    )
}

/// What the wheel leaves as it is besides: which ask your keys answer.
fn lit(app: &App) -> Option<crate::tui::waiting::Item> {
    app.waiting_selected()
}

/// What the mouse leaves as it is: what you wrote, the asks, the board's
/// cards and the settings.
fn kept(app: &App) -> String {
    let asks: Vec<_> = app.asks.iter().map(|a| (a.id, a.status)).collect();
    let answering: Vec<_> = asks.iter().map(|(id, _)| app.asks.answering(*id)).collect();
    format!(
        "{asks:?} {answering:?} {:?} {:?} {:?}",
        crate::tui::drafts::tests::all(app),
        app.display(),
        app.mouse_captured,
    )
}

/// Where the keys are. Over a list that has them the wheel moves what's lit,
/// so that isn't told.
fn keys_at(app: &App) -> String {
    let place = (app.screen, app.focus(), app.factory.part, &app.current);
    format!("{place:?} {:?} {:?}", app.card_page(), app.factory.open)
}

fn cells(width: u16, height: u16) -> impl Iterator<Item = Position> {
    (0..height).flat_map(move |y| (0..width).map(move |x| Position::new(x, y)))
}

#[test]
fn the_wheel_only_looks_wherever_it_turns() {
    for (width, height) in [(164, 44), (60, 20)] {
        for (name, mut app) in screens() {
            app.update(Msg::Resized { width, height });
            screen(&app, width, height);
            let before = (kept(&app), keys_at(&app), lit(&app));
            // Every part of a screen is wider and taller than this.
            for at in cells(width, height).filter(|at| at.x % 7 == 0 && at.y % 2 == 0) {
                for notches in [-1, 2, -3, 1] {
                    let effects = app.wheel(Turn { at, notches });
                    assert!(effects.iter().all(reads), "{name} {at}: {effects:?}");
                }
            }
            let after = (kept(&app), keys_at(&app), lit(&app));
            assert_eq!(after, before, "{name} at {width}");
        }
    }
}

#[test]
fn a_drag_over_a_screen_changes_nothing_on_it() {
    use crate::tui::mouse::tests::at;
    use ratatui::crossterm::event::{MouseButton, MouseEventKind};
    let left = MouseButton::Left;
    for (name, mut app) in screens() {
        app.update(Msg::Resized {
            width: 108,
            height: 40,
        });
        screen(&app, 108, 40);
        let before = (kept(&app), keys_at(&app));
        for (from, to) in [((40, 0), (3, 39)), ((60, 38), (60, 5)), ((5, 8), (90, 9))] {
            for (kind, (x, y)) in [
                (MouseEventKind::Down(left), from),
                (MouseEventKind::Drag(left), to),
                (MouseEventKind::Up(left), to),
            ] {
                assert!(app.mouse(at(kind, x, y)).is_empty(), "{name}: {kind:?}");
            }
            assert_eq!((kept(&app), keys_at(&app)), before, "{name}");
        }
    }
}

/// Every place there is to click on every screen, clicked twice. The
/// sidebar's `+ new project` alone writes: its command, into an empty prompt,
/// and it sends nothing either.
#[test]
fn no_click_answers_an_ask_or_starts_or_changes_anything() {
    for (width, height) in [(164, 44), (60, 20)] {
        let drawn = |nth: usize| {
            let (name, mut app) = screens().swap_remove(nth);
            app.update(Msg::Resized { width, height });
            app.drawn(std::time::Instant::now());
            screen(&app, width, height);
            (name, app)
        };
        for nth in 0..screens().len() {
            let (name, mut app) = drawn(nth);
            let before = kept(&app);
            let mut clicked = Vec::new();
            for at in cells(width, height) {
                // A place needs one click; a blank one changes nothing, so
                // the next is on the same screen.
                let spot = app.spots.at(at);
                if spot.is_some() && clicked.contains(&spot) {
                    continue;
                }
                let place = keys_at(&app);
                let effects = [click(&mut app, at), click(&mut app, at)].concat();
                assert!(effects.iter().all(reads), "{name} {at}: {effects:?}");
                let asks_for_one = spot == Some(Target::NewProject);
                if asks_for_one && app.composer.text() == "/new-project " {
                    app.composer.take();
                }
                assert_eq!(kept(&app), before, "{name} at {width}, clicked at {at}");
                if spot.is_some() || keys_at(&app) != place {
                    (_, app) = drawn(nth);
                }
                clicked.push(spot);
            }
            // The sidebar has the most of them; without a factory it has two
            // places.
            let fewest = match width {
                164 if name.starts_with("new-factory") => 2,
                164 => 6,
                _ if name.starts_with("new-factory") => 0,
                _ => 1,
            };
            let places: Vec<_> = clicked.iter().flatten().collect();
            assert!(places.len() >= fewest, "{name}: {places:?}");
        }
    }
}
