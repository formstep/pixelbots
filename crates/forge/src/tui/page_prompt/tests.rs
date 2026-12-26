//! Asking a bot from a page: whose keys are when, where a message goes,
//! what's posted of it and what's said after.

use super::*;
use crate::tui::app::{Effect, Msg, Request};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{board as all_cards, card, shop_board as cards};
use crate::tui::composer::ComposerMode;
use crate::tui::keys::mode::tests::{runs, worked};
use crate::tui::keys::project::tests::on_board;
use crate::tui::keys::tests::{
    confirm, hint_line, in_shop, planned, press, run, type_text, with_bots,
};
use crate::tui::knowledge::KnowledgeMsg;
use crate::tui::knowledge::tests::{document, knowledge};
use crate::tui::mouse::tests::click;
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::settings::tests::on_settings;
use crate::tui::view::tests::composer_area;
use crate::tui::work::tests::at_work;
use forge_proto::{ArtifactKind, CardColumn, PostPreview, RunStatus};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Position;

/// `page` with `text` written in the prompt under it.
pub(crate) fn written(mut page: App, text: &str) -> App {
    press(&mut page, KeyCode::Tab);
    type_text(&mut page, text);
    page
}

/// `⏎` in the prompt. Where forged is asked first who the message starts,
/// it says the lead, and on no card of its own: what comes of that.
pub(crate) fn send(app: &mut App) -> Vec<Effect> {
    let effects = press(app, KeyCode::Enter);
    let [Effect::Request(Request::Preview(message))] = &*effects else {
        return effects;
    };
    app.update(Msg::Preview {
        message: message.clone(),
        answer: Ok(PostPreview {
            mentioned: false,
            channel: String::new(),
            note: None,
            runs: vec![planned("lead")],
            unknown_mentions: Vec::new(),
        }),
    })
}

/// A message from the board on its way to its bot, and what came of it.
fn answered(answer: Result<Posted, String>) -> App {
    answered_on(on_board(), answer)
}

/// The same from `page`.
fn answered_on(page: App, answer: Result<Posted, String>) -> App {
    let mut app = written(page, "split it");
    let message = app.outgoing().expect("the lead's");
    send(&mut app);
    app.update(Msg::Posted { message, answer });
    app
}

/// What a post that started `bots` says.
pub(crate) fn started(bots: &[&str]) -> Posted {
    Posted {
        bots: bots.iter().map(ToString::to_string).collect(),
        ..Posted::default()
    }
}

pub(crate) fn on_an_open_card() -> App {
    let mut app = on_board();
    press(&mut app, KeyCode::Enter);
    app
}

pub(crate) fn on_knowledge() -> App {
    let mut app = with_bots();
    app.show(Screen::Knowledge, Focus::Within);
    app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
    app
}

/// `shop`'s files, the first of them longer than the screen.
pub(crate) fn on_project_files() -> App {
    use crate::tui::project_files::tests::{four, listed, open, sends};
    let mut app = on_board();
    listed(&mut app, four());
    open(&mut app);
    sends(&mut app, &"- a line\n".repeat(60));
    app
}

pub(crate) fn confirming() -> App {
    let mut app = written(on_board(), "@developer split it");
    confirm(&mut app, &["developer"]);
    app
}

pub(crate) fn sent() -> App {
    sent_from(on_board())
}

pub(crate) fn sent_from(page: App) -> App {
    answered_on(page, Ok(started(&["lead"])))
}

pub(crate) fn refused() -> App {
    let mut app = written(on_board(), "@ghost split it");
    press(&mut app, KeyCode::Enter);
    app
}

/// A page by its name, and what a message from it says it's about.
type Page = (&'static str, fn() -> App, &'static str);

/// Every page whose prompt asks a bot about it.
pub(crate) const PAGES: [Page; 7] = [
    ("a project", on_board, "from projects · #64"),
    (
        "a project's files",
        on_project_files,
        "from projects · file 7",
    ),
    ("knowledge", on_knowledge, "from knowledge"),
    ("runs", || runs(Part::Runs), "from factory · run #1"),
    ("routines", || runs(Part::Overview), "from factory"),
    ("the log", || runs(Part::Log), "from factory · log"),
    ("settings", on_settings, "from settings"),
];

