//! `n`, what you write then, and what comes of it: on a permission ask and
//! on whether a card is done, wherever the ask is.

use super::*;
use crate::tui::app::{CARD_SETTLE, Msg};
use crate::tui::card_page::tests::{BIG, SMALL, Size, ended_twice, resize, row_of};
use crate::tui::keys::asks::tests::{ask, budget_ask, settle, show};
use crate::tui::keys::tests::{ctrl, hint_line, in_shop, press, type_text};
use crate::tui::mouse::tests::click_on;
use crate::tui::not_done::tests::{self as done, but, done_ask};
use crate::tui::places::{Place, View};
use crate::tui::view::tests::{flat, screen};
use forge_proto::{DoneChanged, PostPreview};
use std::time::Instant;

const WHY: &str = "use the test keys";

/// developer's ask to run `cargo test`, in `place`.
fn asks_in(place: &str) -> ApprovalInfo {
    ask(7, place, "cargo test", &["cargo test"])
}

/// It asks in shop's chat.
pub(crate) fn in_a_chat() -> App {
    let mut app = in_shop();
    resize(&mut app, SMALL);
    show(&mut app, vec![asks_in("shop")]);
    app
}

/// It asks on #80.
pub(crate) fn on_a_card() -> App {
    let mut app = ended_twice();
    show(&mut app, vec![asks_in("#80")]);
    app
}

/// The same, selected on Waiting.
pub(crate) fn on_waiting() -> App {
    let mut app = on_a_card();
    app.open_waiting();
    settle(&mut app);
    app
}

/// `app` after `n`, with `words` written.
pub(crate) fn written(mut app: App, words: &str) -> App {
    assert_eq!(press(&mut app, KeyCode::Char('n')), [], "it takes words");
    assert!(app.no_to().is_some(), "what follows is no message");
    type_text(&mut app, words);
    app
}

