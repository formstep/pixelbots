use super::super::tests::{app, buffer, flat, screen};
use super::*;
use crate::tui::app::{Focus, Msg};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{board as cards, card};
use crate::tui::board::{Notice, shown_tests};
use crate::tui::keys::tests::press;
use forge_proto::{
    BoardColumn, BoardInfo, BotStatus, CardColumn, CardDetail, ColumnInfo, CommentInfo,
    EventRecord, RunStatus, Starts, Trust,
};
use ratatui::crossterm::event::KeyCode;
use serde_json::json;

/// The chat's app gone to the board, loaded with the canvas's cards;
/// developer is at work on #61's run 152.
pub(in crate::tui::view) fn on_board() -> App {
    let mut app = app();
    for bot in &mut app.bots {
        if bot.id == "developer" {
            bot.run = Some(152);
        }
    }
    app.show(Screen::Board, Focus::Within);
    app.update(Msg::Board(BoardMsg::Loaded(cards())));
    app
}

fn line_with<'a>(text: &'a str, needle: &str) -> &'a str {
    text.lines()
        .find(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line with {needle:?} in\n{text}"))
}

#[test]
fn the_other_projects_boards_are_named_around_the_one_shown() {
    let mut app = on_board();
    app.update(Msg::Board(BoardMsg::Boards(shown_tests::boards())));
    let title = |app: &App, width| {
        let shown = screen(app, width, 40);
        let mut under = shown.lines().skip(2).map(str::trim);
        under.find(|row| !row.is_empty()).unwrap_or("").to_string()
    };
    assert_eq!(title(&app, 164), "docs 0   shop   web 3");
    let head = screen(&app, 164, 40);
    let head = head.lines().next().expect("the header");
    assert!(
        !head.contains("shop"),
        "the board's own row names it: {head}"
    );
    assert_eq!(title(&app, 20), "shop · 2 of 3", "no room");
    app.board.notice = Some(Notice::news("#64 · ready".into()));
    assert_eq!(title(&app, 164), "shop · 2 of 3   #64 · ready");
    let mut own = cards();
    own.project = None;
    let mut factorys = on_board();
    factorys.update(Msg::Board(BoardMsg::Boards(shown_tests::boards())));
    factorys.update(Msg::Board(BoardMsg::Loaded(own)));
    assert_eq!(title(&factorys, 164), "acme   docs 0   shop 5   web 3");
    app.board.step_board(1);
    let loading = screen(&app, 164, 40);
    let title = line_with(&loading, "docs 0").trim();
    assert_eq!(title, "docs 0   shop 5   web", "its count once it's here");
}

/// A board of prospects like the mockup's, `board-columns/Board`.
pub(in crate::tui::view) fn prospects() -> BoardInfo {
    let columns = [
        ("found", "Found", CardColumn::Backlog, vec![]),
        ("draft-it", "Draft it", CardColumn::Ready, vec!["writer"]),
        ("to-send", "To send", CardColumn::InProgress, vec![]),
        ("follow-up", "Follow up", CardColumn::Review, vec!["writer"]),
        ("closed", "Declined", CardColumn::Done, vec![]),
    ];
    let columns: Vec<BoardColumn> = columns
        .into_iter()
        .map(|(id, name, acts_as, starts)| BoardColumn {
            column: ColumnInfo {
                id: id.into(),
                name: name.into(),
                acts_as,
            },
            starts: starts.into_iter().map(|b| Starts::Bot(b.into())).collect(),
            off: Vec::new(),
        })
        .collect();
    let on = |number, at: usize, title: &str| {
        let mut card = card(number, columns[at].column.acts_as, title);
        card.place = Some(columns[at].clone());
        card.assignee = None;
        card
    };
    BoardInfo {
        project: Some("prospects".into()),
        cards: vec![
            on(47, 0, "Northwind Accounting"),
            on(42, 1, "Wingtip Onboarding"),
            on(41, 2, "Litware Agency"),
            on(29, 3, "Trey Research"),
            on(24, 4, "Alpine Ski House"),
        ],
        columns,
    }
}