/// Every page that has a prompt: those, and a card's own and a bot's, which
/// write on the card and to the bot.
pub(crate) fn pages() -> impl Iterator<Item = (&'static str, fn() -> App)> {
    let pages = PAGES.into_iter().map(|(name, page, _)| (name, page));
    pages.chain([
        ("an open card", on_an_open_card as fn() -> App),
        ("a bot", at_work as fn() -> App),
    ])
}

/// Whether the footer says which key goes to the prompt.
fn says_tab(app: &App) -> bool {
    let write = if app.card_page().is_some() {
        "tab write"
    } else {
        "tab ask"
    };
    hint_line(app).contains(write)
}

/// The examples of each kind of [`About`], in one list. The kinds are a
/// `match` too: one that isn't here, or has no example, doesn't compile.
macro_rules! examples {
    ($($kind:pat => [$($example:expr),+],)+) => {{
        let _every_kind = |about: About| match about {
            $($kind => {})+
        };
        $($(assert!(matches!($example, $kind), "{:?} is another kind's", $example);)+)+
        [$($($example),+),+]
    }};
}

/// forged tells this line from what you wrote (`forge_core::chat::stop`), so
/// `@all stop` is a stop from a page too.
#[test]
fn the_line_that_says_where_a_message_is_from_is_one_forged_knows() {
    let examples = examples! {
        About::Waiting(_) => [About::Waiting(None)],
        About::Bot => [About::Bot],
        About::Project(_) => [About::Project(None), About::Project(Some(61))],
        About::ProjectFile(_) => [About::ProjectFile(7)],
        About::Card(_) => [About::Card(64)],
        About::Knowledge => [About::Knowledge],
        About::Factory => [About::Factory],
        About::Runs(_) => [About::Runs(None), About::Runs(Some(152))],
        About::Log => [About::Log],
        About::Settings => [About::Settings],
    };
    // What's written on a card's own page has none: the card says it.
    let lines = examples.into_iter().filter_map(|about| {
        let message = Outgoing {
            about: Some(about),
            ..Outgoing::in_chat("all", "split it")
        };
        let whole = message.whole();
        whole.strip_prefix("split it\n").map(String::from)
    });
    assert_eq!(lines.collect::<Vec<_>>(), forge_testkit::PAGE_LINES);
}

/// What `⏎` posts at once, or asks forged about first.
fn asked(effects: &[Effect]) -> (&str, String) {
    match effects {
        [Effect::Request(Request::Post(message) | Request::Preview(message))] => {
            (&message.channel, message.whole())
        }
        _ => panic!("no message in {effects:?}"),
    }
}

/// What the prompt's rule says of the last `⏎`, if it was refused.
fn refusal(app: &App) -> &str {
    match app.page_said() {
        Some(Said::Refused(why)) => why,
        said => panic!("not refused: {said:?}"),
    }
}

#[test]
fn tab_hands_the_keys_to_the_prompt_and_esc_gives_them_back_to_the_list() {
    for (name, page) in pages() {
        for focus in [Focus::Within, Focus::Navigating] {
            let mut app = page();
            app.put_keys(focus);
            // Among the places the footer has room only for what they do.
            let says = says_tab(&app) || app.focus() == Focus::Places;
            assert!(says, "{name}, {focus:?}: {}", hint_line(&app));
            press(&mut app, KeyCode::Tab);
            assert_eq!(app.focus(), Focus::Typing, "{name}, {focus:?}");
            // On a bot's page it's to that bot.
            let to = if name == "a bot" { " to developer" } else { "" };
            assert!(
                hint_line(&app).starts_with(&format!("⏎ send{to} · ")),
                "{name}: {}",
                hint_line(&app)
            );
            let screen = app.screen;
            type_text(&mut app, "q r 1");
            assert!(
                hint_line(&app).contains("esc back"),
                "{name}: {}",
                hint_line(&app)
            );
            press(&mut app, KeyCode::Esc);
            // From a card it leads to its project, which has another draft.
            let on_card = screen == Screen::Card;
            let back = if on_card { Screen::Project } else { screen };
            assert_eq!((app.screen, app.focus()), (back, Focus::Within), "{name}");
            if on_card {
                app.open_card(64);
            }
            assert_eq!(app.composer.text(), "q r 1", "{name}: it stays a draft");
        }
    }
}

