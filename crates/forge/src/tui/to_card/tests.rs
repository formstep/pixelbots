//! A message that goes to the card it names, from the lead's chat, a bot's
//! and every page: what you confirm, and what's said once it's there.

use super::*;
use crate::tui::app::{App, Effect, Focus, Msg, Request, Screen};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::shop_board;
use crate::tui::composer::ComposerMode;
use crate::tui::keys::tests::{hint_line, planned, press, type_text, with_bots};
use crate::tui::mouse::tests::{click, click_on};
use crate::tui::page_prompt::tests::PAGES;
use crate::tui::places::View;
use crate::tui::view::tests::screen;
use forge_proto::BoardInfo;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Position;

/// What comes of a message to a card's bot, as forged tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Comes {
    Run,
    Workflow,
    Waits,
}

pub(crate) const ALL_COMES: [Comes; 3] = [Comes::Run, Comes::Workflow, Comes::Waits];

/// forged's words for it, as `forged::rpc::chat::to_card` writes them.
fn note(comes: Comes, card: u64) -> Option<String> {
    match comes {
        Comes::Run => None,
        Comes::Workflow => Some(format!("workflow `feature` works on #{card}")),
        Comes::Waits => Some(format!(
            "it waits on #{card}: its run #12 is still going, and developer reads it when that ends"
        )),
    }
}

/// What forged says beforehand of a message that goes to `card`.
pub(crate) fn preview(comes: Comes, card: u64) -> PostPreview {
    let mut run = planned("developer");
    run.card = Some(card);
    let runs = if comes == Comes::Waits {
        Vec::new()
    } else {
        vec![run]
    };
    PostPreview {
        mentioned: true,
        channel: format!("#{card}"),
        runs,
        note: note(comes, card),
        unknown_mentions: Vec::new(),
    }
}

/// What it says once the message is posted there.
pub(crate) fn posted(comes: Comes, card: u64) -> Posted {
    let bots = if comes == Comes::Run {
        vec!["developer".into()]
    } else {
        Vec::new()
    };
    Posted {
        bots,
        channel: format!("#{card}"),
        note: note(comes, card),
        ..Posted::default()
    }
}

/// `⏎`, and forged's `preview` of what it would send: that message.
pub(crate) fn enter(app: &mut App, preview: PostPreview) -> Outgoing {
    let effects = press(app, KeyCode::Enter);
    let [Effect::Request(Request::Preview(message))] = &*effects else {
        panic!("forged isn't asked first: {effects:?}");
    };
    let answer = Ok(preview);
    let sent = app.update(Msg::Preview {
        message: message.clone(),
        answer,
    });
    assert_eq!(sent, [], "nothing is posted yet");
    message.clone()
}

/// `app` once the message it has written is sent and came to that on `card`.
pub(crate) fn sent(mut app: App, comes: Comes, card: u64) -> App {
    let message = enter(&mut app, preview(comes, card));
    let posts = press(&mut app, KeyCode::Enter);
    assert_eq!(posts, [Effect::Request(Request::Post(message.clone()))]);
    let answer = Ok(posted(comes, card));
    app.update(Msg::Posted { message, answer });
    app
}

fn sized(mut app: App, (width, height): (u16, u16)) -> App {
    app.update(Msg::Resized { width, height });
    app
}

/// `page` with the board's cards known and `text` written in its prompt.
fn wrote(mut page: App, text: &str) -> App {
    let board = BoardInfo {
        project: page.board.picked.clone(),
        ..shop_board()
    };
    page.update(Msg::Board(BoardMsg::Loaded(board)));
    if page.screen != Screen::Chat {
        press(&mut page, KeyCode::Tab);
    }
    type_text(&mut page, text);
    page
}

/// The open chat `channel` with `text` written in it.
pub(crate) fn in_chat(channel: &str, text: &str) -> App {
    let mut app = with_bots();
    app.open(channel);
    wrote(app, text)
}

/// `bot`'s page with `text` written in its prompt.
pub(crate) fn at_bot(bot: &str, text: &str) -> App {
    let mut app = with_bots();
    app.go_to_bot(bot, View::Work);
    wrote(app, text)
}