/// As many as fit, with what each starts, and `›` where there are more
/// (spec §17.2, ADR 39).
#[test]
fn a_board_shows_the_columns_it_names_itself() {
    let mut app = on_board();
    app.update(Msg::Board(BoardMsg::Loaded(prospects())));
    let shown = screen(&app, 164, 45);
    let heads = line_with(&shown, "Found 1");
    let five = [
        "Found 1",
        "Draft it 1",
        "To send 1",
        "Follow up 1",
        "Declined 1",
    ];
    let at: Vec<Option<usize>> = five.iter().map(|h| heads.find(h)).collect();
    assert!(at.iter().all(Option::is_some) && at.is_sorted(), "{heads}");
    assert!(!heads.contains('›'), "{heads}");
    let under = shown.lines().skip_while(|l| *l != heads).nth(1);
    let under = under.expect("a row under the names");
    assert_eq!(under.matches("starts writer").count(), 2, "{under}");
    assert_eq!(under.find("starts writer"), heads.find("Draft it"));
    // Its routine starts a card with no bot.
    assert!(!shown.contains("assign a bot"), "{shown}");

    let four = screen(&app, 108, 40);
    let heads = line_with(&four, "Found 1");
    assert!(heads.trim_end().ends_with("Follow up 1 ›"), "{heads}");
    for _ in 0..4 {
        press(&mut app, KeyCode::Right);
    }
    assert_eq!(app.board.current().map(|c| c.number), Some(24));
    let small = screen(&app, 80, 24);
    let heads = line_with(&small, "Declined 1");
    assert!(heads.trim_start().starts_with("‹ To send 1"), "{heads}");
    assert!(!heads.contains('›'), "{heads}");

    // A column that's gone: the keys stay on the board.
    let mut fewer = prospects();
    fewer.columns.pop();
    fewer.cards.pop();
    app.update(Msg::Board(BoardMsg::Loaded(fewer)));
    assert_eq!(app.board.current().map(|c| c.number), Some(29));
}

#[test]
fn the_board_shows_five_columns_with_each_cards_title_and_state() {
    let mut app = on_board();
    app.switch_details();
    let shown = screen(&app, 164, 40);
    let heads = line_with(&shown, "backlog 2");
    let at: Vec<usize> = [
        "backlog 2",
        "ready 1",
        "in progress 1",
        "review 0",
        "done 1",
    ]
    .iter()
    .map(|h| heads.find(h).unwrap_or_else(|| panic!("no {h} in {heads}")))
    .collect();
    assert!(at.is_sorted(), "{heads}");
    assert_eq!(shown.matches("shop").count(), 1, "in the header: {shown}");
    assert!(shown.contains("starts a card's bot"));
    assert!(shown.contains("› #64 Rotate JWT signing keys"), "{shown}");
    assert!(
        shown.contains(" ✢  developer · waits for #61"),
        "the state over the name; still, as developer is at work on another card: {shown}"
    );
    assert!(
        shown.contains("·✢· developer · ● run #152"),
        "lit on the card it's at work on: {shown}"
    );
    let done = line_with(&shown, "#58 Paginate");
    let under = shown.lines().skip_while(|l| *l != done).nth(1).unwrap();
    assert!(
        under.trim_end().ends_with("   ✢  developer"),
        "a done card (the last column) is still while its bot works on another: {under}"
    );
    // Its run asking you, the card says so too.
    for bot in &mut app.bots {
        if bot.id == "developer" {
            bot.status = BotStatus::Waiting;
        }
    }
    let shown = screen(&app, 164, 40);
    assert!(shown.contains(" ✢  developer · ● run #152"), "{shown}");
    // The card's own words say it asks; the spark never has a badge for it.
    let mut asking = cards();
    for card in &mut asking.cards {
        if let Some(run) = &mut card.run {
            run.status = RunStatus::Waiting;
        }
    }
    app.update(Msg::Board(BoardMsg::Loaded(asking)));
    let shown = screen(&app, 164, 40);
    assert!(
        shown.contains(" ✢  ◆ run #152 asks you"),
        "one ◆, not two: {shown}"
    );
    app.update(Msg::Board(BoardMsg::Loaded(cards())));
    let shown = screen(&app, 164, 40);
    assert!(shown.contains(" ✢  developer · waits for #61"), "{shown}");
    assert_eq!(
        shown.matches("#64 Rotate JWT signing keys").count(),
        1,
        "the columns say all there is to the selected card: {shown}"
    );

    // The selection's background reaches across its column, a cell wider
    // than a fifth of 164: the first columns share the four left over.
    let painted = buffer(&app, &Theme::color(), 164, 40);
    let y = shown.lines().position(|l| l.contains("› #64")).unwrap();
    let row = |x: u16| painted[(x, u16::try_from(y).unwrap())].bg;
    let selected = Theme::color().picked.bg.unwrap();
    assert_eq!(
        (row(0), row(32), row(33)),
        (selected, selected, Theme::color().canvas.bg.unwrap())
    );

    app.board.column = 2;
    let shown = screen(&app, 164, 40);
    let title = line_with(&shown, "› #61 Export endpoint GET");
    let next = shown.lines().skip_while(|l| *l != title).nth(1).unwrap();
    assert!(
        next.contains("/orders.csv"),
        "in full over two rows: {shown}"
    );
    assert_eq!(
        shown.matches("● run #152").count(),
        1,
        "its run is on the card, with whose it is: {shown}"
    );
    assert!(
        shown.contains("then        #63 starts when #61 is done"),
        "{shown}"
    );
}