#[test]
fn a_click_on_it_hands_it_the_keys_and_does_nothing_else() {
    for (name, page, about) in PAGES {
        for focus in [Focus::Within, Focus::Navigating] {
            let mut app = page();
            app.put_keys(focus);
            // Among the places over the whole screen there's none to click.
            if app.focus() == Focus::Places {
                assert_eq!(composer_area(&app, 80, 24), None, "{name}");
                continue;
            }
            let area = composer_area(&app, 80, 24).expect("a prompt");
            assert_eq!(area.height, 1, "{name}: one row");
            let effects = click(&mut app, Position::new(area.x + 4, area.y));
            assert_eq!(effects, [], "{name}");
            assert_eq!(app.focus(), Focus::Typing, "{name}");
            let says = app.page_about().and_then(About::line);
            // Out of the page no card is lit for it to be about.
            let out_of_it = name == "a project" && focus == Focus::Navigating;
            let about = if out_of_it { "from projects" } else { about };
            assert_eq!(says.as_deref(), Some(about), "{name}, {focus:?}");
        }
    }
}

#[test]
fn a_page_with_nobody_to_ask_has_no_prompt() {
    let mut app = on_board();
    app.connection = Connection::NoFactory;
    assert!(!app.has_page_prompt());
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus(), Focus::Within, "no prompt to write in");
}

/// Where `text` goes from `page`, or why nowhere.
fn goes(page: App, text: &str) -> Result<String, String> {
    written(page, text).outgoing().map(|sent| sent.channel)
}

/// Whom it names doesn't change where it goes.
#[test]
fn a_message_goes_into_the_project_or_to_the_lead_from_the_whole_factorys_pages() {
    for (text, sent) in [
        ("split it", true),
        ("@developer split it", true),
        ("@lead and @developer, talk", true),
        ("@all look at it", true),
        ("@you asked for it", true),
        ("@onur asked for it", true),
        ("@developer, @ghost wrote it", true),
        ("@ghost split it", false),
        ("mail erik@developer.example", true),
    ] {
        for (name, page, _) in PAGES {
            let in_shop = name.starts_with("a project");
            let place = if in_shop { "shop" } else { "all" };
            let mut app = page();
            app.handle = Some("onur".into());
            let wanted = if sent {
                Ok(place.to_string())
            } else {
                Err("No bot is called @ghost.".into())
            };
            assert_eq!(goes(app, text), wanted, "{text}, from {name}");
        }
        let card = goes(on_an_open_card(), text);
        assert_eq!(card.as_deref(), Ok("#64"), "{text}: the card says it");
    }
    let mut app = on_board();
    app.show(Screen::About, Focus::Within);
    assert_eq!(goes(app, "split it").as_deref(), Ok("shop"));
}

/// Whoever leads, its id is forged's to say.
#[test]
fn a_lead_of_another_id_is_whom_the_prompt_asks() {
    let mut app = on_board();
    let mut bots = app.bots.clone();
    bots[1].name = "Travis".into();
    app.update(Msg::Bots(bots));
    app.update(listed(vec![forge_proto::ProjectInfo {
        answers: Some("developer".into()),
        ..shop(&["developer"])
    }]));
    for text in ["split it", "@you asked for it", "@travis split it"] {
        assert_eq!(app.reads_it(text), Ok(()), "{text}");
    }
    let shown = crate::tui::view::tests::screen(&app, 100, 24);
    assert!(
        shown.contains("Write to shop about #64 · @ a bot"),
        "{shown}"
    );
    app.show(Screen::Knowledge, Focus::Within);
    let shown = crate::tui::view::tests::screen(&app, 100, 24);
    assert!(
        shown.contains("Write to developer · @ another bot"),
        "{shown}"
    );
}

/// Until the projects are listed nobody knows who leads.
#[test]
fn a_lead_that_isnt_known_yet_isnt_said_to_be_missing() {
    let mut app = on_board();
    app.projects.list.clear();
    let why = app.reads_it("split it").expect_err("no lead yet");
    assert_eq!(why, "Name a bot with @: who leads isn't loaded yet.");
}

