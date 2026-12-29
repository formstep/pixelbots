//! What a project's page says, its columns most of all. Whole screens are
//! `view::drawn::project`'s.

use super::super::tests::{buffer, screen};
use super::*;
use crate::tui::app::{Focus, Msg, Screen};
use crate::tui::board::tests::{card, five, running, shop_board as cards};
use crate::tui::board::{BoardMsg, Notice};
use crate::tui::keys::project::tests::on_board;
use crate::tui::keys::tests::press;
use crate::tui::stands;
use forge::faces::{Characters, Eyes, Shape};
use forge_proto::{
    Actor, BoardColumn, BoardInfo, CardColumn, CardInfo, CardWorkflowRun, ColumnInfo, RunStatus,
    WorkflowStatus,
};
use ratatui::crossterm::event::KeyCode;

/// [`on_board`], where developer is at work on #61's run 152, and stands as
/// a newer run does, queued behind it.
fn at_work() -> App {
    let mut app = on_board();
    for bot in &mut app.bots {
        if bot.id == "developer" {
            bot.status = forge_proto::BotStatus::Queued;
            bot.standing = stands::bot(bot.status);
            bot.run = Some(153);
        }
    }
    app
}

fn line_with<'a>(text: &'a str, needle: &str) -> &'a str {
    text.lines()
        .find(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line with {needle:?} in\n{text}"))
}

/// forged sends `shop`'s board with only these.
fn cards_are(app: &mut App, cards: Vec<forge_proto::CardInfo>) {
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: "shop".into(),
        columns: five(),
        cards: stands::cards(cards),
    })));
}

/// A board of prospects like the mockup's, `board-columns/Board`.
pub(in crate::tui::view) fn prospects() -> BoardInfo {
    let columns = [
        ("found", "Found", CardColumn::Backlog),
        ("draft-it", "Draft it", CardColumn::Ready),
        ("to-send", "To send", CardColumn::InProgress),
        ("follow-up", "Follow up", CardColumn::Review),
        ("closed", "Declined", CardColumn::Done),
    ];
    let columns = columns.map(|(id, name, acts_as)| BoardColumn {
        column: ColumnInfo {
            id: id.into(),
            name: name.into(),
            acts_as,
        },
        starts: Vec::new(),
        off: Vec::new(),
    });
    let on = |number, at: usize, title: &str| {
        let mut card = card(number, columns[at].column.acts_as, title);
        card.place = Some(columns[at].clone());
        card.assignee = None;
        card
    };
    BoardInfo {
        project: "shop".into(),
        cards: vec![
            on(47, 0, "Northwind Accounting"),
            on(42, 1, "Wingtip Onboarding"),
            on(41, 2, "Litware Agency"),
            on(29, 3, "Trey Research"),
            on(24, 4, "Alpine Ski House"),
        ],
        columns: columns.into(),
    }
}

/// As many as fit, with the others named over them (ADR 39).
#[test]
fn the_columns_a_board_names_itself_are_shown_or_named() {
    let mut app = on_board();
    app.update(Msg::Board(BoardMsg::Loaded(prospects())));
    app.board.pick(47);
    let shown = screen(&app, 164, 44);
    let heads = line_with(&shown, "Found 1");
    let five = [
        "Found 1",
        "Draft it 1",
        "To send 1",
        "Follow up 1",
        "Declined 1",
    ];
    let at = five.map(|head| heads.find(head));
    assert!(at.iter().all(Option::is_some) && at.is_sorted(), "{heads}");
    assert!(!shown.contains(" ›\n"), "none is out of view: {shown}");

    let small = screen(&app, 80, 24);
    let over = line_with(&small, "Follow up 1");
    assert!(over.ends_with("  Follow up 1 · Declined 1 ›"), "{small}");
    for _ in 0..4 {
        press(&mut app, KeyCode::Right);
    }
    assert_eq!(app.card_at(), Some(24));
    let small = screen(&app, 80, 24);
    assert!(small.contains("\n   ‹ Found 1 · Draft it 1\n"), "{small}");

    // A column that's gone: the keys stay on a card.
    let mut fewer = prospects();
    fewer.columns.pop();
    fewer.cards.pop();
    app.update(Msg::Board(BoardMsg::Loaded(fewer)));
    assert_eq!(app.card_at(), Some(29));
}

