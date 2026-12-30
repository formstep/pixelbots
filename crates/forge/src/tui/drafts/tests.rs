//! Where what you began to write waits for you, on the forty cards of the
//! sketch.

use super::*;
use crate::tui::app::{Focus, Msg};
use crate::tui::board::BoardMsg;
use crate::tui::composer::{ComposerMode, Outgoing};
use crate::tui::keys::asks::tests::{ask, settle};
use crate::tui::keys::tests::{press, type_text};
use crate::tui::places::View;
use crate::tui::project::tests::{SMALLEST, forty, resize};
use crate::tui::projects::tests::{listed, project};
use crate::tui::view::tests::screen;
use forge_proto::ApprovalInfo;
use ratatui::crossterm::event::KeyCode;

/// Everything you've written and not sent, by where it goes.
pub(crate) fn all(app: &App) -> Vec<(String, String, ComposerMode)> {
    let here = (&app.drafts.of, &app.composer);
    let written = app.drafts.kept.iter().chain([here]);
    let written = written.filter(|(_, draft)| !draft.is_empty());
    let mut all: Vec<_> = written
        .map(|(of, draft)| (of.clone(), draft.text().to_string(), draft.mode()))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

/// `words` written in the prompt that's here, and out of it again.
pub(crate) fn write(app: &mut App, words: &str) {
    press(app, KeyCode::Tab);
    type_text(app, words);
    press(app, KeyCode::Esc);
}

/// Open `place`: `shop`'s chat, or a card.
fn enter(app: &mut App, place: &str) {
    match forge::text::card_of(place) {
        Some(card) => app.open_card(card),
        None => app.go_to_chat(place, Focus::Typing),
    };
}

const PLACES: [&str; 2] = ["shop", "#83"];

#[test]
fn each_card_and_the_project_keep_what_you_began_there() {
    let mut app = forty();
    write(&mut app, "for shop");
    for card in ["#83", "#84"] {
        enter(&mut app, card);
        assert_eq!(app.composer.text(), "", "a card's prompt is its own");
        write(&mut app, &format!("{card} says this"));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.composer.text(), "for shop", "its page is the chat's");
    }
    for (place, draft) in [
        ("#83", "#83 says this"),
        ("shop", "for shop"),
        ("#84", "#84 says this"),
    ] {
        enter(&mut app, place);
        assert_eq!(app.composer.text(), draft);
    }
    app.go_to_project("csv-export");
    assert_eq!(app.composer.text(), "");
}

/// developer's ask on #83 and another in `shop`'s chat, on Waiting.
fn two_asks() -> App {
    let mut app = forty();
    let asks = [(7, "#83"), (8, "shop")].map(|(id, place)| ask(id, place, "ls", &["ls"]));
    app.update(Msg::Asks(asks.to_vec()));
    app.open_waiting();
    app
}

/// Your drafts, each with where it goes.
fn written_for(app: &App) -> Vec<(String, String)> {
    all(app)
        .into_iter()
        .map(|(of, text, _)| (of, text))
        .collect()
}

/// Only the ask in `shop`'s chat still waits.
fn first_goes(app: &mut App) {
    app.update(Msg::Asks(vec![ask(8, "shop", "ls", &["ls"])]));
}

#[test]
fn what_you_began_to_write_about_an_ask_goes_to_where_that_stood() {
    let mut app = two_asks();
    write(&mut app, "only in the tests");
    press(&mut app, KeyCode::Down);
    assert_eq!(app.composer.text(), "", "each ask has its own");
    press(&mut app, KeyCode::Up);
    assert_eq!(app.composer.text(), "only in the tests");
    first_goes(&mut app);
    let moved = ("#83".into(), "@developer only in the tests".into());
    assert_eq!(written_for(&app), [moved]);
    let shown = screen(&app, 80, 24);
    assert!(shown.contains("── your draft is on #83 ──"), "{shown}");
}