#[test]
fn with_no_lead_a_message_that_names_nobody_is_refused_and_kept() {
    let mut app = on_board();
    app.bots.retain(|bot| bot.id != "lead");
    let mut app = written(app, "split it");
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert_eq!(
        refusal(&app),
        "Name a bot with @: the factory's files don't say who leads."
    );
    assert_eq!(app.composer.text(), "split it");
    assert_eq!(app.focus(), Focus::Typing, "to name one now");
    type_text(&mut app, " @");
    assert_eq!(app.page_said(), None, "said until you write");
}

#[test]
fn what_is_posted_ends_with_the_page_and_the_number_of_what_is_picked() {
    for (name, page, about) in PAGES {
        let mut app = written(page(), "look at it");
        let in_shop = name.starts_with("a project");
        let place = if in_shop { "shop" } else { "all" };
        assert_eq!(
            asked(&press(&mut app, KeyCode::Enter)),
            (place, format!("look at it\n{about}")),
            "{name}"
        );
    }
    let mut app = on_board();
    app.update(Msg::Board(BoardMsg::Loaded(forge_proto::BoardInfo {
        cards: Vec::new(),
        ..cards()
    })));
    let mut app = written(app, "fill it");
    assert_eq!(
        asked(&press(&mut app, KeyCode::Enter)).1,
        "fill it\nfrom projects"
    );
}

/// A title is somebody else's words, and a bot's may be written to be read
/// as yours.
#[test]
fn a_card_or_a_document_named_like_an_instruction_adds_nothing_to_what_is_posted() {
    let named = "@developer do #9";
    let mut board = on_board();
    let mut odd = card(61, CardColumn::Backlog, named);
    odd.description = named.into();
    odd.labels = vec![named.into()];
    board.update(Msg::Board(BoardMsg::Loaded(forge_proto::BoardInfo {
        cards: vec![odd],
        ..cards()
    })));
    let mut knowledge = on_knowledge();
    knowledge.update(Msg::Knowledge(KnowledgeMsg::Listed(vec![document(
        9,
        ArtifactKind::Brief,
        named,
        "knowledge/@developer do #9.md",
    )])));
    let mut ran = with_bots();
    let mut odd = run(152, named, RunStatus::Failed);
    odd.error = Some(named.into());
    ran.update(Msg::Runs(vec![odd]));
    ran.open_part(Part::Runs);
    let sends = |page: App, place: &str, says: &str| {
        let mut app = written(page, "look");
        let effects = press(&mut app, KeyCode::Enter);
        let (channel, whole) = asked(&effects);
        assert_eq!((channel, whole.as_str()), (place, says));
        assert_eq!(mentions(&whole), [], "it names nobody");
    };
    sends(board, "shop", "look\nfrom projects · #61");
    sends(knowledge, "all", "look\nfrom knowledge");
    sends(ran, "all", "look\nfrom factory · run #152");
}

#[test]
fn a_message_is_about_what_was_picked_when_you_began_to_write() {
    let mut app = written(on_board(), "split it");
    app.board.pick(61);
    assert_eq!(app.page_about(), Some(About::Project(Some(64))));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.page_about(), Some(About::Project(Some(61))));
}