/// A message to developer's card #61 from everywhere you can write one, and
/// where that is. On the board the picked card is the one it's about.
fn from_everywhere() -> Vec<(&'static str, App, u64)> {
    let named = "@developer take #61";
    let mut all = vec![
        ("the factory's chat", in_chat("all", named), 61),
        ("its page", at_bot("developer", "take #61"), 61),
    ];
    for (name, page, _) in PAGES {
        let (text, card) = match name {
            "the board" => ("@developer take it", 64),
            _ => (named, 61),
        };
        all.push((name, wrote(page(), text), card));
    }
    all
}

/// The words at the left of the prompt's rule at `size`.
fn rule(app: &App, (width, height): (u16, u16)) -> String {
    let text = screen(app, width, height);
    let rules = text.lines().filter(|row| row.contains("── "));
    let said = rules.filter_map(|row| row.split("── ").nth(1)?.split(" ─").next());
    let mut said = said.filter(|said| !said.starts_with(['↓', '#']) && !said.starts_with("run #"));
    said.next_back().unwrap_or_default().to_string()
}

#[test]
fn what_goes_to_a_card_is_confirmed_as_such_from_everywhere() {
    for comes in ALL_COMES {
        for (name, app, card) in from_everywhere() {
            let mut app = sized(app, (100, 30));
            let message = enter(&mut app, preview(comes, card));
            assert_eq!(app.composer_mode(), ComposerMode::Confirm, "{name}");
            let (does, key) = match comes {
                Comes::Run => ("starts developer", "start"),
                Comes::Workflow => ("starts its workflow", "start"),
                Comes::Waits => ("waits there until its work ends", "send"),
            };
            let line = format!("goes to #{card}, and {does} · ⏎ {key} · esc edit");
            assert_eq!(rule(&app, (100, 30)), line, "{name}");
            let hints = hint_line(&app);
            assert!(hints.starts_with(&format!("⏎ {key} · esc")), "{hints}");
            let posts = press(&mut app, KeyCode::Enter);
            assert_eq!(posts, [Effect::Request(Request::Post(message))], "{name}");
        }
    }
}

#[test]
fn once_sent_the_rule_says_where_it_is_and_the_number_opens_the_card() {
    for comes in ALL_COMES {
        for (name, app, card) in from_everywhere() {
            let mut app = sized(sent(app, comes, card), (100, 30));
            let says = match comes {
                Comes::Run => format!("▚▄▞ developer is on it · its answer is on #{card}"),
                Comes::Workflow => format!("workflow `feature` works on #{card}"),
                Comes::Waits => format!("It waits on #{card} until its work ends"),
            };
            assert_eq!(rule(&app, (100, 30)), says, "{name}");
            let text = screen(&app, 100, 30);
            let y = text.lines().position(|row| row.contains(&says));
            let row = text.lines().nth(y.expect("the rule")).expect("a row");
            let at = row.find(&says).expect("its words") + says.find('#').expect("a number");
            let x = row[..at].chars().count();
            let at = Position::new(
                u16::try_from(x).unwrap(),
                u16::try_from(y.unwrap()).unwrap(),
            );

            click(&mut app, at);
            let open = (app.screen, app.board.open);
            assert_eq!(open, (Screen::Card, Some(card)), "{name}");
            assert_eq!(app.page_said(), None, "{name}: said until you leave");
        }
    }
}

#[test]
fn a_narrow_rule_says_less_of_what_came_of_it_and_the_number_whole() {
    for (comes, short) in [
        (Comes::Run, "▚▄▞ developer is on #61"),
        (Comes::Workflow, "a workflow works on #61"),
        (Comes::Waits, "It waits on #61"),
    ] {
        let app = sent(in_chat("all", "@developer take #61"), comes, 61);
        assert_eq!(rule(&sized(app, (34, 20)), (34, 20)), short);
    }
    let app = sent(in_chat("all", "@developer take #61"), Comes::Run, 61);
    assert_eq!(rule(&sized(app, (24, 20)), (24, 20)), "It's on #61");
}

/// In the chat the rule's other end says there's more below: neither covers
/// the other.
#[test]
fn it_stands_beside_the_newer_messages() {
    use crate::tui::app::tests::{message, posted};
    let mut app = sent(in_chat("all", "@developer take #61"), Comes::Waits, 61);
    for seq in 1..=60 {
        let text = format!("message {seq}");
        app.update(posted(seq, &message(seq, "all", "lead", "bot", &text)));
    }
    for (size, says) in [
        ((60, 20), "It waits on #61"),
        ((80, 24), "It waits on #61 until its work ends"),
    ] {
        app.update(Msg::Resized {
            width: size.0,
            height: size.1,
        });
        app.scroll_chat(-20);
        let text = screen(&app, size.0, size.1);
        let row = text.lines().find(|row| row.contains("↓ newer messages"));
        let row = row.expect("the rule");
        assert!(row.contains(&format!("─ {says} ─")), "{row}");
    }
}