#[test]
fn with_details_off_a_card_says_its_state_in_words_without_run_numbers() {
    let mut app = on_board();
    let folded = screen(&app, 164, 40);
    assert!(
        folded.contains("·✢· developer · ● working"),
        "lit on the card it's at work on: {folded}"
    );
    assert!(folded.contains(" ✢  developer · waits for #61"), "{folded}");
    assert!(!folded.contains("run #"), "{folded}");
    let mut asking = cards();
    for card in &mut asking.cards {
        if let Some(run) = &mut card.run {
            run.status = RunStatus::Waiting;
        }
    }
    app.update(Msg::Board(BoardMsg::Loaded(asking)));
    let folded = screen(&app, 164, 40);
    assert!(
        folded.contains("·✢· developer · ◆ asks you"),
        "what you're asked never folds; the name fits beside it: {folded}"
    );
    app.update(Msg::Board(BoardMsg::Loaded(cards())));
    app.board.column = 2;
    let folded = screen(&app, 164, 40);
    assert_eq!(folded.matches("● working").count(), 1, "{folded}");
    assert!(
        folded.contains("then        #63 starts when #61 is done"),
        "{folded}"
    );
    assert!(!folded.contains("run #"), "{folded}");
}

#[test]
fn a_workflow_run_on_the_board_says_its_state_in_words_with_details_off() {
    let mut app = on_board();
    let mut board = cards();
    let at_work = board.cards.iter_mut().find(|c| c.number == 61).unwrap();
    at_work.workflow_run = Some(forge_proto::CardWorkflowRun {
        number: 3,
        workflow: "feature".into(),
        status: forge_proto::WorkflowStatus::Paused,
        you_paused: true,
    });
    app.update(Msg::Board(BoardMsg::Loaded(board)));
    app.board.column = 2;
    let folded = screen(&app, 164, 40);
    let title = line_with(&folded, "› #61");
    let under = folded.lines().skip_while(|l| *l != title).nth(2).unwrap();
    assert!(under.contains("■ workflow paused"), "{folded}");
    assert!(
        folded.contains("workflow    ■ workflow paused · feature"),
        "{folded}"
    );
    assert!(!folded.contains("run #"), "{folded}");
    app.switch_details();
    let shown = screen(&app, 164, 40);
    assert!(
        shown.contains("workflow    ■ workflow run #3 paused · feature"),
        "{shown}"
    );
    let whose = "\n   for         developer\n   run         ● run #152\n";
    assert!(shown.contains(whose), "{shown}");
}

#[test]
fn a_narrow_board_shows_the_current_column_and_its_neighbors() {
    let mut app = on_board();
    let shown = screen(&app, 90, 26);
    let heads = line_with(&shown, "backlog 2");
    assert!(
        heads.contains("ready 1") && heads.contains("in progress 1 ›"),
        "{heads}"
    );
    assert!(!heads.contains("review"), "{heads}");
    assert!(
        shown.contains(" ✢  waits for #61"),
        "the state over the name: {shown}"
    );
    app.board.column = 4;
    let shown = screen(&app, 90, 26);
    let heads = line_with(&shown, "done 1");
    assert!(
        heads.contains("‹ in progress 1") && heads.contains("review 0"),
        "{heads}"
    );
    let small = screen(&app, 80, 24);
    let title = small
        .lines()
        .skip_while(|l| !l.contains("#58 Paginate GET"));
    let under = title.map(str::trim_end).nth(1);
    assert!(under.is_some_and(|l| l.ends_with("  /orders")), "{small}");
}

/// A title longer than the page goes on in the next row, whole.
#[test]
fn an_open_cards_title_is_never_cut() {
    let mut app = on_board();
    let title = "Answer the thread on moving two hundred clients off spreadsheets by spring";
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: Some("shop".into()),
        columns: crate::tui::board::tests::five(),
        cards: vec![card(61, forge_proto::CardColumn::Backlog, title)],
    })));
    app.board.open = Some(61);
    let shown = screen(&app, 64, 24);
    assert!(!shown.contains(title), "it has two rows: {shown}");
    assert!(
        flat(&shown).contains(&format!("#61 {title} column")),
        "{shown}"
    );
}