/// An ask that takes words and is on screen: where that is, the app there and
/// the ask's number.
type Asked = (&'static str, fn() -> App, u64);

/// Something you do as you write, and what it's called.
type Done = (&'static str, fn(&mut App));

const PLACES: [Asked; 5] = [
    ("a permission in a chat", in_a_chat, 7),
    ("a permission on a card", on_a_card, 7),
    ("a permission on Waiting", on_waiting, 7),
    ("a finished card", done::asked, 31),
    ("a finished card on Waiting", done::waiting, 31),
];

/// What goes to forged for a no to `id` with `words`.
fn no_with(effects: &[Effect], id: u64, words: &str) -> bool {
    matches!(effects, [Effect::Request(Request::SayNo { no, command: None })]
        if no.to.id == id && no.words == words)
}

/// Whether `effect` answers an ask, or sends a bot a message or a command.
fn answers_or_posts(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Shell { .. }
            | Effect::Request(
                Request::SayNo { .. }
                    | Request::Resolve { .. }
                    | Request::Post(_)
                    | Request::Preview(_)
            )
    )
}

/// A no to ask `id` without words, with the command as you edited it.
fn plain_no(id: u64, command: Option<&str>) -> Effect {
    Effect::Request(Request::Resolve {
        id,
        answer: GrantScope::Deny,
        command: command.map(String::from),
    })
}

fn shown(app: &App) -> String {
    flat(&screen(app, SMALL.0, SMALL.1))
}

fn assert_shows(app: &App, words: &str) {
    let shown = shown(app);
    assert!(shown.contains(words), "no {words:?} in\n{shown}");
}

/// What Forge said in `place` last.
fn said_in(app: &App, place: &str) -> String {
    let last = app.logs.get(place).and_then(|log| log.entries.last());
    last.map(|entry| entry.text.clone()).unwrap_or_default()
}

/// Forge refuses the no that `sent` holds, saying why.
pub(crate) fn refused(app: &mut App, sent: Vec<Effect>, why: &str) {
    let mut sent = sent.into_iter();
    let Some(Effect::Request(Request::SayNo { no, .. })) = sent.next() else {
        panic!("no no was sent");
    };
    app.update(Msg::NoRefused {
        no,
        why: why.into(),
    });
}

#[test]
fn what_you_write_goes_with_the_no_wherever_the_ask_is() {
    for (at, there, id) in PLACES {
        let screen = there().screen;
        let mut app = written(there(), WHY);
        assert_eq!(app.screen, screen, "{at}: you stay where you are");
        assert_eq!(app.composer.text(), WHY, "{at}");
        let sent = press(&mut app, KeyCode::Enter);
        assert!(no_with(&sent, id, WHY), "{at}: {sent:?}");
        assert!(app.asks.answering(id), "{at}");
        assert_eq!((app.no_to(), app.composer.text()), (None, ""), "{at}");
        // On Waiting `⏎` opens the ask's page now, as it does after any answer.
        let again = press(&mut app, KeyCode::Enter);
        assert!(!again.iter().any(answers_or_posts), "{at}: {again:?}");
    }
}

/// `n` and one key more.
#[test]
fn n_and_enter_is_a_plain_no() {
    for there in [in_a_chat, on_a_card, on_waiting] {
        for blank in ["", "   "] {
            let mut app = written(there(), blank);
            assert_eq!(press(&mut app, KeyCode::Enter), [plain_no(7, None)]);
            assert!(app.asks.answering(7) && app.no_to().is_none());
        }
    }
}

/// The bot goes on with what's missing, so there's nothing to send without.
#[test]
fn a_card_isnt_sent_back_without_saying_whats_missing() {
    for there in [done::asked, done::waiting] {
        for blank in ["", "   "] {
            let mut app = written(there(), blank);
            assert_eq!(press(&mut app, KeyCode::Enter), []);
            assert_eq!(app.no_to().map(|to| to.id), Some(31), "still writing");
        }
    }
}

#[test]
fn the_command_you_edited_goes_with_the_no() {
    for words in ["", WHY] {
        let mut app = in_a_chat();
        press(&mut app, KeyCode::Char('e'));
        type_text(&mut app, " -p shop");
        press(&mut app, KeyCode::Enter);
        let mut app = written(app, words);
        let edited = Some("cargo test -p shop");
        match press(&mut app, KeyCode::Enter).as_slice() {
            [Effect::Request(Request::SayNo { no, command })] => {
                assert_eq!((no.words.as_str(), command.as_deref()), (words, edited));
            }
            sent => assert_eq!(sent, [plain_no(7, edited)]),
        }
    }
}

/// A command, a shell line or a mention would be neither an answer nor what
/// you see.
#[test]
fn whatever_it_starts_with_it_is_words() {
    for words in [
        "!ls is broken",
        "/ gives an error",
        "@qa found it",
        "1",
        "y",
    ] {
        for (at, there, id) in PLACES {
            let mut app = written(there(), words);
            assert!(app.completion().is_none(), "{at}: {words}");
            let sent = press(&mut app, KeyCode::Enter);
            assert!(no_with(&sent, id, words), "{at}, {words}: {sent:?}");
        }
    }
}

/// Neither what you write for an ask nor its command makes a message, also
/// when the preview of the same words comes back as you write them.
#[test]
fn only_a_draft_or_what_you_confirm_makes_a_message() {
    for (at, there, _) in PLACES {
        let mut app = written(there(), "@developer again");
        let refused = app.outgoing();
        let to = app.no_to().cloned().expect("a no");
        app.composer = "@developer again".into();
        let message = app.outgoing().expect("a draft is one");
        app.composer = Composer::SayingNo {
            to,
            text: "@developer again".into(),
        };
        // Nothing to confirm: a draft would be posted now.
        let channel = message.channel.clone();
        let sent = app.update(Msg::Preview {
            message,
            answer: Ok(PostPreview {
                mentioned: false,
                channel,
                runs: Vec::new(),
                note: None,
                unknown_mentions: Vec::new(),
            }),
        });
        assert!(!sent.iter().any(answers_or_posts), "{at}: {sent:?}");
        assert_eq!(app.composer.text(), "@developer again", "{at}");
        assert!(refused.is_err(), "{at}: {refused:?}");
    }
    let mut app = in_a_chat();
    press(&mut app, KeyCode::Char('e'));
    assert!(matches!(app.composer, Composer::AskEdit { .. }));
    assert!(app.outgoing().is_err(), "its command");
}

#[test]
fn a_paste_is_words_too_on_its_lines() {
    for (at, there, id) in PLACES {
        let mut app = written(there(), "see: ");
        assert_eq!(app.paste("!a\ty\n/b\n"), [], "{at}");
        assert_eq!(app.composer.text(), "see: !a y\n/b", "{at}");
        let sent = press(&mut app, KeyCode::Enter);
        assert!(no_with(&sent, id, "see: !a y\n/b"), "{at}: {sent:?}");
    }
}

/// You see what the words do and what's asked, and none of the ask's keys.
#[test]
fn whats_said_where_you_write() {
    for (there, rule, placeholder, footer) in [
        (
            on_waiting as fn() -> App,
            "deny: developer goes on with what you write",
            "Say why, or what to do instead, if you like",
            "⏎ deny · esc back",
        ),
        (
            done::waiting,
            "not yet: developer works on with what you write",
            "What's missing?",
            "⏎ send · esc back",
        ),
    ] {
        let app = written(there(), "");
        assert_shows(&app, rule);
        assert_shows(&app, placeholder);
        assert_eq!(hint_line(&app), footer);
    }
    for there in [in_a_chat, on_a_card, on_waiting] {
        let app = written(there(), WHY);
        assert_shows(&app, "wants to run a command");
        assert_shows(&app, WHY);
    }
}

/// `^c` does there what it does while you write a message, and the footer
/// says so, also once the ask is gone.
#[test]
fn the_footer_names_what_ctrl_c_stops_as_you_write() {
    use crate::tui::keys::tests::run;
    use forge_proto::RunStatus;
    for (there, place) in [(in_a_chat as fn() -> App, "shop"), (on_a_card, "#80")] {
        let mut app = there();
        app.update(Msg::Runs(vec![run(4, place, RunStatus::Running)]));
        settle(&mut app);
        let mut app = written(app, WHY);
        assert_eq!(hint_line(&app), "⏎ deny · ^c stop run · esc back");
        assert_shows(&app, "⏎ deny ^c stop run esc back");
        app.update(Msg::Asks(Vec::new()));
        assert_eq!(hint_line(&app), "^c stop run · esc back");
        let stop = Effect::Request(Request::Cancel(4));
        assert_eq!(ctrl(&mut app, 'c'), [stop]);
        assert_eq!(app.composer.text(), WHY, "you write on");
        app.update(Msg::Runs(vec![run(4, place, RunStatus::Cancelled)]));
        assert_eq!(hint_line(&app), "esc back");
    }
}

/// Someone you name doesn't start by it, and the rule says so.
#[test]
fn the_rule_says_who_isnt_started_by_what_you_write() {
    for (words, goes_on) in [
        ("@developer again", " with what you write"),
        ("@qa found it", ", qa isn't started"),
        ("@qa @lead look", ", the others aren't started"),
    ] {
        let deny = format!("deny: developer goes on{goes_on}");
        assert_shows(&written(on_a_card(), words), &deny);
        let not_yet = format!("not yet: developer works on{goes_on}");
        assert_shows(&written(done::asked(), words), &not_yet);
    }
}

#[test]
fn esc_goes_back_to_the_ask_and_the_words_are_there_at_the_next_n() {
    for (at, there, id) in PLACES {
        let mut app = written(there(), WHY);
        assert_eq!(press(&mut app, KeyCode::Esc), [], "{at}");
        assert_eq!(app.live_card(), Some(id), "{at}: the ask has the keys");
        assert_eq!((app.no_to(), app.composer.text()), (None, ""), "{at}");
        let mut app = written(app, "!");
        assert_eq!(app.composer.text(), format!("{WHY}!"), "{at}");
        let sent = press(&mut app, KeyCode::Enter);
        assert!(no_with(&sent, id, &format!("{WHY}!")), "{at}: {sent:?}");
    }
}

/// Whichever way you leave, it does what `esc` does.
#[test]
fn however_you_leave_the_words_wait_with_the_ask() {
    let ways: [Done; 3] = [
        ("^o", |app| drop(ctrl(app, 'o'))),
        ("a click", |app| drop(click_on(app, "waiting"))),
        ("another page", |app| {
            app.go_to_chat(LEAD_CHAT, Focus::Typing);
        }),
    ];
    for (way, leave) in ways {
        for (there, id) in [(on_a_card as fn() -> App, 7), (done::asked, 31)] {
            let mut app = written(there(), WHY);
            leave(&mut app);
            assert_eq!(app.no_to(), None, "{way}");
            app.open_waiting();
            settle(&mut app);
            assert_eq!(app.live_card(), Some(id), "{way}");
            let mut app = written(app, "");
            assert_eq!(app.composer.text(), WHY, "{way}");
            let sent = press(&mut app, KeyCode::Enter);
            assert!(no_with(&sent, id, WHY), "{way}: {sent:?}");
        }
    }
}

/// The prompt is the next chat's, and keeps the keys.
#[test]
fn from_chat_to_chat_the_words_stay_with_their_ask() {
    let mut app = written(in_a_chat(), WHY);
    app.go_to_chat(LEAD_CHAT, Focus::Typing);
    assert_eq!((app.no_to(), app.composer.text()), (None, ""));
    app.go_to_chat("shop", Focus::Typing);
    settle(&mut app);
    assert_eq!(written(app, "").composer.text(), WHY);
}

/// A bot's page shares its draft with the bot's ask in the factory's chat,
/// and not what you write to that ask.
#[test]
fn a_page_with_the_same_draft_doesnt_take_the_words() {
    let mut app = in_shop();
    show(&mut app, vec![asks_in(LEAD_CHAT)]);
    app.open_waiting();
    settle(&mut app);
    let mut app = written(app, WHY);
    app.go_to_bot("developer", View::Work);
    app.write_here();
    assert_eq!((app.no_to(), app.composer.text()), (None, ""));
    app.open_waiting();
    settle(&mut app);
    assert_eq!(written(app, "").composer.text(), WHY);
}

/// A message you began is no answer, and comes back as it was.
#[test]
fn your_draft_is_set_aside_and_comes_back() {
    let ends: [Done; 3] = [
        ("sent", |app| drop(press(app, KeyCode::Enter))),
        ("left", |app| drop(press(app, KeyCode::Esc))),
        ("its ask gone", |app| {
            app.update(Msg::Asks(Vec::new()));
            press(app, KeyCode::Esc);
        }),
    ];
    for (how, end) in ends {
        let mut app = ended_twice();
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "half a thought");
        press(&mut app, KeyCode::Esc);
        app.open_card(80);
        show(&mut app, vec![asks_in("#80")]);
        let mut app = written(app, "");
        assert_eq!(app.composer.text(), "", "{how}");
        type_text(&mut app, WHY);
        end(&mut app);
        assert_eq!(app.composer.text(), "half a thought", "{how}");
    }
}