/// How many cards are out of view, and that one of them asks you, is what
/// you'd miss.
#[test]
fn where_the_hidden_columns_names_dont_fit_their_counts_do() {
    let mut app = on_board();
    let mut board = prospects();
    let long = |place: &mut BoardColumn| place.column.name += " by the whole team";
    board.columns.iter_mut().for_each(long);
    for card in &mut board.cards {
        card.place.as_mut().map(long);
    }
    let asks = board.cards.pop().expect("a card");
    let asks = running(asks, 9, RunStatus::Waiting);
    board.cards.push(CardInfo {
        column: CardColumn::InProgress,
        ..asks
    });
    app.update(Msg::Board(BoardMsg::Loaded(board)));
    app.board.pick(47);
    let small = screen(&app, 60, 20);
    let over = line_with(&small, "asks you");
    assert!(over.ends_with("  1 · 1 · 1   asks you ›"), "{small}");
}

#[test]
fn a_column_without_cards_isnt_shown() {
    let shown = screen(&on_board(), 164, 44);
    let heads = line_with(&shown, "backlog 2");
    let at = ["backlog 2", "ready 1", "in progress 1", "done 1"].map(|h| heads.find(h));
    assert!(at.iter().all(Option::is_some) && at.is_sorted(), "{heads}");
    assert!(!shown.contains("review"), "{shown}");
}

/// A bot's face looks around on the card it's at work on, and only there.
#[test]
fn a_card_says_its_state_in_words_and_with_details_its_run() {
    let cat = |eyes| Shape::numbered(3).small(Characters::Sextants, eyes);
    let (open, looks) = (cat(Eyes::Open), cat(Eyes::LeftClosed));
    let mut app = at_work();
    app.settings.characters = Characters::Sextants;
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    let shown = screen(&app, 164, 44);
    assert!(shown.contains("› #64 Rotate JWT signing keys"), "{shown}");
    assert!(shown.contains(&format!("{open} ● working")), "{shown}");
    assert!(shown.contains(&format!("{open} waits for #61")), "{shown}");
    assert!(!shown.contains("run #"), "{shown}");
    app.frame = 2;
    let later = screen(&app, 164, 44);
    assert!(later.contains(&format!("{looks} ● working")), "{later}");
    assert!(later.contains(&format!("{open} waits for #61")), "{later}");
    app.switch_details();
    let shown = screen(&app, 164, 44);
    assert!(shown.contains(&format!("{looks} ● run #152")), "{shown}");
}

/// By its words and its colour.
#[test]
fn what_goes_on_with_a_card_stands_under_its_title() {
    use CardColumn::{Backlog, InProgress, Ready};
    let t = Theme::color();
    let works = |number, status| running(card(number, InProgress, "Work"), number, status);
    let nobodys = |number, column| CardInfo {
        assignee: None,
        ..card(number, column, "Nobody's")
    };
    let mut held = card(7, Ready, "On no branch");
    held.on_no_branch = Some("~/git/shop".into());
    let mut paused = card(8, InProgress, "By a workflow");
    paused.workflow_run = Some(CardWorkflowRun {
        number: 3,
        workflow: "feature".into(),
        status: WorkflowStatus::Paused,
        you_paused: true,
        standing: forge_proto::Standing::Paused,
    });
    let yours = CardInfo {
        assignee: Some(Actor::You),
        ..card(11, Backlog, "Yours")
    };
    let mut limited = works(4, RunStatus::Waiting);
    limited.run.as_mut().expect("a run").wait_reason = Some(forge_proto::WaitReason::Provider);
    let mut app = on_board();
    for (card, says, style) in [
        (limited, "▚▄▞ waits for Claude", t.muted),
        (works(1, RunStatus::Running), "● working", t.good),
        (works(2, RunStatus::Waiting), "◆ asks you", t.accent),
        (works(3, RunStatus::Failed), "× failed", t.bad),
        (works(5, RunStatus::Completed), "◆ finished", t.accent),
        (paused, "■ workflow paused", t.bad),
        (nobodys(9, Ready), "assign a bot to start it", t.accent),
        (nobodys(10, Backlog), "unassigned", t.muted),
        (yours, "you", t.muted),
        (card(12, Backlog, "Nothing yet"), "developer", t.muted),
    ] {
        let number = format!("#{} ", card.number);
        cards_are(&mut app, vec![card]);
        let drawn = buffer(&app, &t, 164, 44);
        let rows: Vec<_> = drawn.content().chunks(164).collect();
        let text = |row: &[ratatui::buffer::Cell]| {
            let text: String = row.iter().map(ratatui::buffer::Cell::symbol).collect();
            text.trim_end().to_string()
        };
        let title = rows.iter().position(|row| text(row).contains(&number));
        let under = rows[title.expect("its title") + 1];
        assert!(text(under).ends_with(says), "{number}: {}", text(under));
        let last = under.iter().rfind(|cell| cell.symbol() != " ");
        assert_eq!(last.map(|cell| cell.fg), style.fg, "{number}");
    }
}