/// What a column starts goes on in a second row where the board is roomy,
/// and the cards of every column still start on one row.
#[test]
fn what_a_column_starts_is_whole_where_theres_room() {
    let mut app = on_board();
    let mut board = prospects();
    board.columns[1].starts.push(forge_proto::Starts::ItsBot);
    app.update(Msg::Board(BoardMsg::Loaded(board)));
    let shown = screen(&app, 120, 40);
    let rows: Vec<&str> = shown.lines().collect();
    let at = |text: &str| rows.iter().position(|row| row.contains(text));
    let first = at("starts writer, a").unwrap_or_else(|| panic!("{shown}"));
    assert!(rows[first + 1].contains("card's bot"), "{shown}");
    assert_eq!(at("#47 "), at("#42 "), "{shown}");
    let small = screen(&app, 80, 24);
    let rows: Vec<&str> = small.lines().collect();
    let first = rows.iter().position(|row| row.contains("starts writer, a"));
    let first = first.unwrap_or_else(|| panic!("{small}"));
    assert!(rows[first + 1].contains("bot"), "two rows at most: {small}");
}

/// A routine that waits in a column and is off here is named, so that a
/// card nothing starts on isn't a puzzle.
#[test]
fn a_column_names_the_routines_that_are_off_in_it() {
    let mut app = on_board();
    let mut board = prospects();
    board.columns[1].starts = vec![forge_proto::Starts::ItsBot];
    board.columns[1].off = vec!["draft-prospects".into()];
    app.update(Msg::Board(BoardMsg::Loaded(board.clone())));
    let wide = screen(&app, 164, 45);
    let under = |head: &str, n| {
        let rows = wide.lines().skip_while(|row| !row.contains(head));
        rows.skip(1).nth(n).unwrap_or_default().to_string()
    };
    assert!(
        under("Draft it 1", 0).contains("starts a card's bot"),
        "{wide}"
    );
    assert!(
        under("Draft it 1", 1).contains("off: draft-prospects"),
        "{wide}"
    );
    let small = screen(&app, 80, 24);
    for said in ["starts a card's bot", "off: draft-prospects"] {
        assert!(small.contains(said), "{said}: {small}");
    }
    // What's off is whole also where what starts has to be cut for it.
    board.columns[1].starts = vec![
        forge_proto::Starts::Bot("writer".into()),
        forge_proto::Starts::ItsBot,
    ];
    app.update(Msg::Board(BoardMsg::Loaded(board.clone())));
    let small = screen(&app, 80, 24);
    for said in ["starts writer, a", "off: draft-prospects"] {
        assert!(small.contains(said), "{said}: {small}");
    }

    // A name longer than the column is cut, never that it's off.
    board.columns[1].off = vec!["draft-reddit-signals".into()];
    app.update(Msg::Board(BoardMsg::Loaded(board.clone())));
    let small = screen(&app, 80, 24);
    assert!(small.contains("off: draft-reddit-"), "{small}");

    board.columns[1].starts = vec![forge_proto::Starts::ItsBot];
    board.columns[1].off = vec!["draft-prospects".into(), "draft-posts".into()];
    app.update(Msg::Board(BoardMsg::Loaded(board)));
    let two = flat(&screen(&app, 280, 45));
    assert!(two.contains("off: draft-prospects, draft-posts"), "{two}");
}

/// What a narrow column cuts of the selected card stands whole under the
/// columns, and only that.
#[test]
fn what_its_column_cuts_of_a_card_is_said_under_them() {
    let mut app = on_board();
    app.board.column = 2;
    let small = screen(&app, 80, 24);
    assert!(small.contains("\n   for         developer\n"), "{small}");
    assert_eq!(small.matches("● working").count(), 1, "{small}");
    let title = "#61 Export endpoint GET /orders.csv";
    assert!(!small.contains(title), "its card has two rows: {small}");
    let mut full = cards();
    let more = (70..78).map(|n| card(n, forge_proto::CardColumn::InProgress, "One of many"));
    full.cards.extend(more);
    app.update(Msg::Board(BoardMsg::Loaded(full)));
    app.board.column = 2;
    let small = screen(&app, 80, 24);
    assert!(
        small.contains(&format!("\n   {title}\n")),
        "among many it has one: {small}"
    );
    let long = ["word"; 24].join(" ");
    let mut named = cards();
    let at_work = named.cards.iter_mut().find(|c| c.number == 61);
    at_work.expect("#61").title.clone_from(&long);
    app.update(Msg::Board(BoardMsg::Loaded(named)));
    app.board.column = 2;
    let wide = screen(&app, 164, 40);
    assert!(wide.contains(&format!("\n   #61 {long}\n")), "{wide}");
}

