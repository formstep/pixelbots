//! The board's forms at each size, beside designer's sketch (card #80).

use super::super::Theme;
use super::super::tests::buffer;
use super::{assert_holds, rows};
use crate::tui::app::{App, Msg};
use crate::tui::board::form_tests::{adding, answer, assigning, editing, send};
use crate::tui::keys::tests::{ctrl, press, run, type_text};
use forge_proto::RunStatus;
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

/// `sketch` moved `by` columns.
fn moved(sketch: &str, by: usize) -> String {
    let row = |row: &str| match row {
        "" => String::new(),
        row => format!("{}{row}", " ".repeat(by)),
    };
    sketch.lines().map(row).collect::<Vec<_>>().join("\n")
}

#[test]
fn what_a_card_holds() {
    let app = editing();
    let sketch = "       Edit #61

     › title       ▌ Export endpoint GET /orders.csv
       description ▌ Paid orders of one day, as CSV.↵Same filters as the
                   ▌ orders page.
       priority    ( ) low
                   (x) normal
                   ( ) high
                   ( ) urgent
       labels      ▌ api, export
       due         ▌ e.g. 2026-12-31
       blocked by  ▌ #60

          save #61 · nothing changed yet";
    drawn("a card's parts", &app, (80, 24), sketch);
    drawn("a card's parts", &app, (108, 40), &moved(sketch, 14));
    // The blank row under the title goes first.
    let narrow = "      Edit #61
    › title       ▌ Export endpoint GET /orders.csv
      description ▌ Paid orders of one day, as
                  ▌ CSV.↵Same filters as the orders
                  ▌ page.
      priority    ( ) low
                  (x) normal
                  ( ) high
                  ( ) urgent
      labels      ▌ api, export
      due         ▌ e.g. 2026-12-31
      blocked by  ▌ #60

         save #61 · nothing changed yet";
    drawn("a card's parts", &app, (60, 20), narrow);
}

/// Nothing else on the page names `alt+⏎`, so Forge's state shrinks before
/// it goes.
#[test]
fn how_to_start_a_line_stays_while_a_bot_works() {
    let mut app = editing();
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    app.runs = vec![run(8, "all", RunStatus::Running)];
    press(&mut app, KeyCode::Down);
    let wide = "   ↑/↓ move   ⏎ next   alt+⏎ new line   esc close               ● Forge is on";
    drawn("the description's keys", &app, (80, 24), wide);
    let narrow = "   ↑/↓ move   ⏎ next   alt+⏎ new line   esc close    ● on";
    drawn("the description's keys", &app, (60, 20), narrow);
}

/// A field shows up to four rows, or two where there's no room for those,
/// and counts the others: the rows at the cursor while you write in it, else
/// its first.
#[test]
fn a_long_description_says_what_is_out_of_view() {
    let mut app = editing();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, &" Then a word on every column of it.".repeat(14));
    let end = "       description ▌ column of it. Then a word on every column of it.
       ↑ 8         ▌ Then a word on every column of it. Then a word on
                   ▌ every column of it. Then a word on every column of
     ›             ▌ it.
       priority    ( ) low";
    drawn("its end", &app, (80, 24), end);
    // No blank row comes back under the title for the ones it lost.
    let end = "      Edit #61
      title       ▌ Export endpoint GET /orders.csv
      description ▌ Then a word on every column of
    › ↑ 17        ▌ it.
      priority    ( ) low";
    drawn("its end", &app, (60, 20), end);
    for _ in 0..9 {
        press(&mut app, KeyCode::Up);
    }
    let between = "     › description ▌ Then a word on every column of it. Then a word on
       ↑ 2 ↓ 6     ▌ every column of it. Then a word on every column of
                   ▌ it. Then a word on every column of it. Then a word
                   ▌ on every column of it. Then a word on every column
       priority    ( ) low";
    drawn("on its way up", &app, (80, 24), between);
    press(&mut app, KeyCode::Tab);
    let start = "      description ▌ Paid orders of one day, as
      ↓ 17        ▌ CSV.↵Same filters as the orders
      priority    ( ) low
    ›             (x) normal";
    drawn("its start", &app, (60, 20), start);
}

/// What's wrong with a part is said under the last line, where forged's
/// refusals are too.
#[test]
fn why_a_card_isnt_saved_stands_under_the_last_line() {
    let mut app = editing();
    ctrl(&mut app, 'u');
    press(&mut app, KeyCode::Enter);
    let sketch = "       blocked by  ▌ #60

          save #61 · needs title
       ×  title: it can't stay empty";
    drawn("no title", &app, (80, 24), sketch);

    type_text(&mut app, "Export orders as CSV");
    send(&mut app);
    let why = "card #61 changed since you opened it (version 4, now 5); open it again";
    answer(&mut app, Err(why));
    let sketch = "     › ⏎  save #61's title
       ×  card #61 changed since you opened it (version 4, now 5); open
          it again";
    drawn("changed meanwhile", &app, (80, 24), sketch);
}

/// A form with the names above its parts loses its blank rows before it
/// cuts a field shorter, too.
#[test]
fn a_blank_row_goes_before_the_rows_of_a_field() {
    let mut app = adding();
    type_text(&mut app, &"orders ".repeat(40));
    let whole = "      It starts once you give it to a bot.

      title · ↑ 3
      ▌ orders orders orders orders orders orders";
    drawn("whole", &app, (60, 16), whole);
    let close = "      It starts once you give it to a bot.
      title · ↑ 3
      ▌ orders orders orders orders orders orders";
    drawn("without the blank row", &app, (60, 15), close);
    let cut = "      It starts once you give it to a bot.
      title · ↑ 5
      ▌ orders orders orders orders orders orders
    › ▌ orders orders orders orders

         make the card in ready";
    drawn("cut", &app, (60, 14), cut);
}
