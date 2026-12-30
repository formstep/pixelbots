//! A card's page in each of its states (docs/design/project-screens.md,
//! part 1), the rows of the sketch among them.

use super::{assert_holds, in_80_columns, rows};
use crate::tui::app::{App, Msg};
use crate::tui::card_page::tests::unopened::{
    unopened, unopened_at_length, unopened_without_a_text,
};
use crate::tui::card_page::tests::written::{
    confirming, in_a_workflow, interrupted, waiting_for_a_card,
};
use crate::tui::card_page::tests::{
    BIG, SMALL, Size, asking, asks_for, at_work, broken_off, ended_twice, ends, in_backlog,
    long_text, resize, silent,
};
use crate::tui::keys::tests::{press, type_text};
use crate::tui::messages::Page;
use crate::tui::mouse::tests::click_on;
use crate::tui::theme::Theme;
use crate::tui::view::chat::card::tests::{nothing_said, with_all_its_history, written};
use crate::tui::view::tests::buffer;
use forge_proto::{Actor, RunStatus};
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App);

const STATES: &[State] = &[
    ("a. In Backlog, with a note of yours", in_backlog),
    ("a, while you write", || {
        let mut app = in_backlog();
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "And on the tablet it's an icon.");
        app
    }),
    ("a, the text yours", || written(&Actor::You, false, TEXT)),
    ("a, the text yours and nothing said", || {
        let mut app = written(&Actor::You, false, TEXT);
        nothing_said(&mut app, 84);
        app
    }),
    ("a, by a run that had read untrusted content", || {
        written(&Actor::Bot("lead".into()), true, TEXT)
    }),
    ("a, the text yours and the title tainted", || {
        written(&Actor::You, true, TEXT)
    }),
    ("a, the text Forge's and the title tainted", || {
        written(&Actor::Forge, true, TEXT)
    }),
    ("a, no text and the title tainted", || {
        written(&Actor::You, true, "")
    }),
    ("a, its history folded", with_all_its_history),
    ("a, its history shown", || {
        let mut app = with_all_its_history();
        press(&mut app, KeyCode::Char('v'));
        app
    }),
    ("b. At work", at_work),
    ("b, with an ask", asking),
    ("c. A run ended, and one before it", ended_twice),
    ("c, the first run opened", ended_twice),
    ("d. Failed", || broken_off(RunStatus::Failed)),
    ("d. Stopped", || broken_off(RunStatus::Cancelled)),
    ("e. A long text, as the card opens", long_text),
    ("e. A long text, after home", long_text),
    ("Loading", || {
        let mut app = at_work();
        app.logs.remove("#83");
        app
    }),
    ("No text at all", || {
        let mut app = in_backlog();
        app.logs.remove("#84");
        asks_for(&mut app, "");
        app.update(Msg::History {
            channel: "#84".into(),
            page: Page::new(Vec::new()),
        });
        app
    }),
    ("Failed before it wrote anything", || {
        silent(RunStatus::Failed, 3)
    }),
    ("Stopped before it did anything", || {
        silent(RunStatus::Cancelled, 0)
    }),
    ("Its run ended while you read", followed),
    ("Its run ended while you read, one click", followed),
    ("Its run ended while you read, two clicks", followed),
    ("Its run ended while you read, three clicks", followed),
    ("Its workflow goes", in_a_workflow),
    ("Its workflow goes, while you write", || {
        writing(in_a_workflow())
    }),
    ("Its run was interrupted", interrupted),
    ("Its run was interrupted, while you write", || {
        writing(interrupted())
    }),
    ("It waits for a card", waiting_for_a_card),
    ("It waits for a card, while you write", || {
        writing(waiting_for_a_card())
    }),
    ("Its workflow, as you confirm it", || {
        confirming(Some("workflow `feature` works on #80"))
    }),
    ("Its details didn't load", unopened),
    ("Its details didn't load, after home", unopened),
    ("Its details didn't load, a long reason", unopened_at_length),
    ("Its details didn't load, no text", unopened_without_a_text),
];

const TEXT: &str = "A button over the list of orders that downloads what the list shows, with \
                    its filters.\n\n1. It's called Export\n2. Without an order it isn't there";

