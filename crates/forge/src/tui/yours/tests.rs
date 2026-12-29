//! `^p` and `^n` through your own messages: where they go, what they leave as
//! it was, and looking for one in older pages. How it's said is printed by
//! `view::drawn::previous`.

use super::*;
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{Focus, Msg, Request, Screen};
use crate::tui::card_page::tests as card;
use crate::tui::keys::asks::tests::{ask, show};
use crate::tui::keys::tests::{ctrl, press, type_text, with_bots};
use crate::tui::messages::Page;
use crate::tui::messages::tests::{SIZES, older, opened};
use crate::tui::mouse::tests::{at, click, click_on};
use crate::tui::view::tests::{beside, first_row, screen};
use forge_proto::Actor;
use ratatui::crossterm::event::{KeyCode, MouseButton, MouseEventKind};
use ratatui::layout::Position;

type Size = (u16, u16);
/// A way to leave, or a state, and its name.
type Named<T> = (&'static str, T);
const SMALL: Size = (80, 24);
const SAID: &str = "↑ previous message ^p";

fn rows(app: &App, size: Size) -> Vec<String> {
    let text = screen(app, size.0, size.1);
    text.lines().map(String::from).collect()
}

fn footer(app: &App) -> String {
    rows(app, SMALL).last().expect("a footer").clone()
}

fn says_previous(app: &App) -> bool {
    screen(app, SMALL.0, SMALL.1).contains(SAID)
}

/// Which message has its `you` row at the top of the chat.
fn on_top(app: &App, size: Size) -> i64 {
    let rows = rows(app, size);
    // Under the header, and its blank row where there's room for one.
    let head = first_row(size.1) + 2;
    let mut under = rows.iter().skip(head);
    let blank = under.position(|row| !beside(row).trim().is_empty());
    let top = head + blank.expect("a message");
    assert!(top <= head + 1, "{}", rows.join("\n"));
    assert!(rows[top].contains("▌ you"), "{}", rows.join("\n"));
    let said = rows[top + 1].rsplit(' ').next();
    said.and_then(|n| n.parse().ok()).expect("its number")
}

/// What forged answers for a chat of bots' messages 1 to `newest`, but for
/// those that are `yours`.
pub(crate) fn mostly_bots(newest: i64, before: Option<i64>, yours: &[i64]) -> Page {
    let until = before.map_or(newest, |before| before - 1);
    let from = (until - i64::from(Page::ASK) + 1).max(1);
    let said = (from..=until).map(|seq| {
        let (who, kind) = if yours.contains(&seq) {
            ("you", "you")
        } else {
            ("developer", "bot")
        };
        message(seq, "all", who, kind, &format!("message {seq}"))
    });
    Page::new(said.collect())
}

/// The lead's chat of `newest` messages at its newest, 80×24.
pub(crate) fn of_bots(newest: i64, yours: &[i64]) -> App {
    let mut app = with_bots();
    card::resize(&mut app, SMALL);
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    app.update(Msg::History {
        channel: "all".into(),
        page: mostly_bots(newest, None, yours),
    });
    app
}

fn asks(before: i64) -> Vec<Effect> {
    vec![Effect::Request(Request::LoadOlder {
        channel: "all".into(),
        before,
    })]
}

/// Answer each page that's asked for, from `effects` on, and how many.
pub(crate) fn answered(app: &mut App, mut effects: Vec<Effect>, yours: &[i64]) -> usize {
    let mut pages = 0;
    while let [Effect::Request(Request::LoadOlder { before, .. })] = effects[..] {
        pages += 1;
        effects = app.update(Msg::Older {
            channel: "all".into(),
            answer: Ok(mostly_bots(0, Some(before), yours)),
        });
    }
    assert_eq!(effects, []);
    pages
}

#[test]
fn each_press_goes_to_your_message_before_and_back_down_to_the_newest() {
    for size in SIZES {
        let mut app = opened(120, size);
        let mut up = Vec::new();
        for _ in 0..8 {
            assert_eq!(ctrl(&mut app, 'p'), []);
            up.push(on_top(&app, size));
        }
        let yours = |seq: &i64| seq % 3 == 0 && seq % 7 != 0;
        let every: Vec<i64> = (up[7]..=up[0]).rev().filter(yours).collect();
        assert_eq!(up, every, "{size:?}: none is left out");
        for seq in up.iter().rev().skip(1) {
            ctrl(&mut app, 'n');
            assert_eq!(on_top(&app, size), *seq, "{size:?}");
        }
        for _ in 0..40 {
            ctrl(&mut app, 'n');
        }
        assert_eq!(*app.place_here(), Place::Newest, "{size:?}");
    }
}

#[test]
fn a_message_partly_above_the_top_is_the_one_before() {
    let mut app = of_bots(60, &[30]);
    ctrl(&mut app, 'p');
    assert_eq!(on_top(&app, SMALL), 30);
    let place = app.place_here().clone();
    app.scroll_chat(1);
    ctrl(&mut app, 'p');
    assert_eq!(*app.place_here(), place, "its first row was out of view");
}

#[test]
fn a_second_click_in_the_same_spot_goes_one_further() {
    let mut app = of_bots(60, &[10, 20, 30]);
    let row = usize::from(SMALL.1) - 4;
    let shown = rows(&app, SMALL);
    let before = shown[row].split(SAID).next().expect("the words");
    let column = u16::try_from(before.chars().count()).expect("on the screen");
    for x in [column, column + 20] {
        ctrl(&mut app, 'n');
        assert_eq!(*app.place_here(), Place::Newest);
        for seq in [30, 20, 10] {
            screen(&app, SMALL.0, SMALL.1);
            click(&mut app, Position::new(x, SMALL.1 - 4));
            assert_eq!(on_top(&app, SMALL), seq);
        }
        app.show_newest();
    }
}

#[test]
fn only_what_you_wrote_counts() {
    let mut app = of_bots(3, &[]);
    for (seq, who, kind) in [
        (10, "you", "you"),
        (11, "you", "shell"),
        (12, "forge", "forge"),
        (13, "developer", "bot"),
    ] {
        let text = format!("message {seq}");
        app.update(posted(seq, &message(seq, "all", who, kind, &text)));
    }
    for seq in 20..40 {
        let said = message(seq, "all", "developer", "bot", "more");
        app.update(posted(seq, &said));
    }
    ctrl(&mut app, 'p');
    assert_eq!(on_top(&app, SMALL), 10);
}

#[test]
fn a_draft_and_its_cursor_stay_as_they_were() {
    let mut app = of_bots(60, &[20, 40]);
    type_text(&mut app, "And could #91 wait until");
    press(&mut app, KeyCode::Left);
    let draft = format!("{:?}", app.composer);
    for key in ['p', 'p', 'n', 'n'] {
        assert_eq!(ctrl(&mut app, key), []);
        assert_eq!(format!("{:?}", app.composer), draft, "^{key}");
        assert_eq!(app.focus(), Focus::Typing);
    }
}

#[test]
fn an_open_ask_stays_open_and_unanswered() {
    // In a project's chat: the factory's shows no ask.
    let mut app = of_bots(1, &[]);
    app.open("shop");
    app.update(Msg::History {
        channel: "shop".into(),
        page: mostly_bots(60, None, &[20, 40]),
    });
    show(
        &mut app,
        vec![ask(7, "shop", "cargo test", &["cargo test"])],
    );
    let mode = app.key_mode();
    assert_eq!(ctrl(&mut app, 'p'), []);
    assert_eq!(on_top(&app, SMALL), 40);
    assert_eq!(app.key_mode(), mode);
    // Nor while you edit its command.
    press(&mut app, KeyCode::Char('e'));
    let (mode, command) = (app.key_mode(), app.composer.text().to_string());
    assert_eq!(ctrl(&mut app, 'p'), []);
    assert_eq!(on_top(&app, SMALL), 20);
    ctrl(&mut app, 'n');
    assert_eq!((app.key_mode(), app.composer.text()), (mode, &*command));
    assert!(app.card().is_some());
}

#[test]
fn an_older_page_that_has_one_takes_you_there() {
    let mut app = of_bots(1000, &[450]);
    let effects = ctrl(&mut app, 'p');
    assert_eq!(effects, asks(801));
    assert_eq!(*app.place_here(), Place::Newest, "you stay where you are");
    assert!(footer(&app).starts_with("   looking for your previous message…  "));
    assert_eq!(answered(&mut app, effects, &[450]), 2);
    assert_eq!(on_top(&app, SMALL), 450);
    assert_eq!(app.search, None);
}

#[test]
fn another_press_while_it_looks_does_nothing() {
    let mut app = of_bots(1000, &[]);
    ctrl(&mut app, 'p');
    let search = app.search.clone();
    assert_eq!(ctrl(&mut app, 'p'), []);
    click_on(&mut app, SAID);
    assert_eq!(app.search, search);
    // What you write doesn't end it.
    type_text(&mut app, "hi");
    assert_eq!(app.search, search);
}

#[test]
fn five_pages_without_one_say_how_many_and_the_next_press_looks_on() {
    let mut app = of_bots(3000, &[1100]);
    let effects = ctrl(&mut app, 'p');
    assert_eq!(answered(&mut app, effects, &[1100]), 5);
    let says = "   none of yours in the last 1200 · ^p looks on  ";
    assert!(footer(&app).starts_with(says), "{}", footer(&app));
    assert_eq!(*app.place_here(), Place::Newest);
    // It's said until your next key, which may be the one that looks on.
    let effects = ctrl(&mut app, 'p');
    assert_eq!(answered(&mut app, effects, &[1100]), 4);
    assert_eq!(on_top(&app, SMALL), 1100);
}

#[test]
fn with_one_of_yours_below_only_the_messages_before_it_are_counted() {
    let mut app = of_bots(3000, &[2901]);
    assert_eq!(ctrl(&mut app, 'p'), []);
    assert_eq!(on_top(&app, SMALL), 2901);
    let place = app.place_here().clone();
    let effects = ctrl(&mut app, 'p');
    assert_eq!(answered(&mut app, effects, &[]), 5);
    let says = "   none of yours in 1100 older ones · ^p looks on  ";
    assert!(footer(&app).starts_with(says), "{}", footer(&app));
    assert_eq!(*app.place_here(), place);
    press(&mut app, KeyCode::Char('x'));
    assert!(!footer(&app).contains("none of yours"));
}

#[test]
fn a_chat_without_an_earlier_one_says_so_until_your_next_key() {
    for (newest, pages) in [(60, 0), (500, 2)] {
        let mut app = of_bots(newest, &[]);
        let effects = ctrl(&mut app, 'p');
        assert_eq!(answered(&mut app, effects, &[]), pages);
        assert!(footer(&app).starts_with("   no earlier message of yours here  "));
        assert_eq!(*app.place_here(), Place::Newest);
        press(&mut app, KeyCode::Char('x'));
        assert!(!footer(&app).contains("no earlier"));
    }
}

#[test]
fn a_page_that_fails_says_why_and_the_next_press_tries_again() {
    let mut app = of_bots(1000, &[700]);
    ctrl(&mut app, 'p');
    older(&mut app, Err("can't reach forged".into()));
    let says = "   ^p tries again · older messages didn't load: can't reach forged  ";
    assert!(footer(&app).starts_with(says), "{}", footer(&app));
    assert_eq!(*app.place_here(), Place::Newest, "you stay where you are");
    let effects = ctrl(&mut app, 'p');
    assert_eq!(effects, asks(801));
    answered(&mut app, effects, &[700]);
    assert_eq!(on_top(&app, SMALL), 700);
}

#[test]
fn going_elsewhere_ends_the_search_and_a_late_page_moves_nothing() {
    let ends: [Named<fn(&mut App)>; 6] = [
        ("pgup", |app| drop(press(app, KeyCode::PageUp))),
        ("the wheel", |app| drop(app.scroll_chat(-3))),
        ("end", |app| drop(press(app, KeyCode::End))),
        ("^n", |app| drop(ctrl(app, 'n'))),
        ("another chat", |app| drop(app.open("shop"))),
        ("there and back", |app| {
            app.open("shop");
            app.open("all");
        }),
    ];
    for (name, end) in ends {
        for scrolled in [0, -20] {
            let mut app = of_bots(1000, &[700]);
            app.scroll_chat(scrolled);
            assert_eq!(ctrl(&mut app, 'p'), asks(801));
            end(&mut app);
            assert_eq!(app.search, None, "{name}");
            let place = app.place_here().clone();
            let effects = app.update(Msg::Older {
                channel: "all".into(),
                answer: Ok(mostly_bots(0, Some(801), &[700])),
            });
            assert_eq!(effects, [], "{name}: no page after it");
            assert_eq!(*app.place_here(), place, "{name}, {scrolled}");
        }
    }
}

/// It joins a page that a scroll asked for already.
#[test]
fn a_page_on_its_way_isnt_asked_for_twice() {
    let mut app = of_bots(1000, &[700]);
    crate::tui::messages::tests::to_the_top(&mut app);
    assert_eq!(ctrl(&mut app, 'p'), []);
    older(&mut app, Ok(mostly_bots(0, Some(801), &[700])));
    assert_eq!(on_top(&app, SMALL), 700);
}

/// A card with a message of yours, and a screenful of a bot's after it.
pub(crate) fn on_a_card() -> App {
    let mut app = card::ended_twice();
    for seq in 100..110 {
        let said = message(seq, "#80", "developer", "bot", "more");
        app.update(posted(seq, &said));
    }
    app
}

#[test]
fn on_a_card_its_text_counts_if_you_wrote_it() {
    let size = card::SMALL;
    let mut app = on_a_card();
    ctrl(&mut app, 'p');
    let yours = card::row_of(&app, size, "Dates as the shop writes them");
    assert!(yours.is_some_and(|row| row < 8), "{yours:?}");
    // The lead wrote what it asks for.
    let place = app.place_here().clone();
    ctrl(&mut app, 'p');
    assert_eq!(app.search, Some(Search::Yours(Sought::NoneHere)));
    assert_eq!(*app.place_here(), place);

    card::change(&mut app, |card| card.created_by = Actor::You);
    app.show_newest();
    ctrl(&mut app, 'p');
    assert!(!says_previous(&app), "the card's own row says it's above");
    ctrl(&mut app, 'p');
    let asks = card::row_of(&app, size, "Shops ask for their orders");
    assert!(asks.is_some_and(|row| row < 8), "{asks:?}");
    assert_eq!(app.search, None);
}

/// What was said before the oldest message here stands after the text, so
/// one of yours there is nearer.
#[test]
fn on_a_card_older_messages_come_before_its_text() {
    let mut app = card::ended_twice();
    card::change(&mut app, |card| card.created_by = Actor::You);
    let bots = |from: i64, until: i64| {
        let said = |seq| message(seq, "#80", "developer", "bot", &format!("message {seq}"));
        Page::new((from..=until).map(said).collect())
    };
    // Nothing of it is here yet.
    app.logs.remove("#80");
    app.update(Msg::History {
        channel: "#80".into(),
        page: bots(1000, 1200),
    });
    app.show_newest();
    ctrl(&mut app, 'p');
    let looks = Search::Yours(Sought::Looking { asked: 1 });
    assert_eq!(app.search, Some(looks));
    assert!(says_previous(&app));
    app.update(Msg::Older {
        channel: "#80".into(),
        answer: Ok(bots(998, 999)),
    });
    assert_eq!(app.search, None);
    let asks = card::row_of(&app, card::SMALL, "Shops ask for their orders");
    assert!(asks.is_some(), "the text, now that there's nothing between");
}

#[test]
fn nothing_happens_where_no_chat_shows_or_a_form_is_open() {
    let elsewhere: [Named<fn() -> App>; 5] = [
        ("the files", || {
            let mut app = of_bots(1000, &[990]);
            app.show(Screen::Knowledge, Focus::Within);
            app
        }),
        ("a chat that loads", || {
            let mut app = of_bots(1000, &[990]);
            app.open("shop");
            app
        }),
        (
            "a warning",
            crate::tui::dialog::tests::discarding_by_command,
        ),
        ("a form", crate::tui::dialog::form::tests::writing),
        ("an install", || {
            use crate::tui::install::tests::{preview, shown};
            let mut app = shown(preview(2));
            app.update(Msg::History {
                channel: "all".into(),
                page: mostly_bots(1000, None, &[990]),
            });
            app
        }),
    ];
    for (name, app) in elsewhere {
        for key in ['p', 'n'] {
            let mut app = app();
            card::resize(&mut app, SMALL);
            press(&mut app, KeyCode::F(12));
            let before = format!("{app:?}");
            assert_eq!(ctrl(&mut app, key), [], "{name}, ^{key}");
            assert_eq!(format!("{app:?}"), before, "{name}, ^{key}");
            assert!(!says_previous(&app), "{name}");
        }
    }
}

/// Its chat, scrolled up, isn't in view there, and the page has the same
/// rule over its prompt.
#[test]
fn a_projects_files_have_no_keys_or_words_of_its_chat() {
    for focus in [Focus::Within, Focus::Typing] {
        let mut app = crate::tui::project_files::tests::opened(60);
        card::resize(&mut app, SMALL);
        app.update(Msg::History {
            channel: "shop".into(),
            page: mostly_bots(60, None, &[20, 40]),
        });
        app.go_to_chat("shop", Focus::Typing);
        ctrl(&mut app, 'p');
        let shown = screen(&app, SMALL.0, SMALL.1);
        assert!(shown.contains(SAID) && shown.contains("↓ newer messages"));

        app.show(Screen::ProjectFiles, focus);
        let shown = screen(&app, SMALL.0, SMALL.1);
        assert!(shown.contains("websites.md"), "{shown}");
        assert!(!shown.contains(SAID) && !shown.contains("newer messages"));
        let before = format!("{app:?}");
        for key in ['p', 'n'] {
            assert_eq!(ctrl(&mut app, key), [], "{focus:?}, ^{key}");
            assert_eq!(format!("{app:?}"), before, "{focus:?}, ^{key}");
        }
    }
}

#[test]
fn its_said_only_where_it_helps() {
    let mut app = of_bots(60, &[59]);
    assert!(!says_previous(&app), "yours is on screen, and none above");
    let mut app2 = of_bots(60, &[20, 59]);
    assert!(!says_previous(&app2), "one of yours starts on screen");
    app2.scroll_chat(-1);
    assert!(says_previous(&app2), "scrolled up");
    ctrl(&mut app2, 'p');
    assert!(!says_previous(&app2), "it's the first");
    app.scroll_chat(-20);
    assert!(!says_previous(&app), "all of yours is below");
    assert!(says_previous(&of_bots(60, &[20])), "after a long answer");
    assert!(says_previous(&of_bots(600, &[])), "there may be one");
}

#[test]
fn it_isnt_said_while_text_is_selected() {
    let mut app = of_bots(60, &[10, 20]);
    ctrl(&mut app, 'p');
    let button = MouseButton::Left;
    screen(&app, SMALL.0, SMALL.1);
    app.mouse(at(MouseEventKind::Down(button), 6, 6));
    assert!(says_previous(&app), "it may be a click");
    app.mouse(at(MouseEventKind::Drag(button), 12, 8));
    assert!(!says_previous(&app));
    let shown = screen(&app, SMALL.0, SMALL.1);
    assert!(shown.contains("↓ newer messages"), "that one stays");
    app.mouse(at(MouseEventKind::Up(button), 12, 8));
    assert!(!says_previous(&app), "the text is lit until you go on");
    ctrl(&mut app, 'p');
    assert_eq!(on_top(&app, SMALL), 10);
}