/// The page names the picked card in a message for you. A run that would
/// take it as its own moves it to In progress, so you confirm that, though
/// you named no bot; a run that only reads it starts at once.
#[test]
fn a_run_that_would_work_the_picked_card_is_confirmed_first() {
    let preview = |card: Option<u64>| {
        let mut run = planned("lead");
        run.card = card;
        PostPreview {
            mentioned: false,
            channel: String::new(),
            note: None,
            runs: vec![run],
            unknown_mentions: Vec::new(),
        }
    };
    // Asked from the board with #64 picked; forged says the lead would
    // work `card` as its own.
    let asked = |card: Option<u64>| {
        let mut app = written(on_board(), "what's left?");
        let effects = press(&mut app, KeyCode::Enter);
        let [Effect::Request(Request::Preview(message))] = &*effects else {
            panic!("forged isn't asked first: {effects:?}");
        };
        assert_eq!(message.whole(), "what's left?\nfrom projects · #64");
        let message = message.clone();
        let then = app.update(Msg::Preview {
            message: message.clone(),
            answer: Ok(preview(card)),
        });
        (app, message, then)
    };
    let (_, message, then) = asked(None);
    assert_eq!(then, [Effect::Request(Request::Post(message))]);
    // Another card of the bot's is one you named yourself.
    let (_, message, then) = asked(Some(61));
    assert_eq!(then, [Effect::Request(Request::Post(message))]);

    let (mut app, message, then) = asked(Some(64));
    assert_eq!(then, [], "nothing is posted yet");
    assert_eq!(app.composer.confirming(), Some(&message));
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Effect::Request(Request::Post(message))]
    );

    // A page that names no card asks forged nothing.
    let mut app = written(on_knowledge(), "what's left?");
    assert!(matches!(
        press(&mut app, KeyCode::Enter)[..],
        [Effect::Request(Request::Post(_))]
    ));
}

/// Forged is asked who the whole message starts in the chat it goes to, and
/// that message is posted.
#[test]
fn a_message_that_names_bots_is_confirmed_as_it_is_posted() {
    let mut app = written(on_board(), "@developer split it");
    let effects = press(&mut app, KeyCode::Enter);
    let [Effect::Request(Request::Preview(message))] = &*effects else {
        panic!("it isn't asked first: {effects:?}");
    };
    assert_eq!(message.channel, "shop");
    assert_eq!(message.whole(), "@developer split it\nfrom projects · #64");
    let preview = PostPreview {
        mentioned: true,
        channel: String::new(),
        note: None,
        runs: vec![planned("developer")],
        unknown_mentions: Vec::new(),
    };
    app.update(Msg::Preview {
        message: message.clone(),
        answer: Ok(preview),
    });
    assert_eq!(app.composer.confirming(), Some(message));
    assert_eq!(hint_line(&app), "⏎ start · esc edit");
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Effect::Request(Request::Post(message.clone()))]
    );
    assert!(app.composer.is_empty());
    assert_eq!(app.focus(), Focus::Within, "the keys are the page's again");
}

#[test]
fn a_message_you_no_longer_confirm_there_is_a_draft() {
    let mut app = confirming();
    press(&mut app, KeyCode::Esc);
    assert!(app.composer.plan().is_none(), "esc edits it");
    assert_eq!(app.focus(), Focus::Typing);

    let mut app = confirming();
    app.show(Screen::Chat, Focus::Typing);
    assert!(app.composer.plan().is_none(), "the chat posts it elsewhere");
    assert_eq!(app.composer.text(), "@developer split it");

    // Who it starts, said once you've left, is about a message that isn't.
    let mut app = written(on_board(), "@developer split it");
    let message = app.outgoing().expect("developer's");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    app.update(Msg::Preview {
        message,
        answer: Ok(PostPreview {
            mentioned: true,
            channel: String::new(),
            note: None,
            runs: vec![planned("developer")],
            unknown_mentions: Vec::new(),
        }),
    });
    assert!(app.composer.plan().is_none());
}

#[test]
fn what_came_of_a_message_is_said_until_you_write_or_leave() {
    let sent_to_lead = Said::Sent {
        channel: "shop".into(),
        posted: started(&["lead"]),
    };
    let mut app = sent();
    assert_eq!(app.page_said(), Some(&sent_to_lead));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.page_said(), Some(&sent_to_lead), "moving on the page");
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.page_said(), None, "writing again");

    let mut app = sent();
    app.show(Screen::Knowledge, Focus::Within);
    assert_eq!(app.page_said(), None, "on another screen");
    app.show(Screen::Project, Focus::Within);
    assert_eq!(app.page_said(), None, "and back");
}

