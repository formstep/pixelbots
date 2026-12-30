//! Scrolling a long chat: what's asked for, what's on screen while it
//! comes, and where each message ends up.

use super::*;
use crate::replies::tests::{piece, reply};
use crate::tui::activity::tests::called;
use crate::tui::app::Msg;
use crate::tui::app::tests::{delta, message, posted};
use crate::tui::keys::tests::{press, with_bots};
use crate::tui::mouse::tests::{at, click_on};
use crate::tui::view::tests::screen;
use crate::tui::wheel::Turn;
use ratatui::crossterm::event::{KeyCode, MouseEventKind};

type Size = (u16, u16);
pub const SIZES: [Size; 2] = [(80, 24), (108, 50)];

/// Message `seq` of `channel`: yours, a notice or a bot's.
pub fn said(channel: &str, seq: i64) -> MessageInfo {
    let text = format!("message {seq}");
    match seq {
        _ if seq % 7 == 0 => message(seq, channel, "forge", "forge", &text),
        _ if seq % 3 == 0 => message(seq, channel, "you", "you", &text),
        _ => message(seq, channel, "developer", "bot", &text),
    }
}

/// What forged answers for `channel`, which holds messages 1 to `newest`.
pub fn page(channel: &str, newest: i64, before: Option<i64>) -> Page {
    let until = before.map_or(newest, |before| before - 1);
    let from = (until - i64::from(Page::ASK) + 1).max(1);
    Page::new((from..=until).map(|seq| said(channel, seq)).collect())
}

/// The factory's chat, holding `newest` messages, as it opens in a terminal of `size`.
pub fn opened(newest: i64, size: Size) -> App {
    opened_in("all", newest, size)
}

/// The same of the chat `channel`.
pub fn opened_in(channel: &str, newest: i64, size: Size) -> App {
    let mut app = with_bots();
    let (width, height) = size;
    app.update(Msg::Resized { width, height });
    app.open(channel);
    app.update(Msg::History {
        channel: channel.into(),
        page: page(channel, newest, None),
    });
    app
}

/// The newest page of the factory's chat comes.
fn read(app: &mut App, newest: i64) {
    app.update(Msg::History {
        channel: "all".into(),
        page: page("all", newest, None),
    });
}

pub fn older(app: &mut App, answer: Result<Page, String>) {
    older_in(app, "all", answer);
}

/// Older messages of the chat `channel` come, or why they don't.
pub fn older_in(app: &mut App, channel: &str, answer: Result<Page, String>) {
    app.update(Msg::Older {
        channel: channel.into(),
        answer,
    });
}

/// Nothing was said in `channel`, and that's known.
pub fn none_said(app: &mut App, channel: &str) {
    app.update(Msg::History {
        channel: channel.into(),
        page: Page::new(Vec::new()),
    });
}

/// What was said in `channel` can't be read, as `why` says.
pub fn unread(app: &mut App, channel: &str, why: &str) {
    app.update(Msg::HistoryUnread {
        channel: channel.into(),
        why: why.into(),
    });
}

fn asks(before: i64) -> Vec<Effect> {
    vec![Effect::Request(Request::LoadOlder {
        channel: "all".into(),
        before,
    })]
}

/// Scrolls up until older messages are asked for, and to the very first
/// row, wherever that page ended.
pub fn to_the_top(app: &mut App) -> Vec<Effect> {
    for _ in 0..500 {
        let asked = press(app, KeyCode::PageUp);
        if !asked.is_empty() {
            assert_eq!(press(app, KeyCode::PageUp), [], "one is on its way");
            return asked;
        }
    }
    panic!("nothing was asked for");
}

fn rows(app: &App, size: Size) -> Vec<String> {
    let text = screen(app, size.0, size.1);
    text.lines().map(String::from).collect()
}

/// The row that ends in `words`.
fn row_of(rows: &[String], words: &str) -> usize {
    let found = rows.iter().position(|row| row.ends_with(words));
    found.unwrap_or_else(|| panic!("no {words:?} in:\n{}", rows.join("\n")))
}

