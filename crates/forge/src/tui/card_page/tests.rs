//! A card's page as you use it: where it opens, what holds still as you
//! read, and what a message or an answer there does. The cards are those of
//! the sketch (docs/design/project-screens.md, part 1), which
//! `view::drawn::card` prints.

use super::*;
use crate::tui::activity::tests::{call, called, event};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{Effect, Focus, Msg, Request};
use crate::tui::board::tests::{arrives, card, five, running};
use crate::tui::board::{BoardCall, BoardMsg, Notice};
use crate::tui::composer::Posted;
use crate::tui::keys::asks::tests::{ask, show};
use crate::tui::keys::tests::{confirm, planned, press, run, type_text};
use crate::tui::messages::Page;
use crate::tui::mouse::tests::click_on;
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::stands;
use crate::tui::view::tests::{beside, screen};
use crate::tui::wheel::Turn;
use forge_proto::{
    BoardInfo, BotInfo, BotStatus, CardDetail, CardWorkflowRun, GrantScope, MessageInfo, Standing,
    StepStatus,
};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Position;

pub(crate) mod unopened;
pub(crate) mod written;

pub(crate) type Size = (u16, u16);
pub(crate) const SMALL: Size = (80, 24);
pub(crate) const BIG: Size = (120, 40);
/// As low as the small one, with room for a card's text on fewer rows.
const WIDE: Size = (110, 24);

/// `hour:minute` on the clock of whoever runs this, on the sketch's day.
pub(crate) fn at(hour: i8, minute: i8) -> i64 {
    let time = jiff::civil::date(2026, 12, 25).at(hour, minute, 0, 0);
    let zoned = time.to_zoned(jiff::tz::TimeZone::system());
    zoned.expect("a time").timestamp().as_millisecond()
}

/// developer's run `number` on card `on`, from when until when.
pub(crate) fn worked(
    number: u64,
    on: u64,
    status: RunStatus,
    [from, until]: [i64; 2],
) -> RunSummary {
    RunSummary {
        created_at_ms: from,
        updated_at_ms: until,
        card: Some(on),
        ..run(number, &format!("#{on}"), status)
    }
}

/// What `who` says on card `on`, a bot in its run and as which of its
/// messages.
fn says(
    on: u64,
    seq: i64,
    ts_ms: i64,
    who: &str,
    of: Option<(&str, u32)>,
    text: &str,
) -> MessageInfo {
    let kind = match who {
        "you" => "you",
        "forge" => "forge",
        _ => "bot",
    };
    MessageInfo {
        ts_ms,
        run_id: of.map(|(run, _)| run.into()),
        reply: of.map(|(_, number)| number),
        ..message(seq, &format!("#{on}"), who, kind, text)
    }
}

fn bot(id: &str, status: BotStatus) -> BotInfo {
    BotInfo {
        id: id.into(),
        name: id.into(),
        description: String::new(),
        face: crate::tui::view::tests::face_of(id),
        status,
        standing: stands::bot(status),
        run: None,
        card: None,
        notes: 0,
        proposes_projects: false,
        proposes_bots: false,
    }
}

/// The project the sketch's cards are in.
const PROJECT: &str = "csv-export";

/// The page of the first of `cards` in a terminal of 80×24, all of it
/// loaded: its runs and what was `said` on it.
fn page(cards: Vec<CardInfo>, runs: Vec<RunSummary>, said: Vec<MessageInfo>) -> App {
    let mut app = App::default();
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    let goes = runs.iter().any(|run| run.status == RunStatus::Running);
    let status = if goes {
        BotStatus::Running
    } else {
        BotStatus::Idle
    };
    app.update(Msg::Bots(vec![
        bot("lead", BotStatus::Idle),
        bot("developer", status),
        bot("qa", BotStatus::Idle),
    ]));
    app.update(listed(vec![
        shop(&["developer", "qa"]),
        project(PROJECT, &["developer", "qa"]),
    ]));
    app.update(Msg::Runs(runs));
    let its = |card| CardInfo {
        project: PROJECT.into(),
        ..stands::card(card)
    };
    let cards: Vec<_> = cards.into_iter().map(its).collect();
    let opens = cards[0].clone();
    app.open(PROJECT);
    on_the_board(&mut app, cards);
    resize(&mut app, SMALL);
    app.open_card(opens.number);
    detailed(&mut app, &opens, Vec::new());
    app.update(Msg::History {
        channel: format!("#{}", opens.number),
        page: Page::new(said),
    });
    app
}