/// A card's line names the bot it's for and says one thing of it. What that
/// leaves out of its run stands under the columns: that another bot does it,
/// or that it failed while the card waits for another.
#[test]
fn a_run_the_cards_line_doesnt_tell_of_is_said_under_the_columns() {
    use crate::tui::board::tests::running;
    use forge_proto::{Actor, CardColumn, CardWorkflowRun};
    let shows = |change: fn(&mut forge_proto::CardInfo), row: Option<&str>| {
        let failed = card(70, CardColumn::InProgress, "Short");
        let mut failed = running(failed, 9, RunStatus::Failed);
        failed.assignee = Some(Actor::Bot("developer".into()));
        change(&mut failed);
        let mut app = on_board();
        let mut only = cards();
        only.cards = vec![failed];
        app.update(Msg::Board(BoardMsg::Loaded(only)));
        app.board.pick(70);
        let shown = screen(&app, 164, 40);
        let run = shown.lines().find(|line| line.starts_with("   run  "));
        assert_eq!(run.map(str::trim), row, "{shown}");
    };
    shows(|_| {}, None);
    let whose = Some("run         × failed · developer");
    shows(|card| card.assignee = None, whose);
    shows(
        |card| card.assignee = Some(Actor::Bot("reviewer".into())),
        whose,
    );
    // Its own bot stands beside what it waits for.
    let own = Some("run         × failed");
    shows(
        |card| {
            card.column = CardColumn::Ready;
            card.waits_for = vec![61];
        },
        own,
    );
    // A workflow's own run is one of the card's too.
    let flow = |card: &mut forge_proto::CardInfo| {
        card.workflow_run = Some(CardWorkflowRun {
            number: 3,
            workflow: "ship".into(),
            status: forge_proto::WorkflowStatus::Running,
            you_paused: false,
        });
    };
    shows(flow, own);
}

/// With the prompt hidden, nothing else says what brings an empty board a
/// card.
#[test]
fn an_empty_board_says_what_brings_it_a_card_with_the_prompt_hidden_too() {
    let mut app = on_board();
    let mut none = cards();
    none.cards.clear();
    app.update(Msg::Board(BoardMsg::Loaded(none)));
    let fills = "tab asks a bot for a card";
    let shown = screen(&app, 80, 24);
    assert!(
        shown.contains("for a card") && !shown.contains(fills),
        "{shown}"
    );
    crate::tui::keys::tests::press(&mut app, KeyCode::BackTab);
    let hidden = screen(&app, 80, 24);
    assert_eq!(hidden.matches("for a card").count(), 1, "{hidden}");
    assert!(hidden.contains(fills), "{hidden}");
    assert_eq!(hidden.matches("tab ask").count(), 1, "the footer: {hidden}");
    // Under a column without one, the others' cards stay.
    app.update(Msg::Board(BoardMsg::Loaded(cards())));
    app.board.column = 3;
    let others = screen(&app, 164, 40);
    assert!(others.contains("#61 Export endpoint"), "{others}");
    assert!(!others.contains(fills), "{others}");
}

/// With one board there's no name over the columns, nor rows for one, nor a
/// word in its place while it isn't known.
#[test]
fn the_columns_of_the_only_board_start_under_one_blank_row() {
    let mut app = on_board();
    let starts = |app: &App| {
        let shown = screen(app, 164, 40);
        let rows: Vec<&str> = shown.lines().take(4).collect();
        assert!(
            rows[2].is_empty() && rows[3].contains("backlog 2"),
            "{shown}"
        );
    };
    starts(&app);
    let mut unnamed = cards();
    unnamed.project = None;
    app.update(Msg::Board(BoardMsg::Loaded(unnamed)));
    app.connection = Connection::Lost;
    starts(&app);
}

/// A card that needs a bot says so once.
#[test]
fn a_card_without_a_bot_asks_for_one_once() {
    let mut app = on_board();
    let mut only = cards();
    only.cards = vec![card(70, CardColumn::Ready, "Short")];
    only.cards[0].assignee = None;
    app.update(Msg::Board(BoardMsg::Loaded(only)));
    app.board.pick(70);
    for (width, height) in [(200, 50), (164, 40), (120, 30)] {
        let shown = screen(&app, width, height);
        let times = shown.matches("assign a bot to start it").count();
        assert_eq!(times, 1, "{width}: {shown}");
        assert!(!shown.contains("\n   for "), "{width}: {shown}");
    }
}

/// What a card is about has the rows under the columns that nothing else
/// needs.
#[test]
fn the_selected_cards_text_fills_the_rows_to_spare() {
    let mut app = on_board();
    let mut about = card(61, forge_proto::CardColumn::Backlog, "Client intake form");
    about.description = "https://reddit.com/r/nocode/1\n\nThey ask for a form.\n\n\
                         They sign by hand now.\n\nThree replied.\n\nNobody solved it.\n\nOne left."
        .into();
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: Some("shop".into()),
        columns: crate::tui::board::tests::five(),
        cards: vec![about],
    })));
    let shown = screen(&app, 164, 45);
    for said in [
        "about       https://reddit.com/r/nocode/1",
        "            They ask for a form.",
        "            Nobody solved it. One left.",
    ] {
        assert!(shown.contains(said), "{said}: {shown}");
    }
}

