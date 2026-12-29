use super::*;
use crate::tui::app::{Msg, Screen};
use crate::tui::board::tests::{arrives, card, five, running};
use crate::tui::keys::tests::{press, run, with_bots};
use crate::tui::projects::tests::{listed, project, shop};
use forge_proto::{ALL, BoardInfo, LEAD_CHAT, RunStatus};

fn of(mut card: CardInfo, bot: &str, project: &str) -> CardInfo {
    card.assignee = Some(Actor::Bot(bot.into()));
    card.project = project.into();
    card
}

/// developer at work on #41 of `checkout`; in `shop` it failed at #84, has
/// #88 and #101 to do and six cards done, and qa has #85.
pub(crate) fn at_work() -> App {
    let mut app = with_bots();
    app.update(listed(vec![
        project("checkout", &["developer"]),
        shop(&["developer"]),
    ]));
    let its = |number, column, title| of(card(number, column, title), "developer", "shop");
    let done = (71..=76).map(|n| its(n, CardColumn::Done, "Done long ago"));
    let failed = its(84, CardColumn::InProgress, "Retry a failed payment");
    let paid = card(41, CardColumn::InProgress, "A second address");
    let mut cards = vec![
        its(101, CardColumn::Backlog, "Sort customers"),
        its(88, CardColumn::Ready, "Tax rates for 2026"),
        running(failed, 7, RunStatus::Failed),
        of(card(85, CardColumn::InProgress, "Excel"), "qa", "shop"),
        running(of(paid, "developer", "checkout"), 8, RunStatus::Running),
    ];
    cards.extend(done);
    let board = BoardInfo {
        project: ALL.into(),
        columns: five(),
        cards,
    };
    app.go_to_bot("developer", View::Work);
    arrives(&mut app, board);
    app
}

fn shown(app: &App) -> Vec<(Option<&str>, Vec<Item>)> {
    let places = app.work_of_bot();
    places.iter().map(|p| (p.project, p.items())).collect()
}

#[test]
fn a_bots_cards_are_by_project_with_the_work_under_way_first() {
    let app = at_work();
    let mut shop: Vec<_> = [84, 88, 101, 76, 75, 74].map(Item::Card).into();
    shop.push(Item::Done("shop".into()));
    let checkout = vec![Item::Card(41)];
    assert_eq!(
        shown(&app),
        [(Some("checkout"), checkout), (Some("shop"), shop)]
    );
}

#[test]
fn a_card_that_somebody_elses_run_is_on_is_that_bots_too() {
    let mut app = at_work();
    let mut board = app.board.info.clone().expect("a board");
    let lent = board.cards.iter_mut().find(|card| card.number == 41);
    lent.expect("#41").assignee = Some(Actor::Bot("qa".into()));
    arrives(&mut app, board);
    assert_eq!(shown(&app)[0], (Some("checkout"), vec![Item::Card(41)]));
}

/// developer's run `number`, asked for in a comment on `card`.
pub(crate) fn answers(number: u64, card: u64, status: RunStatus) -> RunSummary {
    RunSummary {
        bot: "developer".into(),
        ..run(number, &format!("#{card}"), status)
    }
}

/// Asked in a comment, it's at work on a card that's qa's: that's its card,
/// and no chat.
#[test]
fn a_card_it_only_answers_on_is_a_row_while_it_does() {
    let mut app = at_work();
    let before = shown(&app);
    let before: Vec<_> = before.into_iter().map(|(_, items)| items).collect();
    app.update(Msg::Runs(vec![answers(20, 85, RunStatus::Running)]));
    let (project, items) = shown(&app).remove(0);
    assert_eq!(project, Some("shop"), "work under way is first");
    assert_eq!(items[..2], [85, 84].map(Item::Card));
    assert_eq!(items.len(), before[1].len() + 1);

    press(&mut app, KeyCode::Enter);
    assert_eq!(app.card_page(), Some(85));
    app.go_to_bot("developer", View::Work);

    app.update(Msg::Runs(vec![answers(20, 85, RunStatus::Completed)]));
    let after: Vec<_> = shown(&app).into_iter().map(|(_, items)| items).collect();
    assert_eq!(after, before);
}

