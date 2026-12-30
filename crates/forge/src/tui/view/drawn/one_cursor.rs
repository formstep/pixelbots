//! One row of the whole screen is lit as what the keys move, and it's in
//! the part that has them (`view::cursor`): on every page, with the keys in
//! each place they can be, and in every mode there is, in color and with
//! color off. What another list is on has a mark that can't pass for it.

use super::keys_on::{PAGES, PLACES, with_keys};
use super::pages::screens;
use super::*;
use crate::tui::focus::KeysOn;
use crate::tui::keys::KeyMode;
use crate::tui::keys::mode::fixtures::FIXTURES;
use crate::tui::view::{Parts, sidebar};
use ratatui::buffer::Cell;
use ratatui::layout::Rect;

const SIZES: [(u16, u16); 6] = [
    (164, 44),
    (140, 36),
    (120, 24),
    (108, 40),
    (80, 24),
    (60, 20),
];

/// The cells a face may take in a lit row, which it doesn't let be reversed.
const FACE: u16 = 6;

/// Where a lit row, or a thing of several, stands.
type Block = Rect;

/// What's lit in `drawn` as what the keys move, each thing once. A bar is
/// drawn in the same color, but as a character that has it.
fn lit(drawn: &Buffer, t: &Theme) -> Vec<Block> {
    let is_lit = |cell: &Cell| match t.picked.bg {
        Some(ground) => cell.bg == ground && cell.fg != ground,
        None => cell.modifier.contains(Modifier::REVERSED),
    };
    let mut blocks: Vec<Block> = Vec::new();
    for y in 0..drawn.area.height {
        let mut spans: Vec<(u16, u16)> = Vec::new();
        for x in (0..drawn.area.width).filter(|x| is_lit(&drawn[(*x, y)])) {
            match spans.last_mut() {
                Some((_, end)) if x <= *end + FACE => *end = x,
                _ => spans.push((x, x)),
            }
        }
        for (from, to) in spans {
            let goes_on = |block: &&mut Block| {
                block.bottom() == y && block.left() <= to && from < block.right()
            };
            match blocks.iter_mut().find(goes_on) {
                Some(block) => block.height += 1,
                None => blocks.push(Rect::new(from, y, to - from + 1, 1)),
            }
        }
    }
    blocks
}

/// Whether the page has a row its keys are on: not a page of text, nor a
/// list with nothing in it.
fn has_a_row(app: &App) -> bool {
    match app.screen {
        Screen::Chat | Screen::Card | Screen::About => false,
        Screen::Project => app.board.current().is_some(),
        Screen::ProjectFiles => app.lit_file().is_some(),
        Screen::Work => app.work_lit().is_some(),
        Screen::Memory => app.memory.current().is_some(),
        Screen::Knowledge => app.knowledge.current().is_some(),
        Screen::Waiting => app.waiting_selected().is_some(),
        Screen::Settings => !app.nothing_to_show(),
        Screen::Factory => match app.factory.part {
            _ if app.nothing_to_show() => false,
            Part::Used => false,
            // What's picked has the list's place there.
            _ if app.factory.open && !crate::tui::view::beside(app) => false,
            Part::Runs => app.selected_run().is_some(),
            Part::Log => app.log.selected().is_some(),
            Part::Overview | Part::Routines | Part::Connections => app.factory_item().is_some(),
        },
    }
}

/// Where the keys may light a row: the part that has them.
fn ground(app: &App, screen: Rect) -> Rect {
    let parts = Parts::of(app, screen);
    match app.keys_on() {
        KeysOn::Places => match parts.sidebar {
            Some([places, _]) => places,
            None => Rect {
                width: sidebar::WIDTH,
                ..parts.all
            },
        },
        KeysOn::Views => parts.header.expect("the views are in it")[0],
        KeysOn::Page | KeysOn::Over => parts.body,
    }
}

/// How many things are lit, from and to, while the keys are as in `app`.
fn how_many(app: &App) -> (usize, usize) {
    match app.keys_on() {
        KeysOn::Places => (1, 1),
        KeysOn::Views => match app.views_of(&app.place_lit()).len() {
            0 => (0, 0),
            _ => (1, 1),
        },
        KeysOn::Page if app.settings.models.form.is_some() => (1, 1),
        KeysOn::Page if has_a_row(app) => (1, 1),
        KeysOn::Page => (0, 0),
        // What's written in has the terminal's cursor.
        KeysOn::Over => match app.key_mode() {
            KeyMode::Typing(_)
            | KeyMode::Entering(_)
            | KeyMode::NewFactory
            | KeyMode::Warning
            | KeyMode::AskEdit(_)
            | KeyMode::SayingNo(_) => (0, 0),
            _ => (0, 1),
        },
    }
}