/// Asserts that the rows from the one that ends in `words` on are where
/// they were in `before`, all the way down.
fn assert_unmoved(app: &App, size: Size, before: &[String], words: &str, what: &str) {
    let from = row_of(before, words);
    let now = rows(app, size);
    assert_eq!(
        now[from..],
        before[from..],
        "{what}, {size:?}: {words:?} and what's below it moved"
    );
}

fn seqs(app: &App) -> Vec<i64> {
    app.entries().iter().filter_map(|e| e.seq).collect()
}

/// Forge's line that a card is done stands only under a message of Forge's.
#[test]
fn only_forge_has_news_of_a_cards_work() {
    let news = CardNews::CameIn(forge_proto::CameIn {
        onto: "main".into(),
        merge: None,
        checks: Vec::new(),
        folder: "/code/shop".into(),
        files: forge_proto::YourFiles::Along,
    });
    for (who, kind, has) in [
        ("forge", "forge", true),
        ("developer", "bot", false),
        ("you", "you", false),
    ] {
        let mut said = message(1, "#80", who, kind, "It's in.");
        said.news = Some(news.clone());
        assert_eq!(Entry::from(said).news.is_some(), has, "{who}");
    }
}

#[test]
fn scrolling_up_by_key_or_by_wheel_loads_every_page_to_the_first_message() {
    let key = |app: &mut App| press(app, KeyCode::PageUp);
    let wheel = |app: &mut App| {
        let notch = at(MouseEventKind::ScrollUp, 60, 10);
        app.wheel(Turn::of(notch).expect("a notch"))
    };
    let ways: [fn(&mut App) -> Vec<Effect>; 2] = [key, wheel];
    for size in SIZES {
        for up in ways {
            let mut app = opened(450, size);
            assert_eq!(app.entries().len(), 200);
            let mut asked = Vec::new();
            for _ in 0..1000 {
                for effect in up(&mut app) {
                    let Effect::Request(Request::LoadOlder { channel, before }) = effect else {
                        panic!("{effect:?}");
                    };
                    assert_eq!(channel, "all");
                    asked.push(before);
                    older(&mut app, Ok(page("all", 450, Some(before))));
                }
            }
            assert_eq!(asked, [251, 51], "{size:?}");
            assert_eq!(seqs(&app), (1..=450).collect::<Vec<_>>());
            let text = rows(&app, size);
            row_of(&text, "message 1");
            assert!(!text.join("\n").contains("older messages"), "{text:?}");
        }
    }
}

#[test]
fn what_you_read_stays_where_it_is_when_older_messages_come() {
    for size in SIZES {
        let mut app = opened(450, size);
        app.switch_details();
        // Calls before and after the oldest loaded message, in its run.
        app.update(Msg::Activity(vec![
            called(1, 249, "run-1", "run_command", "cargo build"),
            called(2, 251, "run-1", "run_command", "cargo test"),
        ]));
        assert_eq!(to_the_top(&mut app), asks(251));
        let before = rows(&app, size);

        older(&mut app, Ok(page("all", 450, Some(251))));
        assert_unmoved(&app, size, &before, "message 251", "older messages came");
        assert!(
            rows(&app, size).join("\n").contains("message 250"),
            "they're above it"
        );
    }
}

#[test]
fn what_you_read_stays_where_it_is_while_a_bot_writes() {
    for size in SIZES {
        let mut app = opened(450, size);
        assert_eq!(to_the_top(&mut app), asks(251));
        let before = rows(&app, size);
        app.update(delta("On it.\n\nLooking"));
        assert_unmoved(&app, size, &before, "message 251", "a reply started");
        app.update(delta("\nat\nthe\ntests"));
        older(&mut app, Ok(page("all", 450, Some(251))));
        assert_unmoved(&app, size, &before, "message 251", "older ones came");
        app.update(posted(451, &said("all", 451)));
        assert_unmoved(&app, size, &before, "message 251", "a message came");
    }
}