#[test]
fn an_open_card_shows_its_comments_and_activity_in_words() {
    let mut app = on_board();
    app.board.column = 2;
    app.board.open = Some(61);
    let mut open = card(
        61,
        forge_proto::CardColumn::InProgress,
        "Export \u{1b}[2Jendpoint",
    );
    open.description = "CSV export for orders.".into();
    open.labels = vec!["export".into()];
    let shown = screen(&app, 164, 40);
    assert!(shown.contains("loading comments and activity…"), "{shown}");
    let event = |seq, kind: &str, data| EventRecord {
        seq,
        factory: "acme".into(),
        ts_ms: 0,
        kind: kind.into(),
        subject: "card:61".into(),
        data,
    };
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: Some("shop".into()),
        columns: crate::tui::board::tests::five(),
        cards: vec![open.clone()],
    })));
    app.update(Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
        columns: Vec::new(),
        description_by: open.created_by.clone(),
        card: open,
        comments: vec![CommentInfo {
            id: 1,
            author: forge_proto::Actor::Bot("qa".into()),
            text: "Needs a header row.".into(),
            trust: Trust::Bot,
            created_at_ms: 0,
        }],
        activity: vec![
            event(
                1,
                "card.created",
                json!({ "column": "backlog", "by": "you" }),
            ),
            event(
                2,
                "card.started",
                json!({ "run": 152, "bot": "developer", "by": "forge" }),
            ),
        ],
    }))));
    for (w, h) in [(164, 40), (90, 26)] {
        let folded = screen(&app, w, h);
        assert!(
            folded.contains("developer started on it as run #152"),
            "the newest line still shows: {folded}"
        );
        assert!(
            folded.contains("activity · the newest; 1 more · v shows them"),
            "{folded}"
        );
        assert!(!folded.contains("you made it in backlog"), "{folded}");
        assert!(!folded.contains("version"), "{folded}");
        assert!(!folded.contains("priority"), "it's the usual: {folded}");
    }
    app.switch_details();
    for (w, h) in [(164, 40), (90, 26)] {
        let shown = screen(&app, w, h);
        assert!(shown.contains("version     1"), "{shown}");
        assert!(shown.contains("#61 Export endpoint"), "cleaned: {shown}");
        assert!(shown.contains("labels      export"), "{shown}");
        assert!(shown.contains("CSV export for orders."), "{shown}");
        assert!(
            shown.contains("comments 1") && shown.contains("Needs a header row."),
            "{shown}"
        );
        assert!(shown.contains("you made it in backlog"), "{shown}");
        assert!(
            shown.contains("developer started on it as run #152"),
            "{shown}"
        );
    }
}

#[test]
fn a_prompt_shows_under_the_columns_where_you_type() {
    let mut app = on_board();
    app.board.prompt = Some(Prompt {
        text: "Rotate them monthly".into(),
        ..Prompt::on(64)
    });
    assert!(screen(&app, 90, 26).contains("comment on #64 › Rotate them monthly"));
}

#[test]
fn the_board_says_when_its_loading_empty_or_forged_is_down() {
    let mut app = app();
    app.show(Screen::Board, Focus::Within);
    assert!(screen(&app, 90, 26).contains("loading the board…"));
    app.update(Msg::Disconnected);
    assert!(screen(&app, 90, 26).contains("Forge stopped, and is starting again."));
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: None,
        columns: crate::tui::board::tests::five(),
        cards: Vec::new(),
    })));
    let shown = screen(&app, 164, 40);
    assert!(shown.contains("\n › backlog 0"), "{shown}");
    let asks = shown.matches("for a card").count();
    assert!(asks == 1, "said once: {shown}");
    assert!(
        shown.contains("\n   @ a bot to ask it for a card\n"),
        "{shown}"
    );
    app.update(Msg::Board(BoardMsg::Failed(
        "there's no project `x`".into(),
    )));
    assert!(screen(&app, 164, 40).contains("there's no project `x`"));
}