fn on_the_board(app: &mut App, cards: Vec<CardInfo>) {
    let board = BoardInfo {
        project: PROJECT.into(),
        columns: five(),
        cards,
    };
    arrives(app, board);
}

/// The open card's details came, by which its maker wrote what it asks for.
pub(crate) fn detailed(app: &mut App, card: &CardInfo, activity: Vec<forge_proto::EventRecord>) {
    app.update(Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
        card: card.clone(),
        description_by: card.created_by.clone(),
        tainted: false,
        columns: Vec::new(),
        activity,
        works: None,
    }))));
}

pub(crate) fn resize(app: &mut App, (width, height): Size) {
    app.update(Msg::Resized { width, height });
}

/// The open card changed as `how` says, and so did its details.
pub(crate) fn change(app: &mut App, how: impl FnOnce(&mut CardInfo)) {
    let mut cards = app.board.info.clone().expect("a board").cards;
    let open = app.board.open;
    let card = cards.iter_mut().find(|card| Some(card.number) == open);
    let card = card.expect("the open card");
    how(card);
    card.version += 1;
    *card = stands::card(card.clone());
    let changed = card.clone();
    on_the_board(app, cards);
    let activity = app.board.detail.as_ref().map(|d| d.activity.clone());
    detailed(app, &changed, activity.unwrap_or_default());
}

/// Goes to the factory's chat and back to the card, with nothing kept of where
/// you were on it.
pub(crate) fn open_again(app: &mut App) {
    let number = app.card_page().expect("the open card");
    app.go_to_chat(forge_proto::LEAD_CHAT, Focus::Typing);
    app.places.clear();
    app.open_card(number);
}

/// Leaves the card and opens it again, and until its details have come the
/// page says it loads.
fn reopen(app: &mut App) {
    let number = app.card_page().expect("the open card");
    let card = app.board.card(number).expect("it's known").clone();
    open_again(app);
    // Whether a bot's run had read untrusted content only they say.
    let waits = card.version > 1 || card.created_by != Actor::You;
    let size = (app.panes.width, app.panes.height);
    let loading = row_of(app, size, "loading…");
    assert_eq!(loading.is_some(), waits);
    detailed(app, &card, Vec::new());
}

/// The open card asks for `text`.
pub(crate) fn asks_for(app: &mut App, text: &str) {
    change(app, |card| card.description = text.into());
}

/// Card `number`, which lead made at `made` and which asks for `text`.
fn of_leads(number: u64, column: CardColumn, title: &str, made: i64, text: &str) -> CardInfo {
    CardInfo {
        created_by: Actor::Bot("lead".into()),
        created_at_ms: made,
        description: text.into(),
        ..card(number, column, title)
    }
}

/// A card that waits for `on`.
fn next(number: u64, title: &str, on: u64) -> CardInfo {
    CardInfo {
        waits_for: vec![on],
        ..card(number, CardColumn::Backlog, title)
    }
}

/// a: in Backlog, with a note of yours.
pub(crate) fn in_backlog() -> App {
    let asks = "A button over the list of orders that downloads what the list shows, with its \
                filters.\n\n\
                - It's called Export, and stands right of the search field\n\
                - While the file is made it says so, and can't be pressed again\n\
                - Without an order in the list it isn't there";
    let title = "Export button on the orders page";
    let mut card = of_leads(84, CardColumn::Backlog, title, at(9, 12), asks);
    card.waits_for = vec![83];
    let on = super::super::board::tests::card(83, CardColumn::InProgress, "Semicolons, not commas");
    let note = "Not on the phone's layout yet: the bar is full there.";
    let said = vec![says(84, 1, at(9, 40), "you", None, note)];
    page(vec![card, on], Vec::new(), said)
}

