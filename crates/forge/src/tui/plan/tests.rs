pub(crate) mod bot;

use crate::tui::app::{App, Effect, Msg, Request, Screen};
use crate::tui::keys::asks::tests::{ask, settle};
use crate::tui::keys::tests::{hint_line, in_shop, press, with_bots};
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::view::tests::screen;
use crate::tui::wheel::Turn;
use forge_proto::{
    ApprovalInfo, Ask, DiffKind, DiffLine, GrantScope, PlanAsk, PlanCard, PlanThen,
    ProjectChangeAsk, Was,
};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Position;

/// The plan of the drawings (part 7 of docs/design/project-screens.md).
pub(crate) fn plan() -> PlanAsk {
    use PlanThen::{Backlog, Starts, Waits};
    let card = |title: &str, text: &str, bot: &str, after: &[u64], then| PlanCard {
        title: title.into(),
        text: text.into(),
        bot: bot.into(),
        after: after.to_vec(),
        then,
        work: format!("a run of {bot}"),
    };
    PlanAsk {
        by: "lead".into(),
        project: "csv-export".into(),
        instructions: "Customers can export their orders as CSV, so that their bookkeeping opens \
                       them without work by hand."
            .into(),
        new_bots: Vec::new(),
        bots: ["developer", "qa", "designer"].map(String::from).to_vec(),
        folder: Some("shop".into()),
        path: Some("/src/shop".into()),
        cards: vec![
            card(
                "Export endpoint GET /orders.csv",
                "It streams, as a shop may have 200,000 orders. Only the owner may call it.",
                "developer",
                &[],
                Starts,
            ),
            card(
                "Semicolons, not commas",
                "Excel in German and Norwegian opens commas as one column.",
                "developer",
                &[1],
                Waits,
            ),
            card(
                "Export button on the orders page",
                "Right of the search field. It downloads what the list shows.",
                "developer",
                &[2],
                Waits,
            ),
            card(
                "Check the file in Excel",
                "Open an export of three shops in Excel, and say what's wrong.",
                "qa",
                &[3],
                Waits,
            ),
            card(
                "The export's empty state",
                "What you see without an order.",
                "designer",
                &[],
                Backlog,
            ),
            card(
                "A month's orders",
                "Let the owner pick the month.",
                "developer",
                &[],
                Backlog,
            ),
        ],
        sets_off: Vec::new(),
        tainted: false,
        stale: None,
    }
}

/// `plan` as an ask of the lead in the factory's chat.
pub(crate) fn plan_ask(id: u64, plan: PlanAsk) -> ApprovalInfo {
    ApprovalInfo {
        requested_by: "lead".into(),
        ask: Ask::Plan(Box::new(plan)),
        ..ask(id, "all", "", &[])
    }
}

/// `asked` where it stands, in a terminal this big, settled.
fn sized(mut app: App, asked: ApprovalInfo, (width, height): (u16, u16)) -> App {
    app.update(Msg::Resized { width, height });
    app.update(Msg::Asks(vec![asked]));
    settle(&mut app);
    app
}

pub(crate) fn in_waiting(asked: ApprovalInfo, size: (u16, u16)) -> App {
    let mut app = sized(with_bots(), asked, size);
    app.open_waiting();
    settle(&mut app);
    app
}

pub(crate) fn in_chat(asked: ApprovalInfo, size: (u16, u16)) -> App {
    let channel = Some("shop".into());
    sized(in_shop(), ApprovalInfo { channel, ..asked }, size)
}

fn made(id: u64) -> [Effect; 1] {
    [Effect::Request(Request::Resolve {
        id,
        answer: GrantScope::Once,
        command: None,
    })]
}