/// It's gone as you write: answered on the phone, or its run is over. Nothing
/// you press sends the words, to it or to the next one, and they stand where
/// it stood.
#[test]
fn an_ask_thats_gone_gets_no_words_and_no_bot_does() {
    for (at, there, _) in PLACES {
        let mut app = written(there(), WHY);
        let next = ask(8, "shop", "rm -rf x", &["rm -rf x"]);
        let on_the_card = ask(9, "#80", "rm -rf y", &["rm -rf y"]);
        show(&mut app, vec![next, on_the_card]);
        assert_shows(&app, "× that ask is gone, so nothing is sent");
        assert_eq!(hint_line(&app), "esc back", "{at}");
        for key in [KeyCode::Enter, KeyCode::Char('1'), KeyCode::Enter] {
            assert_eq!(press(&mut app, key), [], "{at}");
        }
        assert_eq!(app.composer.text(), format!("{WHY}1"), "{at}: still words");
        assert_eq!(press(&mut app, KeyCode::Esc), [], "{at}");
        assert_eq!((app.no_to(), app.composer.text()), (None, ""), "{at}");
        let (place, whose) = match at {
            "a permission in a chat" => ("shop", "Your no to developer wasn't sent: its ask"),
            _ if at.starts_with("a permission") => {
                ("#80", "Your no to developer wasn't sent: its ask")
            }
            _ => ("#80", "Your \"not yet\" on #80 wasn't sent: the ask"),
        };
        let line = format!("{whose} is gone. You wrote: {WHY}1");
        assert_eq!(said_in(&app, place), line, "{at}");
    }
}