const SEMICOLONS: &str = "Excel in German and Norwegian opens a CSV with commas as one column. \
                          Shops there need semicolons; the others keep their commas.";

/// b: #83, developer at work on it since 14:05, and a message of yours it
/// has yet to read.
pub(crate) fn at_work() -> App {
    let title = "Semicolons, not commas";
    let mut card = of_leads(83, CardColumn::InProgress, title, at(14, 3), SEMICOLONS);
    card.run = Some(forge_proto::CardRun {
        number: 7,
        bot: "developer".into(),
        status: RunStatus::Running,
        wait_reason: None,
        standing: Standing::Working,
    });
    let second = "The separator is an argument of the writer, so that's one line. The quotes are \
                  the real work: an address has commas in it.";
    let said = vec![
        says(
            83,
            1,
            at(14, 6),
            "developer",
            Some(("r7", 0)),
            "I'll start with how the writer quotes a field today.",
        ),
        says(83, 2, at(14, 8), "developer", Some(("r7", 1)), second),
        says(
            83,
            3,
            at(14, 20),
            "you",
            None,
            "Keep the comma for the API: only the download changes.",
        ),
    ];
    let runs = vec![worked(7, 83, RunStatus::Running, [at(14, 5); 2])];
    let mut app = page(vec![card, next(84, "Export button", 83)], runs, said);
    did(&mut app, "r7", at(14, 7), &[("read_file", 4)]);
    did(
        &mut app,
        "r7",
        at(14, 9),
        &[("read_file", 5), ("edit_file", 2), ("run_command", 3)],
    );
    app
}

/// Run `id` did so many of each of `steps` at `ts_ms`.
fn did(app: &mut App, id: &str, ts_ms: i64, steps: &[(&str, usize)]) {
    let from = ts_ms % 1_000_000_000;
    let each = steps
        .iter()
        .flat_map(|(tool, times)| std::iter::repeat_n(*tool, *times));
    let events = (from..).zip(each).map(|(seq, tool)| {
        let on = if tool == "run_command" {
            "cargo test -p export"
        } else {
            "src/export.rs"
        };
        called(seq, ts_ms, id, tool, on)
    });
    app.update(Msg::Activity(events.collect()));
}

/// b: the run asks you for a command.
pub(crate) fn asking() -> App {
    let mut app = at_work();
    let runs = vec![worked(7, 83, RunStatus::Waiting, [at(14, 5); 2])];
    app.update(Msg::Runs(runs));
    let command = "cargo test -p export --locked";
    let mut asked = ask(7, "#83", command, &["cargo test …"]);
    if let forge_proto::Ask::Permission(asks) = &mut asked.ask {
        asks.reason = Some("check the quotes against the files shops have now".into());
    }
    show(&mut app, vec![asked]);
    app
}

/// The same run, which works as you, asks you for `command`, whose rule
/// would be `rule`, for this `reason`.
pub(crate) fn asking_as_you(command: &str, rule: &str, reason: &str) -> App {
    let mut app = at_work();
    let runs = vec![worked(7, 83, RunStatus::Waiting, [at(14, 5); 2])];
    app.update(Msg::Runs(runs));
    let mut asked = ask(7, "#83", command, &[rule]);
    asked.run = Some(7);
    if let forge_proto::Ask::Permission(asks) = &mut asked.ask {
        asks.reason = Some(reason.into());
    }
    show(&mut app, vec![asked]);
    app
}

