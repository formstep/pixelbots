//! A command's form at each size: a list to pick from, and a long field.

use super::super::Theme;
use super::super::tests::buffer;
use super::{assert_holds, rows};
use crate::tui::app::App;
use crate::tui::dialog::form::tests::{instructing, picking, ticking};
use crate::tui::keys::tests::{press, type_text};
use ratatui::crossterm::event::KeyCode;

/// `app` drawn at `size` in color and without, printed too. Each has to
/// hold `sketch`.
fn drawn(what: &str, app: &App, size: (u16, u16), sketch: &str) {
    for (theme, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
        let drawn = rows(&buffer(app, &theme, size.0, size.1));
        let what = format!("{what}, {}×{}, {colors}", size.0, size.1);
        println!("\n== {what}\n{}", drawn.join("\n"));
        assert_holds(&drawn, sketch, &what);
    }
}

/// The list above is picked from already, and the keys are in the one below.
#[test]
fn what_you_pick_from() {
    let sketch = "       Set a card's workflow
       The card starts it in ready. Nothing starts now.

       card
       (x) #64  Rotate JWT signing keys
       ( ) #65  Audit session cookies
       ( ) #63  Document the CSV columns
       ( ) #61  Export endpoint GET /orders.csv

       workflow
     › ( ) feature  its steps: build
       ( ) none     the factory's workflow for cards

          set the workflow · needs workflow";
    drawn("two lists", &picking(), (80, 24), sketch);
}

/// A field shows up to four rows, or two where there's no room for those,
/// and counts the others at its name: the rows at the cursor while you
/// write in it, else its first.
#[test]
fn a_long_field_says_what_is_out_of_view() {
    let mut app = ticking();
    press(&mut app, KeyCode::Tab);
    let words = "What ships and when, one line for each shop. ";
    type_text(&mut app, &words.repeat(10));
    let end = "       what it's for · may stay empty · ↑ 4
       ▌ one line for each shop. What ships and when, one line for each
       ▌ shop. What ships and when, one line for each shop. What ships
       ▌ and when, one line for each shop. What ships and when, one line
     › ▌ for each shop.";
    drawn("its end", &app, (80, 24), end);
    for _ in 0..5 {
        press(&mut app, KeyCode::Up);
    }
    let between = "       what it's for · may stay empty · ↑ 2 ↓ 2
     › ▌ each shop. What ships and when, one line for each shop. What
       ▌ ships and when, one line for each shop. What ships and when,
       ▌ one line for each shop. What ships and when, one line for each
       ▌ shop. What ships and when, one line for each shop. What ships";
    drawn("on its way up", &app, (80, 24), between);
    press(&mut app, KeyCode::Tab);
    let start = "      what it's for · may stay empty · ↓ 6
      ▌ What ships and when, one line for each shop.
      ▌ What ships and when, one line for each shop.
      ▌ What ships and when, one line for each shop.
      ▌ What ships and when, one line for each shop.

    › ⏎  make the channel · needs bots";
    drawn("its start", &app, (60, 20), start);
}

/// A form loses its blank rows before it cuts a field shorter.
#[test]
fn a_blank_row_goes_before_the_rows_of_a_field() {
    let mut app = instructing();
    type_text(&mut app, &"orders ".repeat(40));
    let whole = "      bots.

      what it's for · a line or two · ↑ 3
      ▌ orders orders orders orders orders orders
      ▌ orders orders orders orders orders orders
      ▌ orders orders orders orders orders orders
    › ▌ orders orders orders orders";
    drawn("whole", &app, (60, 17), whole);
    let close = "      bots.
      what it's for · a line or two · ↑ 3
      ▌ orders orders orders orders orders orders";
    drawn("without the blank row", &app, (60, 16), close);
    let cut = "      bots.
      what it's for · a line or two · ↑ 5
      ▌ orders orders orders orders orders orders
    › ▌ orders orders orders orders

         save the instructions";
    drawn("cut", &app, (60, 15), cut);
}