/// With nothing written there's nothing to say.
#[test]
fn an_ask_thats_gone_with_nothing_written_leaves_no_line() {
    for (at, there, _) in PLACES {
        let before = there();
        let lines = |app: &App| {
            app.logs
                .values()
                .map(|log| log.entries.len())
                .sum::<usize>()
        };
        let mut app = written(there(), "  ");
        app.update(Msg::Asks(Vec::new()));
        assert_eq!(press(&mut app, KeyCode::Enter), [], "{at}");
        press(&mut app, KeyCode::Esc);
        assert_eq!(lines(&app), lines(&before), "{at}");
    }
}

/// The words you left with an ask stand where it stood once it goes, and
/// aren't said again.
#[test]
fn words_left_with_an_ask_that_goes_are_said_where_it_stood() {
    for (at, there, _) in PLACES {
        let mut app = written(there(), WHY);
        press(&mut app, KeyCode::Esc);
        app.update(Msg::Asks(Vec::new()));
        let place = if app.current == "shop" && at.ends_with("chat") {
            "shop"
        } else {
            "#80"
        };
        let line = said_in(&app, place);
        assert!(line.ends_with(&format!("You wrote: {WHY}")), "{at}: {line}");
        let lines = app.logs[place].entries.len();
        app.update(Msg::Asks(Vec::new()));
        assert_eq!(app.logs[place].entries.len(), lines, "{at}: once");
    }
}