/// c: #80, two runs ended, and a message of yours between them.
pub(crate) fn ended_twice() -> App {
    let asks = "Shops ask for their orders in a file their bookkeeping can open. GET /orders.csv \
                gives the owner the orders of a month.\n\n\
                - It streams: a shop may have 200,000 orders\n\
                - Only the shop's owner may call it";
    let title = "Export endpoint GET /orders.csv";
    let mut card = of_leads(80, CardColumn::InProgress, title, at(9, 5), asks);
    card.run = Some(forge_proto::CardRun {
        number: 2,
        bot: "developer".into(),
        status: RunStatus::Completed,
        wait_reason: None,
        standing: Standing::Finished,
    });
    let first = [
        "I'll read how the other endpoints page through orders.",
        "They hold a page in memory, so this one needs a stream.",
        "The stream is in, and the owner's check before it.",
        "Now the tests.",
        "One of them fails.",
        "The test's shop had no country. I gave it one; the code was right.",
        "The endpoint works, and streams: 200k rows take 3 s and 40 MB. Dates are written as \
         2026-12-25.",
    ];
    let second = [
        "I'll take the format from the shop's country.",
        "Decimal commas come with it.",
        "Dates follow the shop's country now, and so do decimal commas. The tests cover four \
         countries. `cargo test -p export` passes.",
    ];
    let mut said = Vec::new();
    for (number, text) in (0..).zip(first) {
        let ts_ms = at(11, 49) + i64::from(number) * 30_000;
        let of = Some(("r1", number));
        said.push(says(
            80,
            i64::from(number) + 1,
            ts_ms,
            "developer",
            of,
            text,
        ));
    }
    let yours = "Dates as the shop writes them, please: 25.12.2026.";
    said.push(says(80, 10, at(13, 10), "you", None, yours));
    for (number, text) in (0..).zip(second) {
        let ts_ms = at(13, 30) + i64::from(number) * 120_000;
        let of = Some(("r2", number));
        said.push(says(
            80,
            i64::from(number) + 11,
            ts_ms,
            "developer",
            of,
            text,
        ));
    }
    let runs = vec![
        worked(2, 80, RunStatus::Completed, [at(13, 11), at(13, 35)]),
        worked(1, 80, RunStatus::Completed, [at(11, 48), at(11, 53)]),
    ];
    let mut app = page(vec![card, next(83, "Semicolons", 80)], runs, said);
    let some = [("read_file", 31), ("edit_file", 4), ("run_command", 3)];
    did(&mut app, "r1", at(11, 49) + 10_000, &some);
    let mut failed = call("r1", "run_command", "cargo test -p export");
    failed.status = StepStatus::Failed;
    app.update(Msg::Activity(vec![event(
        900,
        at(11, 50) + 45_000,
        &failed,
    )]));
    did(&mut app, "r1", at(11, 51) + 45_000, &[("run_command", 1)]);
    let some = [("read_file", 8), ("edit_file", 2), ("run_command", 2)];
    did(&mut app, "r2", at(13, 33), &some);
    app
}

/// d: #83, whose run broke off after four messages, as `status` says.
pub(crate) fn broken_off(status: RunStatus) -> App {
    let title = "Semicolons, not commas";
    let card = of_leads(83, CardColumn::InProgress, title, at(14, 3), SEMICOLONS);
    let card = running(card, 7, status);
    let until = if status == RunStatus::Failed {
        at(14, 52)
    } else {
        at(14, 40)
    };
    let mut ran = worked(7, 83, status, [at(14, 5), until]);
    ran.error = (status == RunStatus::Failed).then(|| "its budget of 2 hours is used up".into());
    let texts = [
        "I'll start with how the writer quotes a field today.",
        "The separator is an argument now.",
        "The quotes are in too.",
        "I'll run the whole suite once more before I write it up.",
    ];
    let mut said = Vec::new();
    for (number, text) in (0..).zip(texts) {
        let ts_ms = at(14, 22) + i64::from(number) * 180_000;
        let of = Some(("r7", number));
        said.push(says(
            83,
            i64::from(number) + 1,
            ts_ms,
            "developer",
            of,
            text,
        ));
    }
    let next = next(84, "Export button", 83);
    let mut app = page(vec![card, next], vec![ran], said);
    let some = [("edit_file", 1), ("run_command", 4)];
    did(&mut app, "r7", at(14, 25), &some);
    app
}

/// #83, whose run broke off as `status` says before it wrote anything, and
/// after `steps` of them.
pub(crate) fn silent(status: RunStatus, steps: usize) -> App {
    let card = of_leads(
        83,
        CardColumn::InProgress,
        "Semicolons, not commas",
        at(14, 3),
        SEMICOLONS,
    );
    let card = running(card, 7, status);
    let mut ran = worked(7, 83, status, [at(14, 5), at(14, 40)]);
    ran.error = (status == RunStatus::Failed).then(|| "claude exited with 1".into());
    let mut app = page(vec![card], vec![ran], Vec::new());
    did(&mut app, "r7", at(14, 6), &[("read_file", steps)]);
    app
}