/// What it is about moved on between your two `⏎`: forged's own words say
/// it, and none that were true before.
#[test]
fn what_came_of_it_is_forgeds_to_say_where_it_isnt_what_you_confirmed() {
    let mut app = in_chat("all", "@developer take #61");
    let message = enter(&mut app, preview(Comes::Workflow, 61));
    press(&mut app, KeyCode::Enter);
    let answer = Ok(posted(Comes::Waits, 61));
    app.update(Msg::Posted { message, answer });
    let app = sized(app, (164, 44));
    let note = note(Comes::Waits, 61).expect("a note");
    assert_eq!(rule(&app, (164, 44)), note);
    assert_eq!(rule(&sized(app, (60, 20)), (60, 20)), "It's on #61");
}

/// Another message is on its way when forged answers the first: what you
/// confirmed of the one says nothing of the other.
#[test]
fn what_you_confirmed_is_kept_for_the_message_it_was_of() {
    let mut app = in_chat("all", "@developer take #61");
    enter(&mut app, preview(Comes::Waits, 61));
    press(&mut app, KeyCode::Enter);
    let message = Outgoing::in_chat("all", "@developer see #61");
    let answer = Ok(posted(Comes::Waits, 61));
    app.update(Msg::Posted { message, answer });
    let app = sized(app, (164, 44));
    let note = note(Comes::Waits, 61).expect("a note");
    assert_eq!(rule(&app, (164, 44)), note);
}

#[test]
fn it_is_said_until_you_write_again_or_change_the_chat() {
    let after = || sent(in_chat("all", "@developer take #61"), Comes::Run, 61);
    let mut app = after();
    press(&mut app, KeyCode::Esc);
    assert!(app.page_said().is_some(), "moving around isn't leaving");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "x");
    assert_eq!(app.page_said(), None);

    let mut app = after();
    app.open("shop");
    assert_eq!(app.page_said(), None);

    // You left before forged had answered: it's no news there.
    let mut app = in_chat("all", "@developer take #61");
    let message = enter(&mut app, preview(Comes::Run, 61));
    press(&mut app, KeyCode::Enter);
    app.open("shop");
    let answer = Ok(posted(Comes::Run, 61));
    app.update(Msg::Posted { message, answer });
    assert_eq!(app.page_said(), None);
}

/// The bot whose page you write on is one you name, so forged is asked where
/// a message goes that names a card and nobody.
#[test]
fn a_bots_page_asks_where_a_message_with_a_card_goes_and_sends_the_rest() {
    let mut app = at_bot("developer", "what's #61 about?");
    let effects = press(&mut app, KeyCode::Enter);
    let [Effect::Request(Request::Preview(message))] = &*effects else {
        panic!("forged isn't asked: {effects:?}");
    };
    let mut stays = preview(Comes::Run, 61);
    (stays.mentioned, stays.channel) = (false, "all".into());
    stays.runs[0].card = None;
    let sent = app.update(Msg::Preview {
        message: message.clone(),
        answer: Ok(stays),
    });
    assert_eq!(sent, [Effect::Request(Request::Post(message.clone()))]);

    for (mut app, text) in [
        (at_bot("developer", "run #61 failed"), "a run's number"),
        (in_chat("all", "see #61, all of you"), "to nobody"),
    ] {
        let effects = press(&mut app, KeyCode::Enter);
        let posts = matches!(effects[..], [Effect::Request(Request::Post(_))]);
        assert!(posts, "{text}: {effects:?}");
    }
}

/// A card no board you can look at has opens nowhere, and looks it.
#[test]
fn a_card_that_cant_be_opened_is_no_link() {
    let mut app = sent(in_chat("all", "@developer take #777"), Comes::Run, 777);
    app = sized(app, (80, 24));
    assert_eq!(
        rule(&app, (80, 24)),
        "▚▄▞ developer is on it · its answer is on #777"
    );
    click_on(&mut app, "its answer is on #777");
    assert_eq!((app.screen, app.focus()), (Screen::Chat, Focus::Typing));
}
