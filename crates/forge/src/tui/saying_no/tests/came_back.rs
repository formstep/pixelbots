//! A no that's yours again: forged refused it, or the connection ended before
//! its answer, so that it may have arrived.

use super::*;
use crate::tui::composer::Posted;
use crate::tui::messages::Place as Scrolled;
use crate::tui::new_factory::tests::in_shop as no_factory_in_shop;
use crate::tui::page_prompt::tests::started;

/// It changed as your no was on its way, and another ask is lit by then.
#[test]
fn refused_as_the_card_is_asked_about_anew_the_words_are_for_that() {
    let mut app = written(two_waiting(), "the header");
    let sent = press(&mut app, KeyCode::Enter);
    let anew = vec![ask(7, "#80", "ls", &["ls"]), done_ask(32)];
    show(&mut app, anew);
    app.pick_item(Item::Ask(7));
    refused(&mut app, sent, "#80 has changed since you were asked");
    assert_eq!(app.waiting_selected(), Some(Item::Ask(32)));
    assert_eq!(app.no_to().map(|to| to.id), Some(32));
    assert_eq!(app.composer.text(), "the header");
    assert_shows(&app, "× #80 has changed since you were asked");
    settle(&mut app);
    let sent = press(&mut app, KeyCode::Enter);
    assert!(no_with(&sent, 32, "the header"), "{sent:?}");
}

/// Refused with no key pressed since: you're back where you wrote it.
#[test]
fn words_forged_refuses_are_in_the_prompt_again() {
    for (at, there, id) in PLACES {
        let mut app = written(there(), WHY);
        let sent = press(&mut app, KeyCode::Enter);
        refused(&mut app, sent, "forged is busy.");
        assert_eq!(app.composer.text(), WHY, "{at}");
        assert_eq!(app.no_to().map(|to| to.id), Some(id), "{at}");
        assert_shows(&app, "× forged is busy ");
        settle(&mut app);
        let sent = press(&mut app, KeyCode::Enter);
        assert!(no_with(&sent, id, WHY), "{at}: {sent:?}");
    }
}

/// You went on meanwhile: what you write now stays, and you're told where
/// the words are.
#[test]
fn refused_after_you_went_on_the_words_wait_with_the_ask() {
    for (there, id, whose) in [
        (on_a_card as fn() -> App, 7, "no to developer"),
        (done::asked, 31, "\"not yet\" on #80"),
    ] {
        let mut app = written(there(), WHY);
        let sent = press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "also");
        refused(&mut app, sent, "forged is busy.");
        assert_eq!((app.no_to(), app.composer.text()), (None, "also"));
        assert_shows(&app, &format!("× your {whose} wasn't sent: forged is busy"));
        let line = said_in(&app, "#80");
        let its = if id == 7 { "its ask" } else { "the ask" };
        let there = format!("Your words are there when you press n on {its}.");
        let says = format!("Your {whose} wasn't sent: forged is busy. {there}");
        assert_eq!(line, says);
        app.open_waiting();
        settle(&mut app);
        assert_eq!(written(app, "").composer.text(), WHY);
    }
}

/// A click or a paste is going on too.
#[test]
fn refused_after_a_click_or_a_paste_the_keys_stay_where_they_are() {
    let went_on: [Done; 2] = [
        ("a click", |app| {
            drop(click_on(app, "what it asks for is above"));
        }),
        ("a paste", |app| drop(app.paste("x"))),
    ];
    for (how, go_on) in went_on {
        let mut app = written(on_a_card(), WHY);
        let sent = press(&mut app, KeyCode::Enter);
        go_on(&mut app);
        refused(&mut app, sent, "forged is busy");
        assert_eq!(app.no_to(), None, "{how}");
        assert!(said_in(&app, "#80").contains("Your words are there"));
    }
}

/// Another terminal or the phone was first.
#[test]
fn refused_as_its_ask_is_gone_the_words_stand_where_it_stood() {
    for (at, there, _) in PLACES {
        let mut app = written(there(), WHY);
        let sent = press(&mut app, KeyCode::Enter);
        app.update(Msg::Asks(Vec::new()));
        refused(&mut app, sent, "it was answered already");
        assert_eq!((app.no_to(), app.composer.text()), (None, ""), "{at}");
        let place = if at.ends_with("chat") { "shop" } else { "#80" };
        let line = said_in(&app, place);
        assert!(line.contains("is gone. You wrote: use the test"), "{line}");
    }
}