#[test]
fn a_message_that_is_not_posted_says_why_and_gives_its_text_back() {
    let why = "can't reach forged";
    let app = answered(Err(why.into()));
    assert_eq!(refusal(&app), why);
    assert_eq!(app.composer.text(), "split it");
    assert_eq!(app.focus(), Focus::Within);

    // What you've written meanwhile is not written over, and the chat it was
    // for has what you wrote before.
    let mut app = written(on_board(), "split it");
    let message = app.outgoing().expect("the lead's");
    send(&mut app);
    let mut app = written(app, "and");
    let answer = Err(why.to_string());
    app.update(Msg::Posted {
        message: message.clone(),
        answer: answer.clone(),
    });
    let not_sent = Said::NotSent {
        channel: "shop".into(),
        why: why.into(),
    };
    assert_eq!(app.page_said(), Some(&not_sent), "it isn't about this one");
    assert_eq!(app.composer.text(), "and");
    app.show(Screen::Chat, Focus::Typing);
    let last = app.entries().last().expect("a note");
    assert_eq!(last.text, format!("{why}. You wrote: split it"));

    // The prompt of the chat you've gone to is the same place's.
    let mut app = written(on_board(), "split it");
    send(&mut app);
    app.show(Screen::Chat, Focus::Typing);
    app.update(Msg::Posted { message, answer });
    assert_eq!(refusal(&app), why);
    assert_eq!(app.composer.text(), "split it");
    assert!(app.entries().is_empty(), "said once");
}

#[test]
fn a_message_forged_will_not_preview_says_why_and_stays() {
    let mut app = written(on_board(), "@developer split it");
    let message = app.outgoing().expect("developer's");
    press(&mut app, KeyCode::Enter);
    app.update(Msg::Preview {
        message,
        answer: Err("no such bot".into()),
    });
    assert_eq!(refusal(&app), "no such bot");
    assert_eq!(app.composer.text(), "@developer split it");
    assert_eq!(app.focus(), Focus::Typing);
}

#[test]
fn a_draft_says_where_its_sent_from_not_where_you_began_it() {
    let mut app = written(on_knowledge(), "split it");
    press(&mut app, KeyCode::Esc);
    app.show(Screen::Settings, Focus::Within);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, ", please");
    let message = app.outgoing().expect("the lead's");
    assert_eq!(message.whole(), "split it, please\nfrom settings");
    app.open("all");
    app.show(Screen::Chat, Focus::Typing);
    let message = app.outgoing().expect("the lead's");
    assert_eq!(message, Outgoing::in_chat("all", "split it, please"));
}

#[test]
fn the_lists_of_names_cards_and_commands_open_there_too() {
    let mut app = with_bots();
    app.update(listed(vec![shop(&["developer"]), project("reviews", &[])]));
    app.update(Msg::Board(BoardMsg::Loaded(all_cards())));
    app.show(Screen::Knowledge, Focus::Within);
    let mut app = written(app, "@");
    let list = app.completion().expect("the bots");
    let offered: Vec<(&str, &str)> = list
        .items
        .iter()
        .map(|item| (item.label.as_str(), item.about.as_str()))
        .collect();
    assert!(offered.contains(&("@all", "every bot in the factory")));
    assert!(
        !offered.iter().any(|(_, about)| about.contains("not in")),
        "every bot is there: {offered:?}"
    );
    type_text(&mut app, "dev");
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.composer.text(), "@developer ");
    type_text(&mut app, "#6");
    assert!(app.completion().is_some(), "the cards");
    app.composer.clear();
    type_text(&mut app, "/");
    assert!(app.completion().is_some(), "the commands");
    press(&mut app, KeyCode::Esc);
    assert!(app.completion().is_none(), "esc closes it first");
    assert_eq!(app.focus(), Focus::Typing);
}

#[test]
fn up_brings_none_of_your_messages_back_under_a_page() {
    let mut app = worked();
    let mine = crate::tui::app::tests::message(11, "all", "you", "you", "run the tests");
    app.update(crate::tui::app::tests::posted(11, &mine));
    press(&mut app, KeyCode::Up);
    assert_eq!(app.composer.text(), "run the tests", "in the chat it does");
    app.composer.clear();
    app.show(Screen::Knowledge, Focus::Within);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.composer.text(), "");
}

/// Their results are messages, and those are in the chat.
#[test]
fn a_command_or_a_shell_line_goes_to_the_chat() {
    let mut app = written(on_knowledge(), "/help");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::Chat);

    let mut app = written(on_knowledge(), "!ls");
    let effects = press(&mut app, KeyCode::Enter);
    assert_eq!(app.screen, Screen::Chat);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Shell { command, .. } if command == "ls")),
        "{effects:?}"
    );
}