/// Reading a long reply as it's written: it's the same one once it's
/// stored, also after another message got in above it.
#[test]
fn a_reply_you_read_stays_where_it_is_when_it_is_stored() {
    for size in SIZES {
        let mut app = opened(450, size);
        let text: Vec<String> = (0..80).map(|n| format!("line {n}")).collect();
        let text = text.join("\n");
        app.update(Msg::Delta(piece("r9", 0, &text)));
        press(&mut app, KeyCode::PageUp);
        let before = rows(&app, size);
        let shown = before.iter().find(|row| row.contains("│ line ")).unwrap();
        let first = shown.split("│ ").last().unwrap().to_string();
        app.update(posted(451, &said("all", 451)));
        let stored = MessageInfo {
            seq: 452,
            ..reply("r9", Some(0), &text)
        };
        app.update(posted(452, &stored));
        let now = rows(&app, size);
        assert_eq!(row_of(&now, &first), row_of(&before, &first), "{size:?}");
    }
}

#[test]
fn the_first_row_says_there_are_older_messages_until_the_chats_start() {
    for size in SIZES {
        let mut app = opened(450, size);
        app.place = Place::At {
            spot: None,
            lines: 0,
        };
        let text = rows(&app, size);
        let (row, first) = (
            row_of(&text, "⋯ older messages · pgup"),
            row_of(&text, "message 251"),
        );
        // A blank row, then the message's head and its words.
        assert_eq!(first - row, 3, "{}", text.join("\n"));
        press(&mut app, KeyCode::PageUp);
        row_of(&rows(&app, size), "⋯ loading older messages…");

        for whole in [1, 199, 200] {
            let mut app = opened(whole, size);
            for _ in 0..200 {
                assert_eq!(press(&mut app, KeyCode::PageUp), [], "{whole}");
            }
            let text = rows(&app, size);
            assert!(!text.join("\n").contains("older messages"), "{whole}");
            row_of(&text, "message 1");
        }
    }
}

#[test]
fn one_page_is_asked_for_at_a_time_and_shows_only_in_its_chat() {
    for size in SIZES {
        let mut app = opened(450, size);
        assert_eq!(to_the_top(&mut app), asks(251));
        for _ in 0..5 {
            assert_eq!(press(&mut app, KeyCode::PageUp), [], "one is on its way");
        }
        app.open("shop");
        app.update(Msg::History {
            channel: "shop".into(),
            page: Page::new(vec![message(900, "shop", "you", "you", "hello")]),
        });
        let before = rows(&app, size);
        older(&mut app, Ok(page("all", 450, Some(251))));
        assert_eq!(rows(&app, size), before, "{size:?}");
        assert_eq!(seqs(&app), [900]);

        let asked = app.open("all");
        let said = |e: &Effect| matches!(e, Effect::Request(Request::LoadHistory(_)));
        assert!(!asked.iter().any(said), "what came is kept there");
        assert_eq!(seqs(&app), (51..=450).collect::<Vec<_>>());
        assert_eq!(to_the_top(&mut app), asks(51));
    }
}

#[test]
fn a_load_that_fails_says_why_and_scrolling_up_again_tries_again() {
    for size in SIZES {
        let mut app = opened(450, size);
        to_the_top(&mut app);
        let before = rows(&app, size);
        older(&mut app, Err("forged closed the connection.".into()));
        assert_unmoved(&app, size, &before, "message 251", "it failed");
        let text = crate::tui::view::tests::flat(&screen(&app, size.0, size.1));
        let why = "⋯ older messages didn't load: forged closed the connection · pgup tries again";
        assert!(text.contains(why), "{text}");

        assert_eq!(press(&mut app, KeyCode::PageDown), [], "not going down");
        assert_eq!(to_the_top(&mut app), asks(251));
        assert_eq!(rows(&app, size), before, "loading, as at first");
        older(&mut app, Ok(page("all", 450, Some(251))));
        assert_unmoved(&app, size, &before, "message 251", "it loaded");
        assert_eq!(seqs(&app), (51..=450).collect::<Vec<_>>());
    }
}