#[test]
fn restored_drafts_keep_structured_blocks_names_and_card_references() {
    let mut drafts = crate::tui::composer::tests::structured_drafts();
    drafts.extend([
        "ordinary prose\nstill prose with ` #62` and #63".into(),
        "mail developer@example.test about #63".into(),
        "@lead #63\n~~~\n@developer #62\n~~~".into(),
        "| ` @lead #63` |".into(),
        // Set in too far for a quote until the blanks before it go.
        "    > ~~~\n> @lead #62\n> ~~~".into(),
        "    ordinary prose about #63\n".into(),
    ]);
    for text in drafts {
        let mut app = two_asks();
        write(&mut app, &text);
        let waiting = app.outgoing().expect("a message about the ask").whole();
        first_goes(&mut app);
        app.go_to_chat("#83", Focus::Typing);
        let posted = app
            .outgoing()
            .expect("the restored draft is a message")
            .whole();
        assert_eq!(posted, waiting, "as if the ask still waited");
        let text = text.trim();
        let mut named: Vec<_> = forge_text::mention_spans(text)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        if named.is_empty() {
            named.push("developer");
        } else {
            assert_eq!(posted, text, "an explicit name still wins after restoring");
        }
        assert_eq!(
            forge_text::mention_spans(&posted)
                .into_iter()
                .map(|(_, name)| name)
                .collect::<Vec<_>>(),
            named,
            "{text:?} -> {posted:?}; drafts: {:?}",
            written_for(&app)
        );
        assert_eq!(
            forge_text::card_spans(&posted)
                .into_iter()
                .map(|(_, n)| n)
                .collect::<Vec<_>>(),
            forge_text::card_spans(text)
                .into_iter()
                .map(|(_, n)| n)
                .collect::<Vec<_>>(),
            "{text:?}"
        );
    }
}

/// The prompt stays about it until you're out of it, so nothing you write
/// goes to another bot.
#[test]
fn an_ask_that_goes_as_you_write_about_it_keeps_the_prompt() {
    let mut app = two_asks();
    let on_83 = ("#83".into(), "@developer only in the tests".into());
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "only in");
    first_goes(&mut app);
    type_text(&mut app, " the tests");
    let shown = screen(&app, 80, 24);
    assert!(shown.contains(" ❯ only in the tests"), "{shown}");
    let message = app.outgoing().expect("a message");
    assert_eq!(message.channel, "#83");
    press(&mut app, KeyCode::Esc);
    assert_eq!(written_for(&app), [on_83]);
}

/// What you wrote last stands for another bot than the one whose command you
/// edit now.
#[test]
fn an_asks_command_is_edited_and_never_written_to_the_bot_you_wrote_to_before() {
    let of_qa = || ApprovalInfo {
        requested_by: "qa".into(),
        ..ask(7, "#83", "ls", &["ls"])
    };
    let mut app = forty();
    app.update(Msg::Asks(vec![of_qa(), ask(8, "shop", "ls", &["ls"])]));
    app.open_waiting();
    write(&mut app, "only in the tests");
    press(&mut app, KeyCode::Down);
    settle(&mut app);
    press(&mut app, KeyCode::Char('e'));
    type_text(&mut app, " -l");
    assert_eq!(app.composer.mode(), ComposerMode::AskEdit(8));
    assert_eq!(app.composer.text(), "ls -l");
    // Whatever comes meanwhile.
    app.update(Msg::Asks(vec![
        ask(6, "all", "pwd", &["pwd"]),
        of_qa(),
        ask(8, "shop", "ls", &["ls"]),
    ]));
    assert_eq!(app.composer.mode(), ComposerMode::AskEdit(8));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.edit_for(8), Some("ls -l"));
    let qas = ("@qa #83".into(), "only in the tests".into());
    assert_eq!(written_for(&app), [qas]);
}

/// The lead's own chat has all of it, a draft of a gone project under the
/// other, and the rule says so wherever you are.
#[test]
fn what_you_began_to_write_in_a_place_that_goes_is_in_the_factorys_chat() {
    let mut app = forty();
    write(&mut app, "for shop");
    enter(&mut app, "#83");
    write(&mut app, "for its card");
    app.go_to_chat(LEAD_CHAT, Focus::Navigating);
    write(&mut app, "for the lead");
    app.show(Screen::Knowledge, Focus::Within);
    app.update(listed(vec![project("csv-export", &["qa"])]));
    let whole = "for the lead\nfor its card\nfor shop";
    assert_eq!(written_for(&app), [(LEAD_CHAT.into(), whole.into())]);
    let says = "shop isn't there any more · your draft is in the factory's chat";
    let shown = screen(&app, 80, 24);
    assert!(shown.contains(&format!("── {says} ──")), "{shown}");
    // Never a cut version of it.
    let shown = screen(&app, SMALLEST.0, SMALLEST.1);
    let short = "── your draft is in the factory's chat ──";
    assert!(shown.contains(short), "{shown}");
    assert!(!shown.contains("isn't there"), "{shown}");
}