fn writing(mut app: App) -> App {
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "And the time zone?");
    app
}

/// Those where you pressed `home`, which goes by what fits in the terminal.
const AT_HOME: &[&str] = &[
    "e. A long text, after home",
    "Its details didn't load, after home",
    "Its details didn't load, a long reason",
];

/// The lines clicked one after another in some of them.
const CLICKS: &[(&str, &[&str])] = &[
    ("c, the first run opened", &["· 6 earlier messages"]),
    ("Its run ended while you read, one click", &[STEPS]),
    ("Its run ended while you read, two clicks", &[STEPS; 2]),
    ("Its run ended while you read, three clicks", &[STEPS; 3]),
];

/// The end of the line that counts the steps of #83's run, and where that
/// has too little room to name them.
const STEPS: &str = "9 reads";
const STEPS_IN_SHORT: &str = "14 steps";

fn followed() -> App {
    let mut app = at_work();
    ends(&mut app, RunStatus::Completed);
    app
}

/// The state called `name`, come to in a terminal of `size`.
fn state(name: &str, size: Size) -> App {
    let state = STATES.iter().find(|(state, _)| *state == name);
    let (_, state) = state.expect("a state");
    let mut app = state();
    let open = app.card_page().expect("a card");
    if !app.has_started(open) {
        // Where it opens goes by whether the text fits in this size.
        app.board.place = None;
    }
    resize(&mut app, size);
    if AT_HOME.contains(&name) {
        press(&mut app, KeyCode::Home);
    }
    let clicks = CLICKS.iter().filter(|(state, _)| *state == name);
    for line in clicks.flat_map(|(_, lines)| *lines) {
        let shown = rows(&buffer(&app, &Theme::color(), size.0, size.1));
        let whole = shown.iter().any(|row| row.contains(line));
        click_on(&mut app, if whole { line } else { STEPS_IN_SHORT });
    }
    app
}

fn drawn(name: &str, size: Size, t: &Theme) -> Vec<String> {
    rows(&buffer(&state(name, size), t, size.0, size.1))
}

#[test]
fn a_cards_page_as_drawn() {
    for (name, _) in STATES {
        for size in [(60, 20), SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let shown = drawn(name, size, &t);
                let (width, height) = size;
                println!("\n== {name}, {width}×{height}, {colors}\n");
                println!("{}", shown.join("\n"));
            }
        }
    }
    for t in [Theme::color(), Theme::plain()] {
        for (name, sketch) in SKETCHES {
            let shown = in_80_columns(&mut state(name, SMALL), &t);
            assert_holds(&shown, sketch, name);
        }
        for (name, sketch) in PROMPTS {
            assert_holds(&drawn(name, SMALL, &t), sketch, name);
        }
    }
}

/// The rows under a page, at 80×24.
const PROMPTS: &[(&str, &str)] = &[
    (
        "a, while you write",
        "── a note: it starts nobody ────────────────────────────────────────────────────
 ❯ And on the tablet it's an icon.
────────────────────────────────────────────────────────────────────────────────",
    ),
    (
        "e. A long text, after home",
        "────────────────────────────────────────────────────── ↓ newer messages pgdn ───
 ❯ Write to developer: it reads it when its run ends · @ another bot",
    ),
];