/// A reason too long for the room held for it is read before it's tried
/// again.
#[test]
fn a_long_reason_is_scrolled_into_view_before_it_tries_again() {
    for size in SIZES {
        let mut app = opened(450, size);
        to_the_top(&mut app);
        let before = rows(&app, size);
        older(&mut app, Err("the disk is full ".repeat(20)));
        assert_unmoved(&app, size, &before, "message 251", "it failed");
        assert!(!rows(&app, size).join("\n").contains("didn't load"));
        assert_eq!(press(&mut app, KeyCode::PageUp), [], "it's read first");
        let whole = rows(&app, size);
        assert!(whole.join("\n").contains("⋯ older messages didn't load"));
        assert_eq!(press(&mut app, KeyCode::PageUp), asks(251));
        assert_unmoved(&app, size, &whole, "message 251", "it tries again");
    }
}

/// A chat of 201: the one older message takes fewer rows than what was
/// said of it, and the blank rows left go as they scroll out.
#[test]
fn fewer_rows_than_were_held_leave_blank_ones_until_they_scroll_out() {
    for size in SIZES {
        let mut app = opened(201, size);
        assert_eq!(to_the_top(&mut app), asks(2));
        let before = rows(&app, size);
        older(&mut app, Ok(page("all", 201, Some(2))));
        assert_unmoved(&app, size, &before, "message 2", "the first came");
        let came = rows(&app, size);
        assert_eq!(press(&mut app, KeyCode::PageUp), []);
        assert_eq!(rows(&app, size), came, "there's nothing above");
        press(&mut app, KeyCode::PageDown);
        press(&mut app, KeyCode::PageUp);
        let top = row_of(&rows(&app, size), "message 1");
        assert!(top < row_of(&came, "message 1"), "the blank rows went");

        let mut app = opened(201, size);
        to_the_top(&mut app);
        older(&mut app, Ok(page("all", 201, Some(2))));
        let wider = (size.0 + 1, size.1);
        app.update(Msg::Resized {
            width: wider.0,
            height: wider.1,
        });
        assert_eq!(row_of(&rows(&app, wider), "message 1"), top, "a resize");
    }
}

#[test]
fn no_message_shows_twice_or_out_of_order_whatever_comes_meanwhile() {
    for size in SIZES {
        let mut app = opened(450, size);
        app.note("a line of the TUI's own");
        to_the_top(&mut app);
        app.update(delta("On it"));
        app.update(posted(451, &said("all", 451)));
        // Two stored in the same millisecond, one on each side of the cut.
        let mut came = page("all", 450, Some(251));
        came.messages.last_mut().unwrap().ts_ms = 251;
        came.messages.push(said("all", 251));
        older(&mut app, Ok(came));
        app.update(posted(452, &said("all", 452)));
        app.update(posted(452, &said("all", 452)));
        assert_eq!(seqs(&app), (51..=452).collect::<Vec<_>>());
        let own = app.entries().iter().position(|e| e.seq.is_none());
        assert_eq!(own, Some(400), "where it was written, after 450");
    }
}

#[test]
fn a_line_written_before_the_messages_load_stands_after_those_from_before_it() {
    let mut app = with_bots();
    app.now_ms = 1_000;
    app.note("a line of the TUI's own");
    read(&mut app, 450);
    let own = app.entries().iter().position(|e| e.seq.is_none());
    assert_eq!(own, Some(200), "the page's messages are all older");
}

/// `shop`'s chat or a card of it, open.
fn in_place(place: &str) -> App {
    let mut app = crate::tui::project::tests::forty();
    match forge::text::card_of(place) {
        Some(card) => app.open_card(card),
        None => app.go_to_chat(place, crate::tui::app::Focus::Typing),
    };
    app
}