/// The place comes first, so a narrow window cuts the reason.
#[test]
fn refused_as_its_ask_is_gone_the_rule_says_where_the_words_are() {
    for (there, at, why) in ON_WAITING {
        let says = format!("× not sent, your words are {at}: {why}");
        for start in [there(), with_a_draft(there())] {
            let mut app = written(start, WHY);
            let sent = press(&mut app, KeyCode::Enter);
            app.update(Msg::Asks(Vec::new()));
            refused(&mut app, sent, "it was answered already");
            assert_rule(&app, &says);
        }
        // Every page without messages says it.
        let mut app = written(there(), WHY);
        let sent = press(&mut app, KeyCode::Enter);
        app.go_to_bot("developer", View::Work);
        app.update(Msg::Asks(Vec::new()));
        refused(&mut app, sent, "it was answered already");
        assert_shows(&app, &says);
    }
    let mut app = written(on_a_card(), WHY);
    let sent = press(&mut app, KeyCode::Enter);
    app.update(Msg::Asks(Vec::new()));
    refused(&mut app, sent, "it was answered already");
    assert_shows(&app, "× your no to developer wasn't sent: its ask is gone");
}

/// A chat or a card is on screen, and not the one with the line.
#[test]
fn refused_in_another_chat_or_card_the_rule_says_where_the_words_are() {
    let places: [Done; 2] = [
        ("the factory's chat", |app| {
            app.go_to_chat(LEAD_CHAT, Focus::Typing);
        }),
        ("another card", |app| drop(app.show_card("shop", 83))),
    ];
    for (place, go) in places {
        for (there, at, why) in ON_WAITING {
            let mut app = written(there(), WHY);
            let sent = press(&mut app, KeyCode::Enter);
            go(&mut app);
            app.update(Msg::Asks(Vec::new()));
            refused(&mut app, sent, "it was answered already");
            assert!(app.shows_a_place(), "{place}");
            assert_shows(&app, &format!("× not sent, your words are {at}: {why}"));
        }
    }
}

/// What a no to ask `id` is called after `your`, and that ask.
fn called(id: u64) -> (&'static str, &'static str) {
    if id == 7 {
        ("no to developer", "its ask")
    } else {
        ("\"not yet\" on #80", "the ask")
    }
}

/// Where the ask of `at`, one of [`PLACES`], stands.
fn place_of(at: &str) -> &'static str {
    if at == "a permission in a chat" {
        "shop"
    } else {
        "#80"
    }
}

/// Nothing says it wasn't sent: forged may have taken it.
#[test]
fn cut_off_before_the_answer_it_may_have_arrived() {
    for (at, there, id) in PLACES {
        let ((whose, its), place) = (called(id), place_of(at));
        let says = "may not have arrived: forged closed the connection";
        let asked: Vec<ApprovalInfo> = there().asks.iter().cloned().collect();
        let cut = || {
            let app = cut_off(there());
            assert_shows(&app, &format!("! your {whose} {says}"));
            assert_eq!(app.no_to(), None, "{at}: until the asks are listed");
            app
        };

        // It still asks, and you've done nothing since.
        let mut app = cut();
        show(&mut app, asked.clone());
        assert_eq!(app.composer.text(), WHY, "{at}");
        assert_shows(&app, "! may not have arrived: forged closed");
        let sent = press(&mut app, KeyCode::Enter);
        assert!(no_with(&sent, id, WHY), "{at}: {sent:?}");

        // The same, and you went on.
        let mut app = cut();
        press(&mut app, KeyCode::PageUp);
        show(&mut app, asked);
        assert_eq!(app.no_to(), None, "{at}");
        let there = format!("Your words are there when you press n on {its}.");
        let line = format!("Your {whose} {says}. {there}");
        assert_eq!(said_in(&app, place), line, "{at}");
        settle(&mut app);
        assert_eq!(written(app, "").composer.text(), WHY, "{at}");

        // It's gone.
        let mut app = cut();
        app.update(Msg::Asks(Vec::new()));
        let line = format!("Forge doesn't know whether your {whose} arrived: {its} is gone.");
        let line = format!("{line} You wrote: {WHY}");
        assert_eq!(said_in(&app, place), line, "{at}");
        let rule = if app.shows(place) {
            format!("! your {whose} may have arrived: {its} is gone")
        } else {
            format!("! may have arrived, your words are on #80: {its} is gone")
        };
        assert_shows(&app, &rule);
        assert!(!shown(&app).contains("wasn't sent"), "{at}");
        let lines = app.logs[place].entries.len();
        app.update(Msg::Asks(Vec::new()));
        assert_eq!(app.logs[place].entries.len(), lines, "{at}: once");
    }
}