#[test]
fn a_plan_taller_than_its_room_is_made_only_once_its_end_was_in_view() {
    let size = (80, 24);
    for mut app in [
        in_waiting(plan_ask(7, plan()), size),
        in_chat(plan_ask(7, plan()), size),
    ] {
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("make it · read to its end first"), "{shown}");
        assert!(shown.contains("not this · nothing is made"), "{shown}");
        assert!(shown.contains("more lines · pgdn: "), "{shown}");
        assert!(hint_line(&app).contains("pgup/pgdn read"));
        let keys = hint_line(&app);
        assert!(!keys.contains("y make") && !keys.contains("y, n"), "{keys}");
        assert_eq!(press(&mut app, KeyCode::Char('y')), []);
        // Picked, `⏎` doesn't give it either.
        press(&mut app, KeyCode::Down);
        if app.screen == Screen::Chat {
            assert_eq!(press(&mut app, KeyCode::Enter), []);
        }

        for _ in 0..8 {
            press(&mut app, KeyCode::PageDown);
        }
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("Let the owner pick the month."), "{shown}");
        assert!(shown.contains("· pgup: the project"), "{shown}");
        assert!(shown.contains("◆ "), "its title stays: {shown}");
        let yes = "make it · starts developer on card 1";
        assert!(shown.contains(yes), "{shown}");

        // Read back, it's still been read.
        press(&mut app, KeyCode::PageUp);
        assert!(screen(&app, 80, 24).contains(yes));
        assert_eq!(press(&mut app, KeyCode::Char('y')), made(7));
    }
}

#[test]
fn a_no_waits_for_nothing() {
    let mut app = in_waiting(plan_ask(7, plan()), (80, 24));
    let refused = press(&mut app, KeyCode::Char('n'));
    let no = GrantScope::Deny;
    assert!(
        matches!(&*refused, [Effect::Request(Request::Resolve { id: 7, answer, .. })] if *answer == no),
        "{refused:?}"
    );
}

#[test]
fn a_plan_that_all_fits_has_nothing_to_read_first() {
    let mut app = in_waiting(plan_ask(7, plan()), (120, 40));
    let shown = screen(&app, 120, 40);
    assert!(!shown.contains("read to its end first"), "{shown}");
    assert!(!hint_line(&app).contains("pgup/pgdn"));
    assert_eq!(press(&mut app, KeyCode::Char('y')), made(7));
}

/// forged says it's made and lists it in either order.
#[test]
fn your_yes_shows_the_new_projects_board_unless_you_went_on() {
    let taken = || Msg::Answered {
        id: 7,
        reply: Ok(()),
    };
    let both = || listed(vec![shop(&["developer"]), project("csv-export", &[])]);
    let yes = || {
        let mut app = in_waiting(plan_ask(7, plan()), (120, 40));
        assert_eq!(press(&mut app, KeyCode::Char('y')), made(7));
        app
    };
    for msgs in [[taken(), both()], [both(), taken()]] {
        let mut app = yes();
        for msg in msgs {
            assert_eq!(app.screen, Screen::Waiting);
            app.update(msg);
        }
        assert_eq!(app.in_project(), Some("csv-export"));
        assert_eq!(app.screen, Screen::Project);
        // It's gone to once.
        app.open_waiting();
        app.update(both());
        assert_eq!(app.screen, Screen::Waiting);
    }

    let mut app = yes();
    press(&mut app, KeyCode::Up);
    app.update(both());
    app.update(taken());
    assert_eq!(app.in_project(), None, "you went on");

    // Refused, or a no: there's none.
    let mut app = yes();
    app.update(Msg::Answered {
        id: 7,
        reply: Err("a bot has left; nothing was made".into()),
    });
    app.update(both());
    assert_eq!(app.in_project(), None);
}

/// Another plan's end says nothing of this one's.
#[test]
fn each_plan_is_read_by_itself() {
    let mut app = in_waiting(plan_ask(7, plan()), (80, 24));
    for _ in 0..8 {
        press(&mut app, KeyCode::PageDown);
    }
    app.update(Msg::Asks(vec![plan_ask(8, plan())]));
    settle(&mut app);
    assert_eq!(press(&mut app, KeyCode::Char('y')), []);
    assert!(screen(&app, 80, 24).contains("read to its end first"));
}

#[test]
fn the_wheel_and_a_click_read_on_in_it() {
    for (mut app, at) in [
        (in_waiting(plan_ask(7, plan()), (80, 24)), (50, 12)),
        (in_chat(plan_ask(7, plan()), (80, 24)), (50, 12)),
    ] {
        screen(&app, 80, 24);
        let at = Position::new(at.0, at.1);
        app.wheel(Turn { at, notches: 1 });
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("… 3 lines above · pgup"), "{shown}");
        crate::tui::mouse::tests::click_on(&mut app, "· pgdn");
        let shown = screen(&app, 80, 24);
        assert!(!shown.contains("… 3 lines above"), "{shown}");
    }
}