/// The card names only its newest run, and an older one may ask you.
#[test]
fn a_card_that_waits_for_claude_still_says_that_an_older_run_asks_you() {
    let mut app = on_board();
    let limited = |number| {
        let mut card = running(
            card(number, CardColumn::InProgress, "Work"),
            9,
            RunStatus::Waiting,
        );
        card.run.as_mut().expect("a run").wait_reason = Some(forge_proto::WaitReason::Provider);
        card
    };
    // Which of them forged says asks you, by the older run.
    let mut cards = stands::cards(vec![limited(1), limited(2)]);
    cards[0].standing = Some(forge_proto::Standing::AsksYou);
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: "shop".into(),
        columns: five(),
        cards,
    })));
    let older = |number, card, why| forge_proto::RunSummary {
        card: Some(card),
        wait_reason: why,
        standing: stands::run(RunStatus::Waiting, why),
        ..crate::tui::keys::tests::run(number, "all", RunStatus::Waiting)
    };
    app.update(Msg::Runs(vec![
        older(8, 2, Some(forge_proto::WaitReason::GoOn)),
        older(7, 1, None),
    ]));
    let shown = screen(&app, 164, 44);
    assert_eq!(shown.matches("◆ asks you").count(), 1, "{shown}");
    assert_eq!(shown.matches("waits for Claude").count(), 1, "{shown}");
    app.switch_details();
    let shown = screen(&app, 164, 44);
    assert!(shown.contains("◆ run #7 asks you"), "{shown}");
    assert!(shown.contains("run #9 waits for Claude"), "{shown}");
}

/// A card whose run ended waits for your word; one that's done needs none,
/// nor does one you said yes to, while its work comes in.
#[test]
fn a_card_whose_run_ended_is_finished_until_its_done() {
    let mut app = on_board();
    let mut board = cards();
    for card in &mut board.cards {
        if [61, 58].contains(&card.number) {
            *card = running(card.clone(), 152, RunStatus::Completed);
        }
    }
    app.update(Msg::Board(BoardMsg::Loaded(board.clone())));
    let shown = screen(&app, 164, 44);
    assert_eq!(shown.matches("◆ finished").count(), 1, "{shown}");
    let coming = board.cards.iter_mut().find(|card| card.number == 61);
    coming.expect("#61").coming = Some(forge_proto::CardComing {
        onto: "main".into(),
        folder: "/code/shop".into(),
        files: forge_proto::YourFiles::Along,
        now: forge_proto::ComingNow::Merging { again: false },
    });
    board.cards = stands::cards(board.cards);
    app.update(Msg::Board(BoardMsg::Loaded(board)));
    let shown = screen(&app, 164, 44);
    assert!(shown.contains("● comes in…"), "{shown}");
    assert!(!shown.contains("◆ finished"), "{shown}");
}