/// Its own card has one row, which says what the answer comes to while it's
/// written, and how the card stands after that.
#[test]
fn an_answer_on_a_card_of_its_own_adds_no_row() {
    let part = |app: &App| {
        let places = app.work_of_bot();
        let tasks: Vec<_> = places.iter().flat_map(|place| &place.tasks).collect();
        let its = tasks.iter().filter(|task| task.item() == Item::Card(88));
        its.map(|task| task.part()).collect::<Vec<_>>()
    };
    let mut app = at_work();
    assert_eq!(part(&app), [Part::Ready]);
    let two = [21, 20].map(|n| answers(n, 88, RunStatus::Running));
    app.update(Msg::Runs(two.into()));
    assert_eq!(part(&app), [Part::AtWork], "one row");
    app.update(Msg::Runs(vec![answers(20, 88, RunStatus::Interrupted)]));
    assert_eq!(part(&app), [Part::Stopped]);
    app.update(Msg::Runs(vec![answers(20, 88, RunStatus::Failed)]));
    assert_eq!(part(&app), [Part::Ready], "it's over");

    // While it works on the card itself that's what the row says.
    app.update(Msg::Runs(vec![answers(20, 41, RunStatus::Interrupted)]));
    let first = app.work_of_bot()[0].tasks[0];
    let expected = (Item::Card(41), Part::AtWork);
    assert_eq!((first.item(), first.part()), expected);
}

/// The board may be on its way still, or not have the card yet.
#[test]
fn a_card_that_isnt_loaded_has_one_row_by_its_number() {
    let mut app = at_work();
    let two = [21, 20].map(|n| RunSummary {
        project: "checkout".into(),
        ..answers(n, 300, RunStatus::Running)
    });
    app.update(Msg::Runs(two.into()));
    let checkout = vec![Item::Card(41), Item::Card(300)];
    assert_eq!(shown(&app)[0], (Some("checkout"), checkout));
}

/// It stands under the project whose chat it's in, or under the factory.
#[test]
fn work_without_a_card_has_a_row_until_it_ends() {
    let mut app = at_work();
    let of = |number, chat, status| {
        let mut run = run(number, chat, status);
        run.bot = "developer".into();
        run
    };
    app.update(Msg::Runs(vec![
        of(20, "shop", RunStatus::Interrupted),
        of(21, LEAD_CHAT, RunStatus::Running),
        of(22, "shop", RunStatus::Completed),
    ]));
    let all: Vec<_> = shown(&app).into_iter().map(|(_, items)| items).collect();
    assert_eq!(all[1], [Item::Run(21)], "the factory's, as it goes");
    assert!(all[2].contains(&Item::Run(20)));
    assert!(!all.concat().contains(&Item::Run(22)));
}

/// A bot that reads for your `@all` may have nothing to say.
#[test]
fn a_roll_call_is_no_work_of_a_bots() {
    use crate::tui::roll_call::tests::reads;
    let mut app = at_work();
    let before: Vec<_> = shown(&app).into_iter().map(|(_, items)| items).collect();
    let reads = [LEAD_CHAT, "shop"].map(|chat| reads(21, "developer", chat, RunStatus::Running));
    app.update(Msg::Runs(reads.into()));
    let after: Vec<_> = shown(&app).into_iter().map(|(_, items)| items).collect();
    assert_eq!(after, before);
}

#[test]
fn enter_opens_a_card_and_the_rest_of_what_is_done() {
    let mut app = at_work();
    assert_eq!(app.work_lit(), Some(Item::Card(41)), "the top one");
    press(&mut app, KeyCode::End);
    assert_eq!(app.work_lit(), Some(Item::Done("shop".into())));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.work_lit(),
        Some(Item::Card(73)),
        "the first of the rest"
    );
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::Card);
    assert_eq!(app.place_lit(), Place::Project("checkout".into()));
}

#[test]
fn the_keys_stay_on_a_card_that_moves() {
    let mut app = at_work();
    app.step_work(2);
    assert_eq!(app.work_lit(), Some(Item::Card(88)));
    let mut board = app.board.info.clone().expect("a board");
    board.cards.retain(|card| card.number != 84);
    arrives(&mut app, board);
    assert_eq!(app.work_lit(), Some(Item::Card(88)));
    press(&mut app, KeyCode::Esc);
    let still = "out of the page it's what the keys come back to";
    assert_eq!(app.work_lit(), Some(Item::Card(88)), "{still}");
}