/// Its next `⏎` would answer what you haven't seen.
#[test]
fn a_card_asked_about_anew_is_seen_before_its_answered() {
    for there in [done::asked, done::waiting] {
        let mut app = written(there(), "the header");
        let anew = but(done_ask(32), |d| d.changed = Some(DoneChanged::Starts));
        app.update(Msg::Asks(vec![anew]));
        assert_shows(&app, "! What it starts has changed since.");
        app.drawn(Instant::now());
        assert_eq!(press(&mut app, KeyCode::Enter), []);
        assert_eq!(app.composer.text(), "the header", "kept");
        settle(&mut app);
        let sent = press(&mut app, KeyCode::Enter);
        assert!(no_with(&sent, 32, "the header"), "{sent:?}");
    }
}

/// Waiting with two asks of developer's on #80, the finished card lit.
fn two_waiting() -> App {
    let mut app = ended_twice();
    show(&mut app, vec![ask(7, "#80", "ls", &["ls"]), done_ask(31)]);
    app.open_waiting();
    app.pick_item(Item::Ask(31));
    settle(&mut app);
    assert_eq!(app.live_card(), Some(31));
    app
}

#[test]
fn on_waiting_the_card_asked_about_anew_stays_lit() {
    let mut app = written(two_waiting(), "the header");
    // Another stands where it was.
    let between = ask(8, "#80", "pwd", &["pwd"]);
    let anew = vec![ask(7, "#80", "ls", &["ls"]), between, done_ask(32)];
    show(&mut app, anew);
    assert_eq!(app.waiting_selected(), Some(Item::Ask(32)));
    let sent = press(&mut app, KeyCode::Enter);
    assert!(no_with(&sent, 32, "the header"), "{sent:?}");
}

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