/// It's the draft of the place you're in, and you come to the next one.
#[test]
fn from_a_place_that_goes_what_you_were_writing_goes_to_the_factorys_chat() {
    let mut app = forty();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "for shop");
    app.update(listed(vec![project("csv-export", &["qa"])]));
    assert_eq!(written_for(&app), [(LEAD_CHAT.into(), "for shop".into())]);
    let shown = screen(&app, 80, 24);
    let says = "── shop isn't there any more · your draft is in the factory's chat ──";
    assert!(shown.contains(says), "{shown}");

    // Its bot's page: nobody has that name now, so it isn't named.
    let mut app = forty();
    app.go_to_bot("qa", View::Work);
    write(&mut app, "look at #83");
    app.go_to_chat(LEAD_CHAT, Focus::Typing);
    type_text(&mut app, "@developer go on");
    let message = app.outgoing().expect("a message");
    let plan = crate::tui::to_card::Plan::default();
    app.composer.confirm(message, plan);
    let left = app.bots.iter().filter(|bot| bot.id != "qa").cloned();
    app.update(Msg::Bots(left.collect()));
    assert_eq!(app.composer.text(), "@developer go on\nlook at #83");
    let mode = app.composer.mode();
    assert_eq!(mode, ComposerMode::Message, "you confirm what you see");
}

/// Two at once: which of them had it isn't said.
#[test]
fn a_draft_is_named_by_no_place_when_several_go_at_once() {
    let mut app = forty();
    write(&mut app, "for shop");
    app.go_to_project("csv-export");
    app.update(listed(vec![project("till", &["qa"])]));
    let shown = screen(&app, 80, 24);
    let says = "── your draft is in the factory's chat ──";
    assert!(shown.contains(says), "{shown}");
}

/// What you wrote to a bot that's still there is for it wherever it stands.
#[test]
fn a_draft_about_an_ask_in_a_project_that_goes_keeps_its_bot() {
    let mut app = forty();
    let cards = app.board.info.clone().expect("shop's");
    crate::tui::board::tests::arrives(&mut app, cards);
    app.update(Msg::Asks(vec![ask(7, "#83", "ls", &["ls"])]));
    app.open_waiting();
    write(&mut app, "only in the tests");
    // The boards may be read without it first.
    app.update(Msg::Board(BoardMsg::Boards(Vec::new())));
    app.update(listed(vec![project("csv-export", &["qa"])]));
    app.update(Msg::Asks(Vec::new()));
    let moved = "@developer only in the tests".into();
    assert_eq!(written_for(&app), [(LEAD_CHAT.into(), moved)]);
}

/// Sent as the project went: it can't be that one's draft again.
#[test]
fn a_message_refused_because_its_project_went_is_a_draft_in_the_factorys_chat() {
    let mut app = forty();
    let message = sent(&mut app, "shop", "Keep the comma");
    app.update(listed(vec![project("csv-export", &["qa"])]));
    refused(&mut app, message);
    let kept = (LEAD_CHAT.into(), "Keep the comma".into());
    assert_eq!(written_for(&app), [kept]);
}

/// They all write to the lead, so it's one message wherever you go on.
#[test]
fn the_pages_that_write_to_the_lead_share_his() {
    let mut app = forty();
    app.show(Screen::Knowledge, Focus::Within);
    write(&mut app, "split");
    app.show(Screen::Settings, Focus::Within);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, " it");
    app.go_to_chat(LEAD_CHAT, Focus::Typing);
    assert_eq!(app.composer.text(), "split it");
    app.go_to_project("shop");
    assert_eq!(app.composer.text(), "", "a project's is its own");
}

/// Sent from the prompt of `place`, still open, and on its way.
fn sent(app: &mut App, place: &str, words: &str) -> Outgoing {
    enter(app, place);
    app.put_keys(Focus::Typing);
    type_text(app, words);
    let message = app.outgoing().expect("a message");
    press(app, KeyCode::Enter);
    app.composer.clear();
    message
}

/// Sent from the prompt under the page that's here, and on its way: the
/// keys are the page's again.
pub(crate) fn sent_from_here(app: &mut App, words: &str) -> Outgoing {
    let page = app.screen;
    press(app, KeyCode::Tab);
    type_text(app, words);
    let message = app.outgoing().expect("a message");
    press(app, KeyCode::Enter);
    app.composer.clear();
    let here = (app.screen, app.focus());
    assert_eq!(here, (page, Focus::Within), "{:?}", app.page_said());
    message
}

pub(crate) fn refused(app: &mut App, message: Outgoing) {
    app.update(Msg::Posted {
        message,
        answer: Err("can't reach forged.".into()),
    });
}

/// What this TUI itself says among the messages of `place`.
fn notes(app: &mut App, place: &str) -> Vec<String> {
    enter(app, place);
    let entries = app.entries().iter().map(|e| e.text.clone());
    entries.collect()
}