/// e: a text longer than the page, over what b says.
pub(crate) fn long_text() -> App {
    let mut app = at_work();
    let more = "\n\n**Where it goes wrong today**\n\
                - An address has a comma in it, and the rest of its row moves over\n\
                - A note with a line break starts a new row\n\
                - A price of 1.200,50 is read as two numbers\n\n\
                **What it should do**\n\
                - Take the separator from the shop's country\n\
                - Quote a field only where it needs it\n\
                - Keep the API's own CSV as it is, as others read it\n\n\
                **Try it with**\n\
                - A shop in Oslo\n\
                - A shop in Austin";
    asks_for(&mut app, &format!("{SEMICOLONS}{more}"));
    app
}

pub(crate) fn rows(app: &App, size: Size) -> Vec<String> {
    let text = screen(app, size.0, size.1);
    text.lines().map(|row| beside(row).into()).collect()
}

/// The row that has `words`, if it's on screen.
pub(crate) fn row_of(app: &App, size: Size, words: &str) -> Option<usize> {
    rows(app, size).iter().position(|row| row.contains(words))
}

fn assert_shows(app: &App, size: Size, words: &str) {
    let shown = rows(app, size).join("\n");
    assert!(shown.contains(words), "no {words:?} at {size:?}:\n{shown}");
}

const ABOVE: &str = "… what it asks for is above · home";

/// developer's run on #83 ended as `status` says, at 14:30.
pub(crate) fn ends(app: &mut App, status: RunStatus) {
    let times = [at(14, 5), at(14, 30)];
    app.update(Msg::Runs(vec![worked(7, 83, status, times)]));
    change(app, |card| {
        card.run.as_mut().expect("its run").status = status;
    });
}

#[test]
fn an_ask_that_waits_is_whole_when_the_card_opens() {
    for size in [SMALL, BIG] {
        let mut app = asking();
        // Longer than the page: neither it nor what's newest hides the ask.
        let long = "a line of what it asks for\n\n".repeat(40);
        asks_for(&mut app, &long);
        resize(&mut app, size);
        reopen(&mut app);
        for part in ["◆ developer wants to run a command", "n  deny", "e  edit"] {
            assert_shows(&app, size, part);
        }
    }
}

#[test]
fn a_card_whose_run_has_started_opens_at_its_newest_message() {
    for size in [SMALL, BIG] {
        let mut app = long_text();
        resize(&mut app, size);
        reopen(&mut app);
        assert_eq!(app.place_here(), &Place::Newest);
        assert_shows(&app, size, "Keep the comma for the API");
    }
    // One that ended counts as well, however little it wrote.
    let mut app = ended_twice();
    reopen(&mut app);
    assert_shows(&app, SMALL, "do decimal commas.");
    assert_shows(&app, SMALL, ABOVE);
}

/// Notes under it don't take it from its top, nor does a run that starts
/// as you read.
#[test]
fn a_card_no_run_has_started_opens_at_what_it_asks_for() {
    let mut app = in_backlog();
    let long = "a line of what it asks for\n\n".repeat(40);
    asks_for(&mut app, &format!("The first line.\n\n{long}"));
    reopen(&mut app);
    let before = rows(&app, SMALL);
    assert_shows(&app, SMALL, "▟█▙ written by lead");
    assert_shows(&app, SMALL, "The first line.");
    assert_shows(&app, SMALL, "↓ newer messages pgdn");

    app.update(Msg::Runs(vec![worked(
        9,
        84,
        RunStatus::Running,
        [at(10, 0); 2],
    )]));
    let starts = says(84, 5, at(10, 1), "developer", Some(("r9", 0)), "On it.");
    app.update(posted(5, &starts));
    let after = rows(&app, SMALL);
    let text = |rows: &[String]| rows[5..20].to_vec();
    assert_eq!(text(&after), text(&before), "nothing you read moves");
    // Opened again it's the newest.
    reopen(&mut app);
    assert_shows(&app, SMALL, "On it.");
}