/// The "not yet" may have arrived, and be why it's asked anew: the same words
/// under the new ask would be sent twice.
#[test]
fn cut_off_and_asked_about_anew_the_words_arent_for_the_new_ask() {
    let doubt = "Forge doesn't know whether your \"not yet\" on #80 arrived";
    for (there, rule) in [
        (
            done::asked as fn() -> App,
            "! your \"not yet\" on #80 may have arrived: there's a new ask",
        ),
        (
            done::waiting,
            "! may have arrived, your words are on #80: there's a new ask",
        ),
    ] {
        let mut app = cut_off(there());
        show(&mut app, vec![done_ask(32)]);
        assert_eq!((app.no_to(), app.composer.text()), (None, ""));
        assert_shows(&app, rule);
        let line = format!("{doubt}: there's a new ask. You wrote: {WHY}");
        assert_eq!(said_in(&app, "#80"), line);
        let mut app = written(app, "");
        assert_eq!(app.composer.text(), "", "nor at the next n");
        press(&mut app, KeyCode::Esc);
        app.update(Msg::Asks(Vec::new()));
        assert_eq!(said_in(&app, "#80"), line, "it says nothing else later");
    }
}

/// forged answers and lists no asks, whether it said so before the no was
/// known to be cut off or after: `/quit` is next, and drops what isn't said.
fn unlisted(there: fn() -> App, id: u64, place: &str, hears: fn() -> Msg) {
    let (whose, _) = called(id);
    let why = "forged closed the connection";
    let line = format!("Forge doesn't know whether your {whose} arrived: {why}.");
    let line = format!("{line} You wrote: {WHY}");
    for cut_first in [true, false] {
        let (mut app, cut) = unanswered(there());
        let msgs = if cut_first {
            [cut, hears()]
        } else {
            [hears(), cut]
        };
        app.update(Msg::Disconnected);
        for msg in msgs {
            app.update(msg);
        }
        assert_eq!(said_in(&app, place), line, "cut first: {cut_first}");
        let rule = if app.shows(place) {
            format!("! your {whose} may not have arrived: {why}")
        } else {
            // The window cuts the reason, and never where they are.
            "! may not have arrived, your words are on #80: forged closed".into()
        };
        assert_shows(&app, &rule);
        let lines = app.logs[place].entries.len();
        app.update(hears());
        app.update(Msg::Asks(Vec::new()));
        assert_eq!(app.logs[place].entries.len(), lines, "once");
    }
}

#[test]
fn cut_off_by_another_version_the_words_stand_where_the_ask_did() {
    for (at, there, id) in PLACES {
        unlisted(there, id, place_of(at), || Msg::AnotherVersion);
    }
}

#[test]
fn cut_off_by_a_forged_that_refuses_the_factory_the_words_stand_where_the_ask_did() {
    for (at, there, id) in PLACES {
        unlisted(there, id, place_of(at), || {
            Msg::Refused("no factory `acme`".into())
        });
    }
}

/// While it only reconnects, a list may still come.
#[test]
fn cut_off_by_a_forged_that_starts_again_the_words_wait_for_the_asks() {
    let mut app = cut_off(on_a_card());
    let before = app.logs.get("#80").map_or(0, |log| log.entries.len());
    app.update(Msg::Disconnected);
    app.update(Msg::Disconnected);
    let after = app.logs.get("#80").map_or(0, |log| log.entries.len());
    assert_eq!(after, before);
    show(&mut app, vec![asks_in("#80")]);
    assert_eq!(app.composer.text(), WHY);
}