/// In a project's chat and on a card of it.
#[test]
fn whats_said_is_loading_then_there_or_why_it_isnt() {
    use crate::tui::theme::Theme;
    use crate::tui::view::tests::buffer;
    let why = "the database is busy with another write that holds all of the messages.";
    for (place, other) in [("shop", "#83"), ("#83", "shop")] {
        let mut app = in_place(place);
        let right = |app: &App| rows(app, (80, 24));
        let has = |app: &App, says: &str| right(app).iter().any(|row| row == says);
        let loading = "       loading…";
        assert!(has(&app, loading), "{place}: {:#?}", right(&app));
        unread(&mut app, other, "elsewhere");
        assert!(has(&app, loading), "{place}: only {other} failed");

        unread(&mut app, place, why);
        let shown = right(&app);
        let at = shown
            .iter()
            .position(|row| row.starts_with("       × what was"));
        let at = at.unwrap_or_else(|| panic!("{place}: {shown:#?}"));
        assert_eq!(
            shown[at..at + 2],
            [
                "       × what was said didn't load: the database is busy with another write",
                "         that holds all of the messages",
            ],
            "{place}: whole, under its first word"
        );
        assert!(!has(&app, loading), "{place}");
        assert!(!shown.concat().contains("forge: "), "{place}: {shown:#?}");
        let t = Theme::color();
        let drawn = buffer(&app, &t, 80, 24);
        let mark = drawn.content().iter().find(|cell| cell.symbol() == "×");
        assert_eq!(mark.map(|cell| Some(cell.fg)), Some(t.bad.fg), "{place}");

        none_said(&mut app, place);
        assert!(!right(&app).concat().contains("didn't load"), "{place}");
        assert!(!has(&app, loading), "{place}");
        if place == "shop" {
            let shown = right(&app);
            let page = shown[2..].iter().take_while(|row| !row.starts_with('─'));
            let page: String = page.map(String::as_str).collect();
            assert_eq!(page.trim(), "Nothing here yet.");
        }
    }
}

/// What came by itself stands under a first load that failed; read again,
/// it's said where messages are missing.
#[test]
fn why_nothing_loaded_stands_where_it_is_missing() {
    use crate::tui::board::tests::written_on;
    let order = |app: &App, words: &[&str]| {
        let shown = rows(app, (80, 24));
        let at = |words: &&str| {
            let found = shown.iter().position(|row| row.contains(*words));
            found.unwrap_or_else(|| panic!("no {words:?} in:\n{}", shown.join("\n")))
        };
        assert!(words.iter().map(at).is_sorted(), "{}", shown.join("\n"));
    };
    let mut app = in_place("shop");
    app.update(posted(5, &said("shop", 5)));
    unread(&mut app, "shop", "it's busy");
    order(&app, &["didn't load: it's busy", "message 5"]);
    // Asked for again, it says the last reason, once.
    unread(&mut app, "shop", "it's locked");
    assert!(!screen(&app, 80, 24).contains("busy"));

    for place in ["shop", "#83"] {
        let mut app = in_place(place);
        match place {
            "#83" => written_on(&mut app, 83, &[("qa", "bot", "message 1")]),
            _ => {
                app.update(Msg::History {
                    channel: place.into(),
                    page: page(place, 1, None),
                });
            }
        }
        unread(&mut app, place, "it's busy");
        app.update(posted(8, &said(place, 8)));
        order(&app, &["message 1", "didn't load: it's busy", "message 8"]);
        app.update(Msg::History {
            channel: place.into(),
            page: page(place, 8, None),
        });
        assert!(!screen(&app, 80, 24).contains("didn't load"), "{place}");
        order(&app, &["message 5", "message 8"]);
    }
}

#[test]
fn a_place_whose_message_is_gone_is_the_newest() {
    for size in SIZES {
        let mut app = opened(450, size);
        let newest = rows(&app, size);
        press(&mut app, KeyCode::PageUp);
        assert_ne!(rows(&app, size), newest);
        // A reply that was being written and never got stored.
        app.place = Place::At {
            spot: Some(Spot::Message(9999)),
            lines: 0,
        };
        assert_eq!(rows(&app, size), newest, "{size:?}");
    }
}