/// In the smallest terminal even a short text is one to open at its top.
#[test]
fn at_60_by_20_a_card_no_run_has_started_opens_at_its_top_too() {
    let mut app = in_backlog();
    resize(&mut app, (60, 20));
    reopen(&mut app);
    assert_shows(&app, (60, 20), "▟█▙ written by lead");
    assert_shows(&app, (60, 20), "↓ newer messages pgdn");
}

/// A run that only answered a question there hasn't begun the card, but its
/// work as the card's own, or as a step of its workflow, has.
#[test]
fn a_run_elsewhere_or_of_another_bot_starts_nothing() {
    let mut app = in_backlog();
    assert!(!app.has_started(84));
    let mut other = worked(9, 84, RunStatus::Completed, [at(10, 0); 2]);
    (other.bot, other.card) = ("qa".into(), None);
    app.update(Msg::Runs(vec![other.clone()]));
    assert!(!app.has_started(84));
    other.card = Some(84);
    app.update(Msg::Runs(vec![other]));
    assert!(app.has_started(84), "a step of its workflow");
}

#[test]
fn home_and_end_go_to_what_it_asks_for_and_to_the_newest() {
    let mut app = long_text();
    assert_shows(&app, SMALL, ABOVE);
    press(&mut app, KeyCode::Home);
    assert_shows(&app, SMALL, "▟█▙ written by lead");
    assert_eq!(row_of(&app, SMALL, ABOVE), None, "it's in view");
    assert_shows(&app, SMALL, "↓ newer messages pgdn");
    press(&mut app, KeyCode::End);
    assert_eq!(app.place_here(), &Place::Newest);
    click_on(&mut app, ABOVE);
    assert_shows(&app, SMALL, "▟█▙ written by lead");
    // Over a draft `home` is the start of what you wrote.
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "hm");
    assert_shows(&app, SMALL, "… what it asks for is above · pgup");
    press(&mut app, KeyCode::Home);
    assert_eq!(app.place_here(), &Place::Newest);
}

/// #83 with 250 messages on it, the newest 200 loaded.
fn crowded() -> App {
    let mut app = at_work();
    let said = (1..=201).map(|n| {
        says(
            83,
            n + 1000,
            at(14, 6) + n,
            "you",
            None,
            &format!("line {n}."),
        )
    });
    app.logs.remove("#83");
    app.update(Msg::History {
        channel: "#83".into(),
        page: Page::new(said.collect()),
    });
    app
}

fn older_come(app: &mut App) {
    let said = (1..=50).map(|n| {
        says(
            83,
            n + 900,
            at(14, 5) + n,
            "you",
            None,
            &format!("old {n}."),
        )
    });
    app.update(Msg::Older {
        channel: "#83".into(),
        answer: Ok(Page::new(said.collect())),
    });
}

#[test]
fn older_messages_that_load_move_nothing() {
    for size in [SMALL, BIG] {
        // Among the messages.
        let mut app = crowded();
        resize(&mut app, size);
        app.scroll_chat(-60);
        let before = rows(&app, size);
        older_come(&mut app);
        assert_eq!(rows(&app, size), before, "{size:?}");

        // At what it asks for, which stays though they come right under it.
        press(&mut app, KeyCode::Home);
        let mut app = crowded();
        resize(&mut app, size);
        press(&mut app, KeyCode::Home);
        let text = row_of(&app, size, "keep their commas").expect("its text");
        let before = rows(&app, size);
        older_come(&mut app);
        assert_eq!(rows(&app, size)[..=text], before[..=text], "{size:?}");
        assert_shows(&app, size, "old 1.");

        // Where its last rows and the oldest message share the page, the
        // message stays.
        let mut app = crowded();
        resize(&mut app, size);
        press(&mut app, KeyCode::Home);
        app.scroll_chat(2);
        let line = row_of(&app, size, "line 2.").expect("a message");
        older_come(&mut app);
        assert_eq!(row_of(&app, size, "line 2."), Some(line), "{size:?}");
    }
}