/// The words are for the ask they were begun on, not the one you click.
#[test]
fn a_click_on_another_ask_leaves_the_words_with_theirs() {
    let mut app = written(two_waiting(), "the header");
    resize(&mut app, BIG);
    click_on(&mut app, "$ ls");
    settle(&mut app);
    assert_eq!((app.no_to(), app.live_card()), (None, Some(7)));
    let mut app = written(app, "");
    assert_eq!(app.composer.text(), "", "nor are they for this one");
    press(&mut app, KeyCode::Esc);
    app.pick_item(Item::Ask(31));
    settle(&mut app);
    assert_eq!(written(app, "").composer.text(), "the header");
}

/// A permission's no goes only to the one it was written for.
#[test]
fn another_ask_of_the_same_bot_isnt_the_same_ask() {
    let mut app = written(on_a_card(), WHY);
    let another = ApprovalInfo {
        id: 8,
        ..asks_in("#80")
    };
    show(&mut app, vec![another]);
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    press(&mut app, KeyCode::Esc);
    let app = written(app, "");
    assert_eq!(app.no_to().map(|to| to.id), Some(8));
    assert_eq!(app.composer.text(), "", "nor are its words there");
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

/// `app` on Waiting, with a message to who asks begun and left there.
pub(crate) fn with_a_draft(mut app: App) -> App {
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "half a thought");
    press(&mut app, KeyCode::Esc);
    settle(&mut app);
    app
}

/// What the prompt's rule says on Waiting, where no line of a chat or a card
/// is in view.
fn assert_rule(app: &App, says: &str) {
    assert_eq!(app.screen, Screen::Waiting);
    let shown = screen(app, SMALL.0, SMALL.1);
    assert!(shown.contains(&format!("── {says} ──")), "{says}:\n{shown}");
}

/// An ask on Waiting, with where its words go and why a no to it isn't sent
/// once it's gone.
type Gone = (fn() -> App, &'static str, &'static str);

const ON_WAITING: [Gone; 3] = [
    (on_waiting, "on #80", "its ask is gone"),
    (done::waiting, "on #80", "the ask is gone"),
    (shops_on_waiting, "in shop's chat", "its ask is gone"),
];

fn shops_on_waiting() -> App {
    let mut app = in_a_chat();
    app.open_waiting();
    settle(&mut app);
    app
}

#[test]
fn on_waiting_the_rule_says_where_the_words_of_a_gone_ask_are() {
    for (there, at, _) in ON_WAITING {
        let says = format!("your words are {at}");
        let mut app = written(there(), WHY);
        app.update(Msg::Asks(Vec::new()));
        press(&mut app, KeyCode::Esc);
        assert_rule(&app, &says);
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "x");
        assert!(!shown(&app).contains(&says), "until you write");

        // Left while it still asked.
        let mut app = written(there(), WHY);
        press(&mut app, KeyCode::Esc);
        assert!(!shown(&app).contains("your words"), "they wait with it");
        app.update(Msg::Asks(Vec::new()));
        assert_rule(&app, &says);

        let mut app = written(there(), "  ");
        app.update(Msg::Asks(Vec::new()));
        press(&mut app, KeyCode::Esc);
        assert!(!shown(&app).contains("your words"), "nothing was written");
    }
}