/// The sketch's rows of a state, in 80 columns.
const SKETCHES: &[(&str, &str)] = &[
    (
        "a, the text yours",
        "   #84 Export button on the orders page
   backlog · ▚▄▞ developer · waits for #83

   A button over the list of orders that downloads what the list shows, with
   its filters.

   1. It's called Export
   2. Without an order it isn't there

   ──────────────────────────────────────────────────────────────────────────

     ▌ you
     ▌ Not on the phone's layout yet: the bar is full there.
",
    ),
    (
        "a, by a run that had read untrusted content",
        "   ▟█▙ written by lead · ! tainted
     │ A button over the list of orders that downloads what the list shows,",
    ),
    (
        "a, the text yours and the title tainted",
        "   #84 Export button on the orders page
   ! tainted title · backlog · ▚▄▞ developer · waits for #83

   A button over the list of orders that downloads what the list shows, with
   its filters.

   1. It's called Export
   2. Without an order it isn't there

   ──────────────────────────────────────────────────────────────────────────

     ▌ you
     ▌ Not on the phone's layout yet: the bar is full there.
",
    ),
    (
        "a, the text Forge's and the title tainted",
        "   ! tainted title · backlog · ▚▄▞ developer · waits for #83

   written by forge
   A button over the list of orders that downloads what the list shows, with",
    ),
    (
        "a, no text and the title tainted",
        "   #84 Export button on the orders page
   ! tainted · backlog · ▚▄▞ developer · waits for #83

     ▌ you",
    ),
    (
        "Its details didn't load, no text",
        "   title by someone · backlog · ▚▄▞ developer · waits for #83
   × who wrote its title didn't load: can't reach forged
",
    ),
    (
        "a. In Backlog, with a note of yours",
        "   #84 Export button on the orders page
   backlog · ▚▄▞ developer · waits for #83

   ▟█▙ written by lead
     │ A button over the list of orders that downloads what the list shows,
     │ with its filters.
     │
     │ • It's called Export, and stands right of the search field
     │ • While the file is made it says so, and can't be pressed again
     │ • Without an order in the list it isn't there

   ──────────────────────────────────────────────────────────────────────────

     ▌ you
     ▌ Not on the phone's layout yet: the bar is full there.
",
    ),
    (
        "b. At work",
        "   #83 Semicolons, not commas
   in progress · ▚▄▞ developer · then #84 starts
   … what it asks for is above · home
     │ Excel in German and Norwegian opens a CSV with commas as one column.
     │ Shops there need semicolons; the others keep their commas.

   ──────────────────────────────────────────────────────────────────────────

   ▚▄▞ developer
     │ I'll start with how the writer quotes a field today.

     │ The separator is an argument of the writer, so that's one line. The
     │ quotes are the real work: an address has commas in it.
       · 2 edits · 9 reads · 3 commands
   ▚▄▞ working…

     ▌ you · developer reads it when its run ends
     ▌ Keep the comma for the API: only the download changes.",
    ),
    (
        "c. A run ended, and one before it",
        "   #80 Export endpoint GET /orders.csv
   in progress · ▚▄▞ developer · then #83 starts
   … what it asks for is above · home

   ──────────────────────────────────────────────────────────────────────────

   ▚▄▞ developer
     │ The endpoint works, and streams: 200k rows take 3 s and 40 MB. Dates
     │ are written as 2026-12-25.
       · 6 earlier messages · 4 edits · 31 reads · 5 commands · × 1 failed

     ▌ you
     ▌ Dates as the shop writes them, please: 25.12.2026.

   ▚▄▞ developer
     │ Dates follow the shop's country now, and so do decimal commas. The
     │ tests cover four countries. `cargo test -p export` passes.
       · 2 earlier messages · 2 edits · 8 reads · 2 commands",
    ),
    (
        "c, the first run opened",
        "   … what it asks for is above · home
     │ The test's shop had no country. I gave it one; the code was right.

       run      cargo test -p export

     │ The endpoint works, and streams: 200k rows take 3 s and 40 MB. Dates
     │ are written as 2026-12-25.
       · 6 earlier messages · 4 edits · 31 reads · 5 commands · × 1 failed

     ▌ you",
    ),
    (
        "d. Failed",
        "   ▚▄▞ developer
     │ I'll run the whole suite once more before I write it up.
       · 3 earlier messages · 1 edit · 4 commands
       × failed 14:52 · its budget of 2 hours is used up",
    ),
    (
        "d. Stopped",
        "   ▚▄▞ developer
     │ I'll run the whole suite once more before I write it up.
       · 3 earlier messages · 1 edit · 4 commands
       ■ stopped 14:40",
    ),
    (
        "e. A long text, after home",
        "   #83 Semicolons, not commas
   in progress · ▚▄▞ developer · then #84 starts
",
    ),
    (
        "Failed before it wrote anything",
        "   ▚▄▞ developer
       · 3 reads
       × failed 14:40 · claude exited with 1",
    ),
    (
        "Stopped before it did anything",
        "   ▚▄▞ developer
       ■ stopped 14:40",
    ),
];