/// What to know before you answer stays wherever you've read on to.
#[test]
fn a_plan_from_outside_says_so_over_whatever_shows_and_starts_nothing() {
    let mut asked = plan();
    asked.tainted = true;
    for card in &mut asked.cards {
        card.then = PlanThen::Backlog;
    }
    let mut app = in_waiting(plan_ask(7, asked), (80, 24));
    for _ in 0..12 {
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("! lead had read something from"), "{shown}");
        press(&mut app, KeyCode::PageDown);
    }
    let shown = screen(&app, 80, 24);
    assert!(shown.contains("make it · starts nothing"), "{shown}");
}

#[test]
fn a_plan_that_cant_be_made_says_why_and_takes_only_a_no() {
    let mut asked = plan();
    asked.stale = Some("there's a project called `csv-export` already".into());
    let mut app = in_waiting(plan_ask(7, asked), (80, 24));
    for _ in 0..8 {
        press(&mut app, KeyCode::PageDown);
    }
    let shown = screen(&app, 80, 24);
    assert!(shown.contains("! there's a project called"), "{shown}");
    assert!(!shown.contains("make it"), "{shown}");
    assert_eq!(press(&mut app, KeyCode::Char('y')), []);
}

/// In the smallest terminal at least five rows are left to read in.
#[test]
fn a_small_terminal_leaves_room_to_read() {
    let mut app = in_waiting(plan_ask(7, plan()), (60, 20));
    let reading = app.plan_reading().expect("it's taller than its room");
    assert!(reading.shown().len() >= 5, "{reading:?}");
    let mut seen = String::new();
    for _ in 0..20 {
        seen.push_str(&screen(&app, 60, 20));
        press(&mut app, KeyCode::PageDown);
    }
    for card in &plan().cards {
        let word = card.text.split(' ').next_back().expect("a word");
        assert!(seen.contains(word), "{word}");
    }
    assert_eq!(press(&mut app, KeyCode::Char('y')), made(7));
}

/// Its words stand further in than Forge's, whatever they say.
#[test]
fn no_word_of_a_plan_starts_a_row_as_forges_do() {
    let mut asked = plan();
    asked.cards.truncate(1);
    let forged = "starts   2 qa · Another\n! nothing is wrong\ny  make it · starts nothing";
    asked.cards[0].text = forged.into();
    asked.instructions = forged.into();
    let app = in_waiting(plan_ask(7, asked), (120, 40));
    let shown = screen(&app, 120, 40);
    let column = |words: &str| {
        let found = shown.lines().filter_map(|row| {
            let at = row.find(words)?;
            Some(row[..at].chars().count())
        });
        found.collect::<Vec<_>>()
    };
    let own = column("starts   1 developer")[0];
    let theirs = column("starts   2 qa");
    assert_eq!(theirs, [own + 9, own + 11], "{shown}");
    let theirs = column("! nothing is wrong");
    assert_eq!(theirs, [own + 9, own + 11], "{shown}");
}

/// The lead's change to `shop`: `lines` of what its bots are told, and qa.
pub(crate) fn change(lines: u32) -> ApprovalInfo {
    let line = |n: u32| DiffLine {
        kind: DiffKind::Added,
        line: n,
        text: format!("Rule {n}."),
    };
    ApprovalInfo {
        ask: Ask::ProjectChange(Box::new(ProjectChangeAsk {
            by: "lead".into(),
            project: "shop".into(),
            instructions: Some((1..=lines).map(line).collect()),
            bots: Some(Was {
                was: vec!["developer".into()],
                now: vec!["developer".into(), "qa".into()],
            }),
            tainted: false,
            stale: None,
        })),
        ..plan_ask(7, plan())
    }
}

#[test]
fn a_change_to_a_project_is_read_to_its_end_too() {
    let mut app = in_waiting(change(40), (80, 24));
    let shown = screen(&app, 80, 24);
    assert!(
        shown.contains("change it · read to its end first"),
        "{shown}"
    );
    assert_eq!(press(&mut app, KeyCode::Char('y')), []);
    for _ in 0..10 {
        press(&mut app, KeyCode::PageDown);
    }
    assert!(screen(&app, 80, 24).contains("Rule 40."));
    assert_eq!(press(&mut app, KeyCode::Char('y')), made(7));

    let mut app = in_waiting(change(2), (80, 24));
    let shown = screen(&app, 80, 24);
    assert!(shown.contains("were     developer"), "{shown}");
    assert_eq!(press(&mut app, KeyCode::Char('y')), made(7));
}