/// Scrolled up to the oldest one, a card asks for those before it.
#[test]
fn scrolling_up_on_a_card_loads_what_was_said_before() {
    let mut app = crowded();
    let mut asked = Vec::new();
    for _ in 0..100 {
        asked.extend(app.scroll_chat(-10));
    }
    let wanted = Request::LoadOlder {
        channel: "#83".into(),
        before: 1002,
    };
    assert_eq!(asked, [Effect::Request(wanted)]);
}

#[test]
fn a_run_that_ends_while_you_read_stays_open_until_you_leave_the_card() {
    let mut app = at_work();
    let first = "I'll start with how the writer quotes";
    assert_shows(&app, SMALL, first);
    ends(&mut app, RunStatus::Completed);
    assert_shows(&app, SMALL, first);
    // Moving about on the page isn't leaving it.
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert_shows(&app, SMALL, first);
    reopen(&mut app);
    assert_eq!(row_of(&app, SMALL, first), None);
    assert_shows(&app, SMALL, "· 1 earlier message ·");
}

#[test]
fn a_click_on_a_runs_line_keeps_the_line_on_its_row() {
    for size in [SMALL, BIG] {
        for line in ["· 6 earlier messages", "· 2 earlier messages"] {
            let mut app = ended_twice();
            resize(&mut app, size);
            let row = row_of(&app, size, line).expect("the line");
            click_on(&mut app, line);
            assert_eq!(row_of(&app, size, line), Some(row), "opened, {size:?}");
            let above = &rows(&app, size)[row - 3..row];
            assert!(
                above
                    .iter()
                    .any(|row| row.contains("│ ") || row.contains("run "))
            );
            click_on(&mut app, line);
            assert_eq!(row_of(&app, size, line), Some(row), "folded, {size:?}");
        }
    }
}

/// Folding a run can leave blank rows over the first message, which hide
/// nothing below.
#[test]
fn nothing_is_said_to_be_below_where_all_of_it_shows() {
    let mut app = at_work();
    resize(&mut app, WIDE);
    ends(&mut app, RunStatus::Completed);
    let line = "2 edits · 9 reads · 3 commands";
    click_on(&mut app, line);
    click_on(&mut app, line);
    let shown = rows(&app, WIDE);
    assert_eq!(shown[4..7], ["", "", ""], "{shown:#?}");
    assert_shows(&app, WIDE, "Keep the comma for the API");
    assert_eq!(row_of(&app, WIDE, "newer messages"), None, "{shown:#?}");
}

#[test]
fn an_ask_on_the_page_is_answered_there() {
    let mut app = asking();
    let answered = press(&mut app, KeyCode::Char('1'));
    let resolve = Request::Resolve {
        id: 7,
        answer: GrantScope::Once,
        command: None,
    };
    assert_eq!(answered, [Effect::Request(resolve)]);
    assert_eq!(app.card_page(), Some(83));
    assert!(app.card().is_none(), "answered: it goes");

    // Its command is edited there too, and the keys are the page's after.
    let mut app = asking();
    press(&mut app, KeyCode::Char('e'));
    type_text(&mut app, " -q");
    press(&mut app, KeyCode::Enter);
    let edited = press(&mut app, KeyCode::Char('1'));
    let resolve = Request::Resolve {
        id: 7,
        answer: GrantScope::Once,
        command: Some("cargo test -p export --locked -q".into()),
    };
    assert_eq!(edited, [Effect::Request(resolve)]);
    assert_eq!(app.focus(), Focus::Within);
}

/// An ask is answered where it was asked: another card's, or the chat's,
/// isn't on this page.
#[test]
fn an_ask_from_elsewhere_isnt_on_the_page() {
    let mut app = at_work();
    let elsewhere = vec![ask(8, "#84", "ls", &[]), ask(9, "all", "ls", &[])];
    show(&mut app, elsewhere);
    assert!(app.card().is_none());
    assert_eq!(press(&mut app, KeyCode::Char('1')), []);
}