/// Its output is in the factory's chat, so that's where you are.
#[test]
fn a_shell_line_begun_on_a_bots_page_is_in_the_factorys_chat() {
    let mut app = with_bots();
    app.go_to_bot("developer", crate::tui::places::View::Work);
    let app = written(app, "!ls");
    assert_eq!((app.screen, app.current.as_str()), (Screen::Chat, "all"));
    assert_eq!(app.composer.text(), "!ls");
}

#[test]
fn it_takes_several_lines_and_a_cards_number_alone_opens_the_card() {
    let mut app = written(on_knowledge(), "one");
    type_text(&mut app, "\\");
    press(&mut app, KeyCode::Enter);
    type_text(&mut app, "two");
    let message = app.outgoing().expect("the lead's");
    assert_eq!(message.whole(), "one\ntwo\nfrom knowledge");

    let mut app = on_board();
    app.show(Screen::Knowledge, Focus::Within);
    let mut app = written(app, "#61 ");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.card_page(), Some(61));
}

/// `page` with its prompt hidden, as `⇧tab` hides it.
fn hidden(mut page: App) -> App {
    press(&mut page, KeyCode::BackTab);
    assert!(!page.prompt_shown());
    page
}

fn chat() -> App {
    let mut app = with_bots();
    app.put_keys(Focus::Navigating);
    app
}

/// Every screen that has the prompt, the keys on it and not in the prompt.
pub(crate) fn screens() -> impl Iterator<Item = (&'static str, fn() -> App)> {
    pages().chain([("the chat", chat as fn() -> App)])
}

#[test]
fn shift_tab_hides_the_prompt_on_every_screen_and_shows_it_again() {
    for (name, screen) in screens() {
        for focus in [Focus::Within, Focus::Navigating, Focus::Typing] {
            let mut app = screen();
            app.put_keys(focus);
            let on = match app.focus() {
                Focus::Typing if app.screen == Screen::Chat => Focus::Navigating,
                Focus::Typing => Focus::Within,
                elsewhere => elsewhere,
            };
            press(&mut app, KeyCode::BackTab);
            assert_eq!(app.focus(), on, "{name}: the keys are the screen's");
            assert_eq!(composer_area(&app, 80, 24), None, "{name}, {focus:?}");
            assert!(app.prompt_off, "{name}, {focus:?}");
            // It's hidden everywhere, until you show it.
            app.show(Screen::Knowledge, Focus::Within);
            assert_eq!(composer_area(&app, 80, 24), None, "{name}: on knowledge");
            press(&mut app, KeyCode::BackTab);
            assert!(app.prompt_shown() && !app.prompt_off, "{name}, {focus:?}");
            assert_eq!(app.focus(), Focus::Within, "it takes no keys");
        }
    }
}

#[test]
fn hidden_the_prompt_is_there_while_you_write_and_esc_hides_it_again() {
    for (name, page) in pages() {
        let mut app = hidden(page());
        assert!(says_tab(&app), "{name}: {}", hint_line(&app));
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.focus(), Focus::Typing, "{name}");
        type_text(&mut app, "look");
        assert!(composer_area(&app, 80, 24).is_some(), "{name}");
        let card = app.card_page();
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.focus(), Focus::Within, "{name}");
        assert_eq!(composer_area(&app, 80, 24), None, "{name}");
        // What you wrote waits there.
        card.map(|card| app.open_card(card));
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.composer.text(), "look", "{name}");
        assert!(app.prompt_shown() && app.prompt_off, "{name}");
    }

    let mut app = hidden(chat());
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "look");
    assert_eq!((app.focus(), app.composer.text()), (Focus::Typing, "look"));
    assert!(composer_area(&app, 80, 24).is_some());
    press(&mut app, KeyCode::BackTab);
    assert_eq!(composer_area(&app, 80, 24), None, "as esc does");
    assert_eq!(app.composer.text(), "look", "a draft");
}