/// The light reaches from the page's edge across its column, a cell wider
/// than a quarter of the page is with the blank ones between them.
#[test]
fn choosing_a_card_lights_it_across_its_column_and_moves_no_word() {
    for (width, last) in [(191, 69), (164, 62)] {
        let mut app = on_board();
        app.update(Msg::Resized { width, height: 44 });
        let t = Theme::color();
        let unmarked = |app: &App| {
            let shown = screen(app, width, 44).replace('›', " ");
            let rows = shown.lines().skip_while(|l| !l.contains("backlog 2"));
            rows.take(12).map(str::to_string).collect::<Vec<_>>()
        };
        let first = unmarked(&app);
        let shown = screen(&app, width, 44);
        let y = shown.lines().position(|l| l.contains("› #64"));
        let y = u16::try_from(y.expect("#64")).expect("on the screen");
        let painted = buffer(&app, &t, width, 44);
        let lit = |x: u16| Some(painted[(x, y)].bg) == t.picked.bg;
        assert_eq!([30, last, last + 2].map(lit), [true, true, false]);
        for key in [KeyCode::Down, KeyCode::Right, KeyCode::Right] {
            press(&mut app, key);
            assert_eq!(unmarked(&app), first);
        }
    }
}

#[test]
fn what_a_key_came_to_stands_on_the_prompts_rule() {
    let mut app = on_board();
    app.board.notice = Some(Notice::news("#64 · ready".into()));
    let shown = screen(&app, 80, 24);
    assert!(shown.contains("\n── #64 · ready ──"), "{shown}");
}

#[test]
fn the_page_says_when_its_cards_are_loading_failed_or_forge_is_off() {
    let mut app = on_board();
    app.board.info = None;
    let says = |app: &App, words: &str| {
        let shown = screen(app, 80, 24);
        assert!(shown.contains(words), "{words}: {shown}");
    };
    says(&app, "\n   loading…\n");
    app.update(Msg::Board(BoardMsg::Failed("the database is busy".into())));
    says(&app, "\n   × can't be read: the database is busy\n");
    app.update(Msg::Disconnected);
    says(&app, "\n   Forge stopped, and is starting again.");
}

/// Without Forge nothing loads, and why stands there once.
#[test]
fn what_isnt_here_loads_only_while_forge_can_send_it() {
    let mut app = on_board();
    app.board.info = None;
    app.projects.list.clear();
    let shown = screen(&app, 80, 24);
    assert_eq!(shown.matches("loading…").count(), 1, "{shown}");
    app.update(Msg::Disconnected);
    let shown = screen(&app, 80, 24);
    let why = "Forge stopped, and is starting again.";
    assert_eq!(shown.matches(why).count(), 1, "{shown}");
    app.show(Screen::About, Focus::Within);
    let shown = screen(&app, 80, 24);
    assert!(shown.contains(why) && !shown.contains("loading"), "{shown}");
}

/// The prompt alone says what brings it one.
#[test]
fn a_project_without_cards_is_blank() {
    let mut app = on_board();
    cards_are(&mut app, Vec::new());
    for (width, height) in [(164, 44), (80, 24), (60, 20)] {
        let shown = screen(&app, width, height);
        assert_eq!(
            shown.matches("Write to shop for a first card").count(),
            1,
            "{shown}"
        );
        assert!(!shown.contains("backlog"), "{shown}");
    }
}

/// And one where that shows more cards of a short terminal's column.
#[test]
fn a_long_title_has_two_rows_where_theres_room() {
    let mut app = on_board();
    let title = "Export endpoint GET /orders.csv for every shop";
    let its = |n| card(n, CardColumn::Backlog, title);
    let widest = "› #64 Export endpoint GET /orders.csv";
    cards_are(&mut app, vec![its(64)]);
    let roomy = screen(&app, 80, 24);
    assert!(line_with(&roomy, "#64 Exp").ends_with(widest), "{roomy}");
    cards_are(&mut app, (64..72).map(its).collect());
    let full = screen(&app, 80, 24);
    assert!(line_with(&full, "#64 Exp").ends_with('…'), "{full}");
}