/// No card or project can be opened then, so the words are in the one chat
/// there is, at its end, and the first prompt there is says so.
#[test]
fn cut_off_with_no_factory_the_words_are_in_the_factorys_chat() {
    let none = || Msg::NoFactory(no_factory_in_shop());
    let connected = || Msg::Connected {
        daemon: "1".into(),
        factory: "acme".into(),
    };
    for (at, there, id) in PLACES {
        let (whose, _) = called(id);
        for cut_first in [true, false] {
            let mut app = there();
            let up = Scrolled::At {
                spot: None,
                lines: 0,
            };
            app.places.insert(LEAD_CHAT.into(), up);
            let (mut app, cut) = unanswered(app);
            let msgs = if cut_first {
                [cut, none()]
            } else {
                [none(), cut]
            };
            for msg in msgs {
                app.update(msg);
            }
            let line = said_in(&app, LEAD_CHAT);
            let doubt = format!("Forge doesn't know whether your {whose} arrived: ");
            assert!(line.starts_with(&doubt), "{at}: {line}");
            assert!(line.ends_with(&format!("You wrote: {WHY}")), "{line}");

            app.update(connected());
            assert_shows(
                &app,
                "! may not have arrived, your words are in the factory's chat",
            );
            app.go_to_chat(LEAD_CHAT, Focus::Typing);
            app.update(Msg::Tick);
            assert_eq!(app.page_said(), None, "{at}: the line is in view");
            assert_eq!(app.place, Scrolled::Newest, "{at}");
            assert_shows(&app, "You wrote: use the test keys");
        }
    }
}

/// Settings has no prompt until there's a factory: it isn't said to nobody.
#[test]
fn cut_off_with_no_factory_its_said_wherever_you_are_once_there_is_one() {
    let mut app = cut_off(on_waiting());
    app.update(Msg::NoFactory(no_factory_in_shop()));
    app.go_to_view(&Place::Factory, Some(View::Settings), Focus::Within);
    app.update(Msg::Tick);
    assert_eq!(app.page_said(), None);
    app.update(Msg::Connected {
        daemon: "1".into(),
        factory: "acme".into(),
    });
    assert_eq!(app.screen, Screen::Settings);
    assert_shows(&app, "your words are in the factory's chat");
}

/// Waiting after a no to ask 7, on #80, was cut off, with the word `one` left
/// for ask 8 in `place`.
fn cut_off_beside_words_left_in(place: &str) -> App {
    let mut app = on_a_card();
    show(&mut app, vec![asks_in("#80"), ask(8, place, "ls", &["ls"])]);
    app.open_waiting();
    light(&mut app, 8);
    let mut app = written(app, "one");
    press(&mut app, KeyCode::Esc);
    light(&mut app, 7);
    cut_off(app)
}

const MAY_HAVE_ARRIVED: &str = "! may have arrived, your words are on #80: its ask is gone";

/// One list says that both asks are gone: the no that may have reached a bot
/// is told of first, and where the other's words are after it.
#[test]
fn where_the_words_of_two_asks_went_is_said_one_after_the_other() {
    let mut app = cut_off_beside_words_left_in("shop");
    app.update(Msg::Asks(Vec::new()));
    assert_rule(&app, MAY_HAVE_ARRIVED);
    app.update(Msg::Tick);
    assert_rule(&app, MAY_HAVE_ARRIVED);
    app.go_to_view(&Place::Factory, Some(View::Knowledge), Focus::Within);
    app.update(Msg::Tick);
    assert_shows(&app, "your words are in shop's chat");

    // Your next letter would wipe it: it waits until you've written.
    let mut app = cut_off_beside_words_left_in("shop");
    app.update(Msg::Asks(Vec::new()));
    press(&mut app, KeyCode::Tab);
    assert!(!shown(&app).contains("your words"), "{}", shown(&app));
    type_text(&mut app, "x");
    assert!(!shown(&app).contains("your words"), "{}", shown(&app));
    press(&mut app, KeyCode::Esc);
    assert_shows(&app, "your words are in shop's chat");

    // The page you go to has the line.
    let mut app = cut_off_beside_words_left_in("shop");
    app.update(Msg::Asks(Vec::new()));
    app.go_to_chat("shop", Focus::Typing);
    app.update(Msg::Tick);
    assert_eq!(app.page_said(), None);
}