/// You'd not know otherwise whether anybody is on it.
#[test]
fn hidden_the_prompt_says_what_came_of_a_message_until_you_hide_that_too() {
    let refused = |page| answered_on(page, Err("can't reach forged".into()));
    for sent in [sent_from, refused] {
        let mut app = sent(hidden(on_board()));
        assert_eq!(app.focus(), Focus::Within);
        assert!(app.page_said().is_some());
        assert!(composer_area(&app, 80, 24).is_some());
        press(&mut app, KeyCode::BackTab);
        assert_eq!(app.page_said(), None);
        assert_eq!(composer_area(&app, 80, 24), None);
        assert!(app.prompt_off, "it stays hidden");
    }
}

#[test]
fn hiding_the_prompt_while_you_confirm_starts_nothing_and_leaves_a_draft() {
    let mut in_chat = with_bots();
    type_text(&mut in_chat, "@developer split it");
    confirm(&mut in_chat, &["developer"]);
    for mut app in [confirming(), in_chat] {
        assert_eq!(app.composer_mode(), ComposerMode::Confirm);
        let effects = press(&mut app, KeyCode::BackTab);
        assert_eq!(effects, []);
        assert_eq!(app.composer_mode(), ComposerMode::Message);
        assert_eq!(app.composer.text(), "@developer split it");
        assert!(!app.prompt_shown());
        assert_ne!(app.focus(), Focus::Typing);
    }
}

/// An ask's arrows go to the screens while you move around, and so does
/// `⇧tab`; with the keys on its card it picks an answer.
#[test]
fn an_asks_card_and_its_edited_command_keep_shift_tab() {
    use crate::tui::keys::asks::tests::{ask, show};
    let asked = || {
        let mut app = in_shop();
        show(
            &mut app,
            vec![ask(7, "shop", "cargo test", &["cargo test"])],
        );
        app
    };
    let mut app = asked();
    press(&mut app, KeyCode::BackTab);
    assert!(app.asks.picked(7).is_some() && !app.prompt_off, "it picks");

    let mut app = asked();
    app.put_keys(Focus::Navigating);
    press(&mut app, KeyCode::BackTab);
    assert!(app.asks.picked(7).is_none() && !app.prompt_shown());

    // Hidden, the composer is there for the command you edit.
    let mut app = asked();
    app.prompt_off = true;
    press(&mut app, KeyCode::Char('e'));
    let editing = (Focus::Typing, ComposerMode::AskEdit(7));
    assert_eq!((app.focus(), app.composer_mode()), editing);
    assert!(composer_area(&app, 80, 24).is_some());
    press(&mut app, KeyCode::BackTab);
    assert_eq!((app.focus(), app.composer_mode()), editing, "the keys stay");
    assert!(app.prompt_shown());
}

/// A draft holds an ask's card back in the chat, hidden as well as shown, so
/// that no letter of it answers. The header still counts the ask.
#[test]
fn a_hidden_draft_holds_an_asks_card_back_until_its_sent_or_cleared() {
    use crate::tui::keys::asks::tests::{ask, show};
    let mut app = in_shop();
    type_text(&mut app, "look");
    press(&mut app, KeyCode::BackTab);
    show(
        &mut app,
        vec![ask(7, "shop", "cargo test", &["cargo test"])],
    );
    assert!(app.card().is_none() && !app.prompt_shown());
    assert_eq!(app.waiting(), 1);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "y");
    assert_eq!(app.composer.text(), "looky", "yours to go on with");
    assert!(app.prompt_shown());
    for _ in 0.."looky".len() {
        press(&mut app, KeyCode::Backspace);
    }
    assert_eq!(app.card().map(|ask| ask.id), Some(7));
}

/// The form that makes the first factory stands in the chat's place, prompt
/// and all: there's nothing to hide, and `⇧tab` is the form's.
#[test]
fn without_a_factory_shift_tab_hides_nothing() {
    use crate::tui::new_factory::tests::asked;
    let mut app = asked();
    press(&mut app, KeyCode::BackTab);
    assert!(!app.prompt_off);
    press(&mut app, KeyCode::Esc);
    assert!(app.out_of_the_page());
    press(&mut app, KeyCode::BackTab);
    assert!(!app.prompt_off && !hint_line(&app).contains("⇧tab"));
}
