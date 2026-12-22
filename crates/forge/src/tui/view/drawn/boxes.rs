//! The board's forms at each size, beside designer's sketch (card #80).

use super::super::Theme;
use super::super::tests::buffer;
use super::{assert_holds, rows};
use crate::tui::app::App;
use crate::tui::board::form_tests::{adding, assigning};
use crate::tui::keys::tests::press;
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

#[test]
fn a_new_card() {
    let sketch = "       New card in ready
       It starts once you give it to a bot.

       title
     › ▌ e.g. Export orders as CSV

          make the card · needs title";
    drawn("a new card", &adding(), (80, 24), sketch);
    let narrow: Vec<&str> = sketch.lines().map(|l| l.get(1..).unwrap_or(l)).collect();
    drawn("a new card", &adding(), (60, 20), &narrow.join("\n"));
}

#[test]
fn who_a_card_is_for() {
    let mut app = assigning();
    let sketch = "       Assign #63 “Document the CSV columns”
       It starts its bot or workflow when #61 is done.

       who · now developer
       ( ) 1 ✻ architect      Keeps the codebase's structure sound
       ( ) 2 ❋ designer       Mocks screens before they're built
     › (x) 3 ✢ developer      Builds features and fixes bugs
       ( ) 4 ✶ domain-expert  Keeps the glossary
       ( ) 5 ✹ lead           Turns requests into specs and cards
       ( ) 6 ✷ ops            Watches production
       ( ) 7 ✺ qa             Tests the app
       ( ) 8 ❉ retro-bot      Looks back after work and proposes changes
       ( ) 9 ✽ reviewer       Reviews every change
       ( )     you            yourself; starts nothing
       ( )     nobody         nobody's card

          assign #63 · developer has it";
    drawn("who a card is for", &app, (80, 24), sketch);
    let narrow = "      Assign #63 “Document the CSV columns”
      It starts its bot or workflow when #61 is done.

      who · now developer
      ( ) 1 ✻ architect      Keeps the codebase's str…
      ( ) 2 ❋ designer       Mocks screens before the…
    › (x) 3 ✢ developer      Builds features and fixe…
      ( ) 4 ✶ domain-expert  Keeps the glossary
      ( ) 5 ✹ lead           Turns requests into spec…
      ( ) 6 ✷ ops            Watches production
      ( ) 7 ✺ qa             Tests the app
      ↓ 4 more

         assign #63 · developer has it";
    drawn("who a card is for", &app, (60, 20), narrow);
    press(&mut app, KeyCode::Char('5'));
    let picked = "       ( )     nobody         nobody's card

     › ⏎  assign #63 to lead · starts when #61 is done";
    drawn("who a card is for, picked", &app, (80, 24), picked);
}

/// A long title is cut inside its quotes, on the one row.
#[test]
fn a_long_title_stays_in_its_quotes() {
    let mut app = assigning();
    press(&mut app, KeyCode::Esc);
    let mut board = app.board.info.clone().expect("a board");
    for card in &mut board.cards {
        card.title = "Document every column of the CSV export for the shops that read it".into();
    }
    app.board.loaded(board);
    press(&mut app, KeyCode::Char('@'));
    let sketch = "      Assign #63 “Document every column of the CSV e…”
      It starts its bot or workflow when #61 is done.";
    drawn("a long title", &app, (60, 20), sketch);
}