/// On its card or in its chat the line itself is in view.
#[test]
fn where_the_line_is_in_view_the_rule_says_nothing_of_it() {
    for there in [in_a_chat, on_a_card, done::asked] {
        let mut app = written(there(), WHY);
        app.update(Msg::Asks(Vec::new()));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.page_said(), None);
        let mut app = written(there(), WHY);
        press(&mut app, KeyCode::Esc);
        app.update(Msg::Asks(Vec::new()));
        assert_eq!(app.page_said(), None);
    }
}

#[test]
fn a_draft_that_goes_where_the_words_go_is_named_with_them() {
    for (there, at, _) in ON_WAITING {
        let says = format!("your words and your draft are {at}");
        let mut app = written(with_a_draft(there()), WHY);
        app.update(Msg::Asks(Vec::new()));
        press(&mut app, KeyCode::Esc);
        assert_rule(&app, &says);

        let mut app = written(with_a_draft(there()), WHY);
        press(&mut app, KeyCode::Esc);
        app.update(Msg::Asks(Vec::new()));
        assert_rule(&app, &says);
    }
}

/// Waiting with developer's asks on #80 and in shop's chat, the first lit.
fn in_two_places() -> App {
    let mut app = on_a_card();
    show(
        &mut app,
        vec![asks_in("#80"), ask(8, "shop", "ls", &["ls"])],
    );
    app.open_waiting();
    app.pick_item(Item::Ask(7));
    settle(&mut app);
    app
}

/// Ask `id` lit on Waiting, and settled.
fn light(app: &mut App, id: u64) {
    app.pick_item(Item::Ask(id));
    settle(app);
}