/// What wasn't posted is in the prompt it was sent from, wherever you went
/// meanwhile, which says why if you're still there.
#[test]
fn a_message_that_wasnt_posted_is_that_places_draft_again() {
    for place in PLACES {
        let mut app = forty();
        let message = sent(&mut app, place, "Keep the comma");
        refused(&mut app, message);
        assert_eq!(app.composer.text(), "Keep the comma", "{place}");
        let why = Said::Refused("can't reach forged.".into());
        assert_eq!(app.page_said(), Some(&why), "{place}");
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("── × can't reach forged"), "{shown}");
        assert_eq!(notes(&mut app, place), [""; 0], "said once");

        let mut app = forty();
        let message = sent(&mut app, place, "Keep the comma");
        enter(&mut app, "#84");
        app.put_keys(Focus::Typing);
        type_text(&mut app, "for #84");
        refused(&mut app, message);
        assert_eq!(app.composer.text(), "for #84", "{place}");
        assert_eq!(app.page_said(), None, "{place}: it isn't about #84");
        let says = ["can't reach forged."];
        assert_eq!(notes(&mut app, place), says, "{place}");
        assert_eq!(app.composer.text(), "Keep the comma", "{place}");
    }
}

/// Over nothing you've begun there since, and it isn't lost.
#[test]
fn a_message_that_finds_another_draft_in_its_place_is_said_whole() {
    for place in PLACES {
        for elsewhere in [false, true] {
            let mut app = forty();
            let message = sent(&mut app, place, "Keep the comma");
            app.put_keys(Focus::Typing);
            type_text(&mut app, "And the quotes");
            if elsewhere {
                enter(&mut app, "#84");
            }
            refused(&mut app, message);
            assert_eq!(app.page_said(), None, "{place}");
            let says = ["can't reach forged. You wrote: Keep the comma"];
            assert_eq!(notes(&mut app, place), says, "{place}");
            assert_eq!(app.composer.text(), "And the quotes", "{place}");
        }
    }
}

/// Among the messages the first one's note speaks for itself: the rule goes
/// on about the draft it stands over.
#[test]
fn when_two_messages_arent_posted_the_rule_keeps_to_the_one_in_the_prompt() {
    let mut app = forty();
    let first = sent(&mut app, "shop", "Keep the comma");
    let second = sent(&mut app, "shop", "And the quotes");
    refused(&mut app, second);
    refused(&mut app, first);
    assert_eq!(app.composer.text(), "And the quotes");
    let why = Said::Refused("can't reach forged.".into());
    assert_eq!(app.page_said(), Some(&why));
    let says = ["can't reach forged. You wrote: Keep the comma"];
    assert_eq!(notes(&mut app, "shop"), says);
}

/// On the project's page no messages show, so the prompt says where it is,
/// until the chat itself is on screen.
#[test]
fn a_message_that_finds_another_draft_under_the_page_is_said_on_the_rule() {
    let mut app = forty();
    resize(&mut app, SMALLEST);
    // About no card, so that it's sent without asking you.
    press(&mut app, KeyCode::Esc);
    let message = sent_from_here(&mut app, "Keep the comma");
    write(&mut app, "And the quotes");
    refused(&mut app, message);
    let shown = screen(&app, SMALLEST.0, SMALLEST.1);
    let rule = "── × not sent, it's in shop's chat: can't reach forged ─";
    assert!(shown.contains(rule), "{shown}");
    assert_eq!(app.composer.text(), "And the quotes");

    let says = ["can't reach forged. You wrote: Keep the comma"];
    assert_eq!(notes(&mut app, "shop"), says);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.page_said(), None, "it has been said");
}

/// Who a message starts is asked before it goes: if that can't be said, it
/// never left the prompt.
#[test]
fn a_message_that_couldnt_be_previewed_stays_and_says_why_in_its_place() {
    let asked = |app: &mut App| {
        press(app, KeyCode::Tab);
        type_text(app, "@developer go on");
        let message = app.outgoing().expect("a message");
        press(app, KeyCode::Enter);
        message
    };
    let fails = |app: &mut App, message| {
        let answer = Err("can't reach forged.".into());
        app.update(Msg::Preview { message, answer });
    };
    let mut app = forty();
    let message = asked(&mut app);
    fails(&mut app, message);
    let why = Said::Refused("can't reach forged.".into());
    assert_eq!(app.page_said(), Some(&why));
    assert_eq!(app.composer.text(), "@developer go on");
    assert_eq!(notes(&mut app, "shop"), [""; 0], "said once");

    let mut app = forty();
    let message = asked(&mut app);
    enter(&mut app, "#84");
    fails(&mut app, message);
    assert_eq!((app.page_said(), app.composer.text()), (None, ""));
    assert_eq!(notes(&mut app, "#84"), [""; 0], "it isn't #84's");
    let says = ["can't reach forged."];
    assert_eq!(notes(&mut app, "shop"), says);
    assert_eq!(app.composer.text(), "@developer go on");
}