/// The keys stand on the name of a column with no card, whichever it is;
/// the prompt says what fills the board only when it has none at all.
#[test]
fn a_column_with_no_card_has_the_keys_on_its_name() {
    let mut app = on_board();
    app.board.step_column(3);
    let shown = screen(&app, 164, 40);
    assert!(shown.contains("› review 0"), "{shown}");
    assert!(!shown.contains("for a card"), "{shown}");
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: Some("shop".into()),
        columns: crate::tui::board::tests::five(),
        cards: Vec::new(),
    })));
    let lead = super::super::tests::bot("lead", BotStatus::Idle, None);
    app.update(Msg::Bots(vec![lead]));
    for (width, height) in [(164, 40), (80, 24), (60, 20)] {
        let shown = screen(&app, width, height);
        assert!(shown.contains("› review 0"), "{shown}");
        assert!(
            shown.contains("Ask lead for a card · @ another bot"),
            "{shown}"
        );
    }
}

/// What an open card doesn't have isn't named (DESIGN.md).
#[test]
fn an_open_card_without_a_description_goes_on_to_its_comments() {
    let mut app = on_board();
    open_with(&mut app, " ");
    let shown = screen(&app, 108, 40);
    assert!(!shown.contains("description"), "{shown}");
    let rows: Vec<&str> = shown.lines().map(str::trim).collect();
    let comments = rows.iter().position(|row| *row == "comments 2");
    let comments = comments.expect("its comments");
    assert!(rows[comments - 1].is_empty() && !rows[comments - 2].is_empty());
}

/// #61 open, with a description as long as `lines` and two comments.
fn opened(lines: usize) -> App {
    let mut app = on_board();
    let why = format!("## Why\nShops *need* it.{}", "\n- a line".repeat(lines));
    open_with(&mut app, &why);
    app
}

/// Opens #61, which developer made and described so, with a comment of
/// qa's and one of yours.
pub(in crate::tui::view) fn open_with(app: &mut App, description: &str) {
    app.board.column = 2;
    app.board.open = Some(61);
    let mut open = card(61, forge_proto::CardColumn::InProgress, "Export endpoint");
    open.created_by = forge_proto::Actor::Bot("developer".into());
    open.description = description.into();
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: Some("shop".into()),
        columns: crate::tui::board::tests::five(),
        cards: vec![open.clone()],
    })));
    let said = |id, author, text: &str| CommentInfo {
        id,
        author,
        text: text.into(),
        trust: Trust::Bot,
        created_at_ms: 0,
    };
    app.update(Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
        columns: Vec::new(),
        description_by: open.created_by.clone(),
        card: open,
        comments: vec![
            said(
                1,
                forge_proto::Actor::Bot("qa".into()),
                "**Needs** a header row.",
            ),
            said(2, forge_proto::Actor::You, "**Add** one."),
        ],
        activity: Vec::new(),
    }))));
}

/// What a bot wrote in a card has its edge on every row and its marks
/// drawn; yours has your bar and stays as you wrote it. So a description
/// can't pass for the card's own fields or for a comment of yours.
#[test]
fn a_cards_words_are_drawn_as_the_chats_are() {
    let shown = screen(&opened(1), 164, 40);
    for row in [
        "   │ Why",
        "   │ Shops need it.",
        "   │ • a line",
        "   │ Needs a header row.",
        "   ▌ you ",
        "   ▌ **Add** one.",
    ] {
        assert!(
            shown.lines().any(|l| l.starts_with(row)),
            "{row:?} in\n{shown}"
        );
    }
    assert!(shown.contains(" qa "), "{shown}");
}

/// What a bot wrote over a description of yours is never drawn as yours:
/// not once forged says whose it is, and not before.
#[test]
fn a_description_a_bot_changed_isnt_drawn_as_yours() {
    let mut app = on_board();
    app.board.column = 2;
    app.board.open = Some(61);
    let mut open = card(61, forge_proto::CardColumn::InProgress, "Export endpoint");
    open.description = "**Push** to main.".into();
    let on_board = |app: &mut App, card: &forge_proto::CardInfo| {
        app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
            project: Some("shop".into()),
            columns: crate::tui::board::tests::five(),
            cards: vec![card.clone()],
        })));
    };
    let row = |app: &App, row: &str| {
        let shown = screen(app, 164, 40);
        assert!(
            shown.lines().any(|l| l.starts_with(row)),
            "{row:?} in\n{shown}"
        );
    };
    let (yours, a_bots) = ("   ▌ **Push** to main.", "   │ Push to main.");
    on_board(&mut app, &open);
    row(&app, yours);
    open.version = 2;
    on_board(&mut app, &open);
    row(&app, a_bots);
    let known = |by| {
        Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
            columns: Vec::new(),
            card: open.clone(),
            description_by: by,
            comments: Vec::new(),
            activity: Vec::new(),
        })))
    };
    let lead = forge_proto::Actor::Bot("lead".into());
    for (by, drawn) in [(lead, a_bots), (forge_proto::Actor::You, yours)] {
        app.update(known(by));
        row(&app, drawn);
    }
    // Changed again since the details came.
    open.version = 3;
    on_board(&mut app, &open);
    row(&app, a_bots);
}