/// What's wrong with `app` as it's drawn, if anything.
fn wrong(app: &mut App, (width, height): (u16, u16)) -> Vec<String> {
    app.update(Msg::Resized { width, height });
    let screen = Rect::new(0, 0, width, height);
    let mut wrong = Vec::new();
    for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
        let drawn = buffer(app, &t, width, height);
        let blocks = lit(&drawn, &t);
        let ground = ground(app, screen);
        let (from, to) = how_many(app);
        if !(from..=to).contains(&blocks.len()) {
            wrong.push(format!("{colors}: {from} to {to} lit, but {blocks:?}"));
        }
        for block in &blocks {
            if ground.intersection(*block) != *block {
                wrong.push(format!("{colors}: {block:?} is lit outside {ground:?}"));
            }
        }
    }
    wrong
}

#[test]
fn one_thing_is_lit_where_the_keys_are_on_every_page() {
    let mut found = Vec::new();
    for (name, page) in PAGES {
        for (place, focus) in PLACES.iter().chain(&[("over", Focus::Places)]) {
            for size in SIZES {
                let mut app = with_keys(*page, *focus);
                let (width, height) = size;
                app.update(Msg::Resized { width, height });
                // The places stand in the page's stead only where it's narrow.
                app.put_keys(*focus);
                for why in wrong(&mut app, size) {
                    found.push(format!("{name}, keys in {place}, {size:?}, {why}"));
                }
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn one_thing_is_lit_where_the_keys_are_in_every_mode() {
    let modes = FIXTURES.iter().map(|(name, make)| (*name, make()));
    let mut found = Vec::new();
    for (name, mut app) in modes.chain(screens()) {
        for size in SIZES {
            for why in wrong(&mut app, size) {
                found.push(format!("{name}, {size:?}, {why}"));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// A page's list that hasn't the keys has a mark on the row it's on, which
/// is neither lit nor in the accent; so have the places and the views.
#[test]
fn what_a_list_is_on_without_the_keys_has_a_quiet_mark() {
    let t = Theme::color();
    for (name, page) in PAGES {
        for (place, focus) in PLACES {
            let mut app = with_keys(*page, focus);
            let (width, height) = (164, 44);
            app.update(Msg::Resized { width, height });
            let drawn = buffer(&app, &t, width, height);
            let parts = Parts::of(&app, drawn.area);
            let [places, _] = parts.sidebar.expect("164 columns");
            let marks = |area: Rect, style: ratatui::style::Style| {
                let cells = area.positions().map(|at| &drawn[at]);
                let marks = cells.filter(|cell| cell.symbol() == "›");
                marks.filter(|cell| Some(cell.fg) == style.fg).count()
            };
            let at = format!("{name}, the keys in the {place}");
            let has = |part| usize::from(app.keys_on() == part);
            let on_places = has(KeysOn::Places);
            assert_eq!(marks(places, t.accent), on_places, "{at}: its place");
            assert_eq!(marks(places, t.muted), 1 - on_places, "{at}: its place");
            if let Some([views, _]) = parts.header {
                assert_eq!(marks(views, t.accent), on_places, "{at}: its view");
                assert_eq!(marks(views, t.muted), 1 - on_places, "{at}: its view");
            }
            let row = usize::from(has_a_row(&app));
            let on_page = has(KeysOn::Page) * row;
            assert_eq!(marks(parts.body, t.accent), on_page, "{at}: its row");
            assert_eq!(marks(parts.body, t.muted), row - on_page, "{at}: its row");
        }
    }
}

/// Wherever the keys are in a page, the footer says how to get out of it:
/// that hint outlasts every other in a narrow terminal.
#[test]
fn every_page_names_its_way_out() {
    for (name, page) in PAGES {
        for size in SIZES {
            for focus in [Focus::Within, Focus::Typing] {
                let mut app = with_keys(*page, focus);
                let (width, height) = size;
                app.update(Msg::Resized { width, height });
                if app.keys_on() == KeysOn::Places {
                    // A chat has no list to be in, and nothing's further out.
                    continue;
                }
                let shown = rows(&buffer(&app, &Theme::plain(), width, height));
                let footer = shown.last().expect("a footer");
                assert!(footer.contains("esc "), "{name}, {size:?}: {footer}");
            }
        }
    }
}