/// What `⏎` posts at once: where, and all of it.
fn posts(effects: &[Effect]) -> (&str, String) {
    match effects {
        [Effect::Request(Request::Post(message))] => (&message.channel, message.whole()),
        _ => panic!("nothing is posted: {effects:?}"),
    }
}

#[test]
fn a_message_sent_from_the_page_lands_on_the_card_though_it_changed_meanwhile() {
    let mut app = in_backlog();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "And an icon.");
    // Somebody moves, assigns and rewrites it while you write.
    change(&mut app, |card| {
        card.column = CardColumn::InProgress;
        card.assignee = Some(Actor::Bot("qa".into()));
        card.title = "Another title".into();
        card.waits_for.clear();
        card.description = "Another text".into();
    });
    assert_eq!(app.composer.text(), "And an icon.");
    assert_shows(&app, SMALL, "── qa works on ──");
    let effects = press(&mut app, KeyCode::Enter);
    assert_eq!(posts(&effects), ("#84", "And an icon.".into()));
    assert_eq!((app.focus(), app.card_page()), (Focus::Within, Some(84)));

    let stored = says(84, 9, at(9, 50), "you", None, "And an icon.");
    app.update(posted(9, &stored));
    assert_shows(&app, SMALL, "▌ And an icon.");
}

/// What names a bot is confirmed first, and goes to the card all the same.
#[test]
fn a_message_that_names_a_bot_is_confirmed_and_goes_to_the_card() {
    let mut app = at_work();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "@qa is that so?");
    let asked = press(&mut app, KeyCode::Enter);
    let [Effect::Request(Request::Preview(message))] = &*asked else {
        panic!("it isn't asked first: {asked:?}");
    };
    assert_eq!(message.channel, "#83");
    confirm(&mut app, &["qa"]);
    assert_shows(&app, SMALL, "starts qa");
    let effects = press(&mut app, KeyCode::Enter);
    assert_eq!(posts(&effects), ("#83", "@qa is that so?".into()));
}

/// What a key came to stands under the facts, on as many rows as it needs,
/// until the next key; nothing else moves, and the wheel leaves it.
#[test]
fn what_came_of_a_key_is_said_under_the_facts_until_the_next_one() {
    let mut app = at_work();
    resize(&mut app, WIDE);
    let before = rows(&app, WIDE);
    let long = "workflow run #3 is held by a step that failed three times, and only your answer \
                in Waiting lets it go on or ends it";
    app.board.notice = Some(Notice::refusal(long.into()));
    let after = rows(&app, WIDE);
    assert_eq!(after[2..4], before[2..4], "the title and the facts");
    assert!(
        after[4].starts_with("   workflow run #3 is held"),
        "{after:#?}"
    );
    assert!(after[5].contains("ends it"), "{after:#?}");
    assert_eq!(after[6..], before[6..], "the text gave up a row");
    let at = Position::new(60, 12);
    app.wheel(Turn { at, notches: -1 });
    app.wheel(Turn { at, notches: 1 });
    assert_shows(&app, WIDE, "workflow run #3 is held");
    press(&mut app, KeyCode::Down);
    assert_eq!(row_of(&app, WIDE, "workflow run #3 is held"), None);

    let endless = "a reason that goes on ".repeat(30);
    app.board.notice = Some(Notice::refusal(endless));
    let after = rows(&app, WIDE);
    let said = after.iter().filter(|row| row.contains("goes on"));
    assert_eq!(said.count(), 3);
    assert!(after[6].ends_with('…'), "{after:#?}");
}

/// Another card opens on its own newest message, with nothing left of the
/// one before.
#[test]
fn a_card_named_on_the_page_opens_in_its_place() {
    let mut app = at_work();
    app.scroll_chat(-3);
    app.board.notice = Some(Notice::news("said".into()));
    let effects = click_on(&mut app, "#84 starts");
    assert_eq!(app.card_page(), Some(84));
    let read = Effect::Request(Request::LoadHistory("#84".into()));
    assert!(effects.contains(&read), "{effects:?}");
    assert_eq!(app.board.place, None, "not settled before it's here");
    assert_shows(&app, SMALL, "loading…");
}