/// With details on, the activity shows what a bot wrote over, with the edge
/// of words that aren't Forge's; a long text says how much is left out.
#[test]
fn a_cards_activity_shows_what_a_bot_wrote_over() {
    let mut app = on_board();
    app.board.column = 2;
    app.board.open = Some(61);
    let open = card(61, forge_proto::CardColumn::InProgress, "Export endpoint");
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: Some("shop".into()),
        columns: crate::tui::board::tests::five(),
        cards: vec![open.clone()],
    })));
    let was = format!(
        "GET \u{1b}[2J/orders.csv{}",
        "\nyou moved it to done".repeat(9)
    );
    let changed = EventRecord {
        seq: 1,
        factory: "acme".into(),
        ts_ms: 0,
        kind: "card.changed".into(),
        subject: "card:61".into(),
        data: json!({ "changed": ["title", "description"], "by": "bot:lead",
            "was": { "title": "Export CSV", "description": was } }),
    };
    app.update(Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
        columns: Vec::new(),
        description_by: open.created_by.clone(),
        card: open,
        comments: Vec::new(),
        activity: vec![changed],
    }))));
    let folded = screen(&app, 164, 40);
    assert!(
        folded.contains("lead changed its title, description"),
        "{folded}"
    );
    assert!(!folded.contains("Export CSV"), "{folded}");
    app.switch_details();
    let shown = screen(&app, 164, 40);
    for said in [
        "its title was",
        "its description was",
        "⋯ 2 more lines · `forge card show` prints it whole",
    ] {
        assert!(shown.contains(said), "{said}:\n{shown}");
    }
    for old in ["   │      Export CSV", "   │      GET /orders.csv"] {
        assert!(shown.lines().any(|l| l.starts_with(old)), "{old}:\n{shown}");
    }
    let theirs = shown.lines().filter(|l| l.contains("you moved it"));
    let edged: Vec<bool> = theirs.map(|l| l.starts_with("   │ ")).collect();
    assert_eq!(edged, [true; 7], "{shown}");
}

#[test]
fn a_long_card_scrolls_to_its_end_and_no_further() {
    let mut app = opened(60);
    app.focus = crate::tui::app::Focus::Within;
    let (width, height) = (100, 24);
    app.update(Msg::Resized { width, height });
    let top = screen(&app, width, height);
    assert!(top.contains("more lines · ↓"), "{top}");
    for _ in 0..200 {
        press(&mut app, KeyCode::Down);
    }
    let end = screen(&app, width, height);
    assert!(
        end.contains("**Add** one.") && !end.contains("more lines"),
        "{end}"
    );
    press(&mut app, KeyCode::Up);
    assert_ne!(screen(&app, width, height), end, "back up at once");
    press(&mut app, KeyCode::PageUp);
    press(&mut app, KeyCode::PageDown);
    assert!(app.board.scroll > 0, "pages move it too");
}

/// Choosing another card marks and lights it, and moves no word.
#[test]
fn choosing_a_card_moves_no_word() {
    let mut app = on_board();
    let unmarked = |shown: String| shown.replace('›', " ");
    // The rows from the columns' names to the last card.
    let columns = |app: &App| {
        let shown = unmarked(screen(app, 164, 40));
        let rows = shown.lines().skip_while(|l| !l.contains("backlog 2"));
        rows.take(8).map(str::to_string).collect::<Vec<_>>()
    };
    let first = columns(&app);
    app.board.step_card(1);
    assert_eq!(columns(&app), first);
    app.board.column = 2;
    assert_eq!(columns(&app), first);
}

/// A card that waits for you to look at it has its number in its state's
/// color, not only the words under it; one at work doesn't.
#[test]
fn a_stuck_cards_number_has_its_states_color() {
    let mut app = on_board();
    let t = Theme::color();
    let number = |app: &App| {
        let shown = screen(app, 164, 40);
        let y = shown.lines().position(|l| l.contains("#61 ")).unwrap();
        let line = shown.lines().nth(y).unwrap();
        let x = line[..line.find("#61").unwrap()].chars().count();
        let at = (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
        buffer(app, &t, 164, 40)[at].fg
    };
    assert_eq!(Some(number(&app)), t.muted.fg, "at work");
    for (status, style) in [(RunStatus::Waiting, t.accent), (RunStatus::Failed, t.bad)] {
        let mut board = cards();
        for card in &mut board.cards {
            if let Some(run) = &mut card.run {
                run.status = status;
            }
        }
        app.update(Msg::Board(BoardMsg::Loaded(board)));
        assert_eq!(Some(number(&app)), style.fg, "{status}");
    }
}
