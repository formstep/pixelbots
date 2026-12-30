//! A project a bot proposes, and a change to one (spec §8.4, DESIGN.md's
//! "Plan card"): on Waiting and in a project's chat, from its start and
//! read to its end, and the new project's board after your yes. Before them
//! `/new-project` and the sidebar's `+ new project`, which ask for one.

use super::rows;
use crate::tui::app::{App, Focus, Msg};
use crate::tui::board::tests::{card, running};
use crate::tui::card_page::tests::{BIG, SMALL};
use crate::tui::keys::tests::{press, type_text};
use crate::tui::places::Place;
use crate::tui::plan::tests::{change, in_chat, in_waiting, plan, plan_ask};
use crate::tui::project::tests::cards_of;
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::theme::Theme;
use crate::tui::view::{self, tests::buffer};
use forge_proto::{
    Actor, CardColumn, CardInfo, LEAD_CHAT, PlanAsk, PlanThen, ProjectInfo, RunStatus,
};
use ratatui::crossterm::event::KeyCode;

type Size = (u16, u16);
type State = (&'static str, fn(Size) -> App, &'static str);

fn waiting(plan: PlanAsk, size: Size) -> App {
    in_waiting(plan_ask(31, plan), size)
}

fn read_to_the_end(mut app: App) -> App {
    for _ in 0..12 {
        press(&mut app, KeyCode::PageDown);
    }
    app
}

fn from_outside() -> PlanAsk {
    let mut plan = plan();
    plan.tainted = true;
    for card in &mut plan.cards {
        card.then = PlanThen::Backlog;
    }
    plan
}

fn cant_be_made() -> PlanAsk {
    PlanAsk {
        stale: Some("there's a project called `csv-export` already".into()),
        ..plan()
    }
}

fn after_your_yes(size: Size) -> App {
    let mut app = read_to_the_end(waiting(plan(), size));
    press(&mut app, KeyCode::Char('y'));
    app.update(Msg::Answered {
        id: 31,
        reply: Ok(()),
    });
    app.update(Msg::Asks(Vec::new()));
    let made = ProjectInfo {
        about: plan().instructions,
        ..project("csv-export", &["developer", "qa", "designer"])
    };
    app.update(listed(vec![shop(&["developer"]), made]));
    let cards = (1..).zip(plan().cards).map(|(number, planned)| {
        let column = match planned.then {
            PlanThen::Starts => CardColumn::InProgress,
            PlanThen::Waits => CardColumn::Ready,
            PlanThen::Backlog => CardColumn::Backlog,
        };
        let card = CardInfo {
            assignee: Some(Actor::Bot(planned.bot)),
            blocked_by: planned.after,
            created_by: Actor::Bot("lead".into()),
            ..card(number, column, &planned.title)
        };
        if number == 1 {
            running(card, 32, RunStatus::Running)
        } else {
            card
        }
    });
    cards_of(&mut app, "csv-export", cards.collect());
    app
}

/// The factory's chat, with `/new` typed.
fn the_command(_: Size) -> App {
    let mut app = view::tests::app();
    app.go_to_chat(LEAD_CHAT, Focus::Typing);
    type_text(&mut app, "/new");
    app
}

/// `shop`'s board, the keys on the places.
fn among_the_places((width, height): Size) -> App {
    let mut app = view::tests::app();
    app.update(Msg::Resized { width, height });
    cards_of(&mut app, "shop", Vec::new());
    app.go_to_place(&Place::Project("shop".into()), Focus::Places);
    app
}

fn on_the_row(size: Size) -> App {
    let mut app = among_the_places(size);
    press(&mut app, KeyCode::Down);
    app
}

fn opened(size: Size) -> App {
    let mut app = on_the_row(size);
    press(&mut app, KeyCode::Enter);
    app
}

fn without_projects(size: Size) -> App {
    let mut app = among_the_places(size);
    app.update(listed(Vec::new()));
    app.go_to_place(&Place::Waiting, Focus::Places);
    app
}

/// Each state, and rows of it at 80×24.
const STATES: &[State] = &[
    ("The command", the_command, "/new-project"),
    (
        "The row among the places",
        among_the_places,
        "\
   projects
 ›     shop
    +  new project


   bots
   ▟█▙ lead",
    ),
    (
        "The row, lit",
        on_the_row,
        "\
   projects
       shop
 ›  +  new project


   bots
   ▟█▙ lead",
    ),
    ("The row, opened", opened, " ❯ /new-project"),
    (
        "The row without a project",
        without_projects,
        "\
   projects
    +  new project


   bots",
    ),
    (
        "On Waiting",
        |size| waiting(plan(), size),
        "\
       ◆ proposes the project csv-export
       bots     developer, qa, designer
       are told Customers can export their orders as CSV, so that their
                bookkeeping opens them without work by hand.
       in       /src/shop
       starts   1 developer · Export endpoint GET /orders.csv
                  It streams, as a shop may have 200,000 orders. Only the
                  owner may call it.
       waits    2 developer after 1 · Semicolons, not commas
                  Excel in German and Norwegian opens commas as one column.
       waits    3 developer after 2 · Export button on the orders page
                  Right of the search field. It downloads what the list
                  shows.
       waits    4 qa after 3 · Check the file in Excel
       … 6 more lines · pgdn: 2 cards
         y  make it · read to its end first
         n  not this · nothing is made",
    ),
    (
        "On Waiting, at its end",
        |size| read_to_the_end(waiting(plan(), size)),
        "\
       backlog  5 designer · The export's empty state
                  What you see without an order.
       backlog  6 developer · A month's orders
                  Let the owner pick the month.
         y  make it · starts developer on card 1
         n  not this · nothing is made",
    ),
    (
        "After reading from outside",
        |size| waiting(from_outside(), size),
        "\
       ◆ proposes the project csv-export
       ! lead had read something from outside: nothing starts, and its cards
       go to Backlog, marked.
       bots     developer, qa, designer",
    ),
    (
        "After reading from outside, at its end",
        |size| read_to_the_end(waiting(from_outside(), size)),
        "\
       ◆ proposes the project csv-export
       ! lead had read something from outside: nothing starts, and its cards
       go to Backlog, marked.
       … 8 lines above · pgup: the project, 1 card",
    ),
    (
        "It can't be made any more",
        |size| waiting(cant_be_made(), size),
        "\
       … 6 more lines · pgdn: 2 cards
       ! there's a project called `csv-export` already
         n  not this · nothing is made",
    ),
    (
        "In a project's chat",
        |size| in_chat(plan_ask(31, plan()), size),
        "◆ lead proposes the project csv-export",
    ),
    (
        "After your yes",
        after_your_yes,
        "   csv-export  › board    chat    about",
    ),
    (
        "A change to a project",
        |size| in_waiting(change(2), size),
        "\
       ◆ proposes a change to the project shop
       bots     developer, qa
       were     developer
          1 + Rule 1.
          2 + Rule 2.
         y  change it · for every run from now on
         n  leave it as it is",
    ),
];

#[test]
fn a_plan_as_drawn() {
    for (name, state, sketch) in STATES {
        for size in [(60, 20), SMALL, BIG, (164, 44)] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let app = state(size);
                let shown = rows(&buffer(&app, &t, size.0, size.1)).join("\n");
                println!("\n== {name}, {}×{}, {colors}\n\n{shown}", size.0, size.1);
                let sketched = size == SMALL && colors == "color";
                let holds = !sketched || shown.contains(sketch);
                assert!(holds, "{name} isn't as sketched:\n{shown}\n\n{sketch}");
            }
        }
    }
}