#[test]
fn reading_again_after_a_reconnect_knows_the_chats_start_was_reached() {
    let mut app = opened(450, SIZES[0]);
    for before in [251, 51] {
        assert_eq!(to_the_top(&mut app), asks(before));
        older(&mut app, Ok(page("all", 450, Some(before))));
    }
    assert_eq!(*app.older(), Older::None);
    // The newest page alone has messages before it.
    read(&mut app, 450);
    assert_eq!(*app.older(), Older::None);
}

#[test]
fn reading_again_after_a_reconnect_keeps_your_place_and_the_order() {
    for size in SIZES {
        let mut app = opened(450, size);
        to_the_top(&mut app);
        older(&mut app, Ok(page("all", 450, Some(251))));
        press(&mut app, KeyCode::PageUp);
        let before = rows(&app, size);
        let body = 2..before.len() - 1;

        app.update(Msg::Disconnected);
        let effects = app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        });
        let again = Effect::Request(Request::LoadHistory("all".into()));
        assert!(effects.contains(&again));
        // 250 were posted meanwhile: the newest page comes before the
        // events that bring the ones between.
        read(&mut app, 700);
        for seq in 451..=700 {
            app.update(posted(seq, &said("all", seq)));
        }
        assert_eq!(rows(&app, size)[body.clone()], before[body], "{size:?}");
        assert_eq!(seqs(&app), (51..=700).collect::<Vec<_>>());
        assert_eq!(to_the_top(&mut app), asks(51), "and it goes on from there");
    }
}

/// Scrolled up between messages of yours, in the lead's chat, a project's and
/// a card's: the same words, whether or not you've written something.
#[test]
fn the_rule_under_a_chat_has_one_hint_whatever_is_typed() {
    use crate::tui::app::Focus;
    use crate::tui::keys::tests::type_text;
    type Chat = (&'static str, fn() -> App);
    let size = SIZES[0];
    let chats: [Chat; 3] = [
        ("the lead's", || opened(60, SIZES[0])),
        ("a project's", || opened_in("shop", 60, SIZES[0])),
        ("a card's", crate::tui::yours::tests::on_a_card),
    ];
    for (chat, app) in chats {
        let mut app = app();
        let (width, height) = size;
        app.update(Msg::Resized { width, height });
        app.put_keys(Focus::Typing);
        app.scroll_chat(-3);
        for typed in ["", "hi"] {
            type_text(&mut app, typed);
            let shown = rows(&app, size);
            let rule = shown.iter().find(|row| row.contains("↓ newer"));
            let rule = rule.unwrap_or_else(|| panic!("{chat}: {shown:#?}"));
            let hints: Vec<&str> = rule
                .split('─')
                .map(str::trim)
                .filter(|words| words.contains(['↑', '↓']))
                .collect();
            assert_eq!(hints, ["↓ newer messages pgdn"], "{chat}, {typed:?}");
        }
    }
}

/// Scrolled up, the chat says there's more below; `end` or a click on that
/// goes there, and `end` is the text's own once you've written some.
#[test]
fn from_above_the_newest_message_end_or_a_click_goes_to_it() {
    let cue = "↓ newer messages";
    for size in [(120, 40), (80, 24), (60, 20)] {
        let mut app = opened(60, size);
        assert!(!screen(&app, size.0, size.1).contains(cue));
        app.scroll_chat(-10);
        let up = app.place.clone();
        assert!(screen(&app, size.0, size.1).contains(cue));
        press(&mut app, KeyCode::End);
        assert_eq!(app.place, Place::Newest);

        app.place = up.clone();
        click_on(&mut app, cue);
        assert_eq!(app.place, Place::Newest);

        app.place = up.clone();
        app.composer = "hi".into();
        press(&mut app, KeyCode::End);
        assert_eq!(app.place, up, "it's the end of what you wrote");
        click_on(&mut app, cue);
        assert_eq!(app.place, Place::Newest, "a click goes there all the same");
    }
}
