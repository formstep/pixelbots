//! A bot's request for work (card #117), beside designer's sketch: which
//! project it's for and where it would work, and what makes a yes fail. To
//! print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge drawn::requests -- --nocapture --test-threads 1
//! ```

use super::asks::{other, request_for_work};
use super::*;
use forge_proto::{AskedFolder, RunStartAsk};

const SMALL_SIZE: (u16, u16) = (80, 24);
const BIG: (u16, u16) = (130, 50);

/// `asked` in the chat, printed in color and without: at each size it holds
/// that size's rows of `sketches`, the small one's first.
fn assert_drawn(name: &str, asked: RunStartAsk, sketches: [&str; 2]) {
    let mut app = worked();
    show(&mut app, vec![other("qa", Ask::RunStart(asked))]);
    for (size, sketch) in [SMALL_SIZE, BIG].into_iter().zip(sketches) {
        for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let whole = rows(&buffer(&app, &t, size.0, size.1)).join("\n");
            println!("\n== {name}, {}×{}, {colors}\n{whole}", size.0, size.1);
            assert_holds(&pane(&app, &t, size), sketch, name);
        }
    }
}

#[test]
fn for_a_project_whose_folder_is_linked() {
    let small = "\
│     starts developer on sonnet in Travis's
│     chat, for csv-export · in your checkout of
│     shop · reads it as qa's words, not yours
│       y  start it
│       n  start nothing";
    let big = "\
│
│     starts   developer on sonnet in Travis's chat, for csv-export
│     in       your checkout of shop
│     reads it as qa's words, not yours
│
│       y  start it
│       n  start nothing";
    assert_drawn("a linked folder", request_for_work(), [small, big]);
}

#[test]
fn for_a_project_whose_folder_isnt_linked_here() {
    let asked = RunStartAsk {
        folder: Some(AskedFolder {
            name: "shop".into(),
            linked: false,
        }),
        ..request_for_work()
    };
    let small = "\
│     ! It can't start: the folder shop isn't
│       linked on this Mac.
│       `forge folder link shop <path>` links it.
│     starts developer on sonnet in Travis's
│     chat, for csv-export · in the folder shop ·
│     reads it as qa's words, not yours
│       y  start it
│       n  start nothing";
    let big = "\
│
│     ! It can't start: the folder shop isn't linked on this Mac.
│       `forge folder link shop <path>` links it.
│     starts   developer on sonnet in Travis's chat, for csv-export
│     in       the folder shop
│     reads it as qa's words, not yours
│
│       y  start it
│       n  start nothing";
    assert_drawn("a folder not on this Mac", asked, [small, big]);
}

#[test]
fn for_a_project_without_a_folder() {
    let asked = RunStartAsk {
        folder: None,
        ..request_for_work()
    };
    let small = "\
│     starts   developer on sonnet in Travis's
│              chat, for csv-export
│     in       no folder: csv-export has none
│     reads it as qa's words, not yours
│       y  start it
│       n  start nothing";
    let big = "\
│
│     starts   developer on sonnet in Travis's chat, for csv-export
│     in       no folder: csv-export has none
│     reads it as qa's words, not yours
│
│       y  start it
│       n  start nothing";
    assert_drawn("no folder", asked, [small, big]);
}

#[test]
fn for_a_project_forge_cant_read() {
    let asked = RunStartAsk {
        project: None,
        folder: None,
        ..request_for_work()
    };
    let small = "\
│     ! Forge can't read which project this is
│       for.
│     starts developer on sonnet in Travis's chat
│     · reads it as qa's words, not yours
│       y  start it
│       n  start nothing";
    let big = "\
│
│     ! Forge can't read which project this is for.
│     starts   developer on sonnet in Travis's chat
│     reads it as qa's words, not yours
│
│       y  start it
│       n  start nothing";
    assert_drawn("no project", asked, [small, big]);
}