/// `⏎` takes the keys from the prompt, and forged's reply is for the same
/// rule: where the words are waits until you've seen that, wherever you wrote.
#[test]
fn where_the_words_of_the_second_ask_went_is_said_after_the_reply_to_a_message() {
    const THERE: &str = "your words are in shop's chat";
    let from: [Done; 2] = [
        ("under Waiting", |app| {
            app.update(Msg::Asks(Vec::new()));
            press(app, KeyCode::Tab);
            type_text(app, "split it");
        }),
        ("in the factory's chat", |app| {
            app.go_to_chat(LEAD_CHAT, Focus::Typing);
            type_text(app, "split");
            app.update(Msg::Asks(Vec::new()));
            type_text(app, " it");
        }),
    ];
    for (at, write) in from {
        for (answer, reply) in [
            (
                Ok(Posted {
                    channel: "#83".into(),
                    ..started(&["developer"])
                }),
                "#83",
            ),
            (Err("forged is busy".to_string()), "× forged is busy"),
        ] {
            let mut app = cut_off_beside_words_left_in("shop");
            write(&mut app);
            let message = app.outgoing().expect("a message");
            app.post(message.clone());
            app.update(Msg::Tick);
            assert!(!shown(&app).contains(THERE), "{at}: the reply is to come");
            app.update(Msg::Posted { message, answer });
            app.update(Msg::Tick);
            assert_shows(&app, reply);
            assert!(!shown(&app).contains(THERE), "{at}: {}", shown(&app));
            app.go_to_view(&Place::Factory, Some(View::Knowledge), Focus::Within);
            app.update(Msg::Tick);
            assert_shows(&app, THERE);
        }
    }
}

#[test]
fn where_the_words_of_two_asks_went_is_said_once_if_its_one_place() {
    let mut app = cut_off_beside_words_left_in("#80");
    app.update(Msg::Asks(Vec::new()));
    assert_rule(&app, MAY_HAVE_ARRIVED);
    app.go_to_view(&Place::Factory, Some(View::Knowledge), Focus::Within);
    app.update(Msg::Tick);
    assert_eq!(app.page_said(), None);
}

/// The rule is the no's that you're writing: what's known of the one before
/// is said once you've left it.
#[test]
fn whats_known_of_a_no_waits_while_you_write_another() {
    let mut app = cut_off(in_two_places());
    light(&mut app, 8);
    let mut app = written(app, "two");
    let left = vec![ask(8, "shop", "ls", &["ls"])];
    show(&mut app, left);
    assert_shows(&app, "deny: developer goes on with what you write");
    press(&mut app, KeyCode::Esc);
    assert_rule(&app, MAY_HAVE_ARRIVED);
}

/// No reply will come, and no list: the ask is drawn as before you answered,
/// and the words are only in their line, so they can't be sent twice.
#[test]
fn cut_off_with_no_list_to_come_the_ask_doesnt_go_on_saying_answering() {
    let unlisted: [fn() -> Msg; 2] = [
        || Msg::AnotherVersion,
        || Msg::Refused("no factory `acme`".into()),
    ];
    for hears in unlisted {
        for cut_first in [true, false] {
            let (mut app, cut) = unanswered(on_waiting());
            assert_shows(&app, "answering…");
            let msgs = if cut_first {
                [cut, hears()]
            } else {
                [hears(), cut]
            };
            for msg in msgs {
                app.update(msg);
            }
            assert!(!shown(&app).contains("answering…"), "{}", shown(&app));
            assert_shows(&app, "cargo test");
            settle(&mut app);
            assert_eq!(written(app, "").composer.text(), "");
        }
    }
}

/// One list says that an ask you left words with is gone, and that the one of
/// your cut-off no is still there.
#[test]
fn where_the_words_of_one_ask_went_is_said_after_the_no_that_came_back() {
    let mut app = written(in_two_places(), "one");
    press(&mut app, KeyCode::Esc);
    light(&mut app, 8);
    let mut app = cut_off(app);
    show(&mut app, vec![ask(8, "shop", "ls", &["ls"])]);
    assert_eq!(app.composer.text(), WHY);
    assert_shows(&app, "! may not have arrived: forged closed");
    assert!(said_in(&app, "#80").ends_with("You wrote: one"));
    press(&mut app, KeyCode::Esc);
    assert_rule(&app, "your words are on #80");
}