#[test]
fn of_two_places_the_rule_names_the_one_of_the_words_and_the_last() {
    // A draft goes to #80 as the words go to shop's chat.
    let mut app = with_a_draft(in_two_places());
    light(&mut app, 8);
    let mut app = written(app, WHY);
    press(&mut app, KeyCode::Esc);
    app.update(Msg::Asks(Vec::new()));
    assert_rule(&app, "your words are in shop's chat");

    // Words for both.
    let mut app = written(in_two_places(), "one");
    press(&mut app, KeyCode::Esc);
    light(&mut app, 8);
    let mut app = written(app, "two");
    press(&mut app, KeyCode::Esc);
    app.update(Msg::Asks(Vec::new()));
    assert_rule(&app, "your words are in shop's chat");
    assert!(said_in(&app, "#80").ends_with("You wrote: one"));
    assert!(said_in(&app, "shop").ends_with("You wrote: two"));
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

/// Going to another page is a way to leave too, and so is having gone there
/// before the ask did.
#[test]
fn on_every_page_without_the_line_the_rule_says_where_the_words_are() {
    let pages: [Done; 5] = [
        ("a bot's page", |app| {
            app.go_to_bot("developer", View::Work);
        }),
        ("knowledge", |app| {
            app.go_to_view(&Place::Knowledge, None, Focus::Within);
        }),
        ("the board", |app| drop(app.go_to_project("shop"))),
        ("the factory's chat", |app| {
            app.go_to_chat(LEAD_CHAT, Focus::Typing);
        }),
        ("another card", |app| drop(app.show_card("shop", 83))),
    ];
    for (page, go) in pages {
        for (there, at, _) in ON_WAITING {
            let says = format!("your words are {at}");
            let mut app = written(there(), WHY);
            app.update(Msg::Asks(Vec::new()));
            go(&mut app);
            app.update(Msg::Tick);
            assert_ne!(app.screen, Screen::Waiting, "{page}");
            assert_shows(&app, &says);

            let mut app = written(there(), WHY);
            go(&mut app);
            app.update(Msg::Tick);
            assert!(!shown(&app).contains("your words"), "{page}: they wait");
            app.update(Msg::Asks(Vec::new()));
            assert_shows(&app, &says);
        }
    }
}

#[test]
fn a_click_in_the_sidebar_leaves_and_says_where_the_words_are() {
    let mut app = on_waiting();
    resize(&mut app, BIG);
    settle(&mut app);
    let mut app = written(app, WHY);
    app.update(Msg::Asks(Vec::new()));
    click_on(&mut app, "knowledge");
    assert_eq!(app.screen, Screen::Knowledge);
    let shown = screen(&app, BIG.0, BIG.1);
    assert!(shown.contains("── your words are on #80 ──"), "{shown}");
}

/// You left for where the line is.
#[test]
fn where_you_go_to_the_line_itself_the_rule_says_nothing_of_it() {
    let mut app = written(on_waiting(), WHY);
    app.update(Msg::Asks(Vec::new()));
    app.show_card("shop", 80);
    app.update(Msg::Tick);
    assert_eq!(app.page_said(), None);
    assert!(said_in(&app, "#80").ends_with(&format!("You wrote: {WHY}")));

    let mut app = written(shops_on_waiting(), WHY);
    app.update(Msg::Asks(Vec::new()));
    app.go_to_chat("shop", Focus::Typing);
    app.update(Msg::Tick);
    assert_eq!(app.page_said(), None);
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

/// `app` after `⏎` on a no with [`WHY`], the connection ending before forged's
/// answer.
pub(crate) fn cut_off(app: App) -> App {
    let mut app = written(app, WHY);
    let mut sent = press(&mut app, KeyCode::Enter).into_iter();
    let Some(Effect::Request(Request::SayNo { no, .. })) = sent.next() else {
        panic!("no no was sent");
    };
    let why = "forged closed the connection".to_string();
    app.update(Msg::NoInDoubt { no, why });
    app
}

/// Nothing says it wasn't sent: forged may have taken it.
#[test]
fn cut_off_before_the_answer_it_may_have_arrived() {
    for (at, there, id) in PLACES {
        let (whose, its) = if id == 7 {
            ("no to developer", "its ask")
        } else {
            ("\"not yet\" on #80", "the ask")
        };
        let place = if at == "a permission in a chat" {
            "shop"
        } else {
            "#80"
        };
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

/// Neither its card nor its project is there to say it in.
#[test]
fn the_words_for_an_ask_in_a_project_thats_gone_are_in_the_factorys_chat() {
    use crate::tui::projects::tests::{listed, project};
    let mut app = written(in_a_chat(), WHY);
    app.update(listed(vec![project("web", &["developer"])]));
    app.update(Msg::Asks(Vec::new()));
    press(&mut app, KeyCode::Esc);
    let line = said_in(&app, LEAD_CHAT);
    assert!(line.ends_with(&format!("You wrote: {WHY}")), "{line}");
}

/// The wire takes no words for these, so `n` answers at once.
#[test]
fn n_answers_every_other_ask_at_once() {
    let mut app = in_shop();
    show(&mut app, vec![budget_ask(5, "shop")]);
    assert_eq!(press(&mut app, KeyCode::Char('n')), [plain_no(5, None)]);
    assert_eq!(app.no_to(), None);
}

/// An ask that has only just come takes no `n`, as it takes no other key.
#[test]
fn an_ask_that_just_came_takes_no_n() {
    let mut app = in_shop();
    app.update(Msg::Asks(vec![asks_in("shop")]));
    app.drawn(Instant::now());
    press(&mut app, KeyCode::Char('n'));
    assert_eq!((app.no_to(), app.composer.text()), (None, "n"));
    assert!(CARD_SETTLE.as_millis() > 0);
}

/// That you can say why stands beside `n`, and costs the ask no row.
#[test]
fn that_you_can_say_why_costs_no_row() {
    let sizes: [Size; 4] = [(60, 20), (80, 24), (120, 40), (164, 44)];
    for size in sizes {
        for there in [in_a_chat, on_a_card, on_waiting] {
            let mut app = there();
            resize(&mut app, size);
            let deny = row_of(&app, size, "n  deny · say why if you like");
            let deny = deny.unwrap_or_else(|| panic!("no room at {size:?}"));
            assert_eq!(row_of(&app, size, "e  edit"), Some(deny + 1), "{size:?}");
        }
    }
}
