//! First launch's form: nothing is read before your yes, the list ticks,
//! narrows and adds only what you see, and a check's reply changes only
//! the bot it was for.

use super::*;
use crate::tui::app::{Msg, Screen};
use crate::tui::keys::tests::{press, type_text, with_bots};
use std::time::Duration;

fn bot(id: &str, ticked: bool) -> StarterBot {
    StarterBot {
        id: id.into(),
        name: id.into(),
        job: format!("{id}'s job"),
        permissions: "asks before commands".into(),
        bot_toml: format!("[bot]\nid = \"{id}\"\n"),
        ticked,
        why: (!ticked).then(|| "add later if the codebase grows".into()),
        refused: Vec::new(),
    }
}

fn suggestions(folder: Option<&str>) -> StarterSuggestions {
    StarterSuggestions {
        folder: folder.map(Into::into),
        found: None,
        unread: None,
        bots: vec![
            bot("product-owner", true),
            bot("developer", true),
            bot("architect", false),
        ],
    }
}

/// The calls the effects make.
fn calls(effects: &[Effect]) -> Vec<StarterCall> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Request(Request::Starter(call)) => Some(call.clone()),
            _ => None,
        })
        .collect()
}

fn suggest(read: bool, answer: &str) -> StarterCall {
    StarterCall::Suggest {
        read,
        answer: answer.into(),
    }
}

fn reply(app: &mut App, call: StarterCall, s: StarterSuggestions) -> Vec<Effect> {
    app.update(Msg::Starter(StarterMsg::Suggested(call, Box::new(s))))
}

/// Seen long enough to take keys.
pub(crate) fn settle(app: &mut App) {
    if let Some(form) = app.launch.as_mut() {
        form.drawn = None;
    }
    let long_ago = CARD_SETTLE + Duration::from_millis(1);
    app.drawn(Instant::now().checked_sub(long_ago).expect("long ago"));
}

fn step(app: &App) -> Step {
    app.launch.as_ref().expect("the form").step
}

/// A factory with no bots, its form asking whether to read `/code/shop`.
pub(crate) fn asking() -> App {
    let mut app = App::default();
    app.update(Msg::Resized {
        width: 120,
        height: 40,
    });
    let opened = app.update(Msg::Bots(Vec::new()));
    assert_eq!(calls(&opened), [suggest(false, "")]);
    reply(
        &mut app,
        suggest(false, ""),
        suggestions(Some("/code/shop")),
    );
    settle(&mut app);
    app
}

/// Past the question, writing the answer.
pub(crate) fn answering() -> App {
    let mut app = asking();
    assert!(calls(&press(&mut app, KeyCode::Char('n'))).is_empty());
    assert_eq!(step(&app), Step::Answering);
    app
}

/// The list, seen.
pub(crate) fn picking() -> App {
    let mut app = answering();
    type_text(&mut app, "features");
    let asked = press(&mut app, KeyCode::Enter);
    assert_eq!(calls(&asked), [suggest(false, "features")]);
    reply(&mut app, suggest(false, "features"), suggestions(None));
    settle(&mut app);
    assert_eq!(step(&app), Step::Picking);
    app
}

#[test]
fn nothing_is_read_before_your_yes_nor_after_a_no() {
    // No: nothing asks for a read, then or with your answer.
    let mut app = answering();
    type_text(&mut app, "tests/and !more");
    assert_eq!(app.launch.as_ref().unwrap().answer, "tests/and !more");
    let asked = calls(&press(&mut app, KeyCode::Enter));
    assert_eq!(asked, [suggest(false, "tests/and !more")]);

    // Yes: read, then read with your answer.
    let mut app = asking();
    assert_eq!(
        calls(&press(&mut app, KeyCode::Char('y'))),
        [suggest(true, "")]
    );
    let mut read = suggestions(Some("/code/shop"));
    read.found = Some("a Rust project".into());
    reply(&mut app, suggest(true, ""), read);
    let form = app.launch.as_ref().unwrap();
    assert_eq!(
        (form.step, form.found.as_deref()),
        (Step::Answering, Some("a Rust project"))
    );
    type_text(&mut app, "x");
    assert_eq!(
        calls(&press(&mut app, KeyCode::Enter)),
        [suggest(true, "x")]
    );
}

/// A key pressed as the question appears answers nothing.
#[test]
fn the_question_takes_no_key_until_seen() {
    let mut app = asking();
    app.launch.as_mut().unwrap().drawn = Some(Instant::now());
    assert!(calls(&press(&mut app, KeyCode::Char('y'))).is_empty());
    assert_eq!(step(&app), Step::Asking);
}

#[test]
fn it_opens_by_itself_once_and_only_with_no_bots() {
    let mut app = with_bots();
    assert!(calls(&app.update(Msg::Bots(app.bots.clone()))).is_empty());
    let mut app = asking();
    press(&mut app, KeyCode::Esc);
    assert!(app.launch.is_none());
    assert!(calls(&app.update(Msg::Bots(Vec::new()))).is_empty());
    // /starter brings it back.
    type_text(&mut app, "/starter");
    assert_eq!(
        calls(&press(&mut app, KeyCode::Enter)),
        [suggest(false, "")]
    );
    assert_eq!(app.screen, Screen::Chat);
}

#[test]
fn the_ticked_bots_are_added_as_you_narrowed_them() {
    let mut app = picking();
    // architect starts unticked; tick it, untick developer.
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char(' '));

    // p opens product-owner's bot.toml; a narrowing is checked, and adds
    // wait for it.
    press(&mut app, KeyCode::Up);
    let opened = press(&mut app, KeyCode::Char('p'));
    let [Effect::Edit(Editing::Starter { bot, text })] = opened.as_slice() else {
        panic!("{opened:?}");
    };
    assert_eq!(
        (bot.as_str(), text.as_str()),
        ("product-owner", "[bot]\nid = \"product-owner\"\n")
    );
    let mine = format!("{text}# mine\n");
    let check = app.starter_narrowed(bot, mine.clone());
    let want = StarterCall::Check {
        bot: "product-owner".into(),
        text: mine.clone(),
    };
    assert_eq!(check, Some(Request::Starter(want.clone())));
    assert!(
        calls(&press(&mut app, KeyCode::Enter)).is_empty(),
        "held while checked"
    );

    // forged's reply says every bot; only the one checked is taken, and
    // only what it may do.
    let mut checked = suggestions(None);
    checked.bots[0].permissions = "reads files only".into();
    for b in &mut checked.bots {
        b.ticked = !b.ticked;
        b.why = Some("changed".into());
    }
    checked.bots[1].permissions = "changed".into();
    checked.bots[1].refused = vec!["changed".into()];
    reply(&mut app, want, checked);
    let form = app.launch.as_ref().unwrap();
    let ticks: Vec<bool> = form.picks.iter().map(|p| p.ticked).collect();
    assert_eq!(ticks, [true, false, true], "a check changes no tick");
    assert_eq!(form.picks[0].bot.permissions, "reads files only");
    assert_eq!(form.picks[0].bot.why, None);
    assert_eq!(form.picks[1].bot.permissions, "asks before commands");
    assert!(form.picks[1].bot.refused.is_empty());

    let added = calls(&press(&mut app, KeyCode::Enter));
    let narrowed = BTreeMap::from([("product-owner".to_string(), mine)]);
    assert_eq!(
        added,
        [StarterCall::Add {
            bots: vec!["product-owner".into(), "architect".into()],
            narrowed,
        }]
    );
    assert_eq!(step(&app), Step::Adding);
    // Sent: esc can't take it back.
    press(&mut app, KeyCode::Esc);
    assert!(app.launch.is_some());

    let done = StarterAdded {
        bots: vec!["product-owner".into(), "architect".into()],
        files: Vec::new(),
    };
    let after = app.update(Msg::Starter(StarterMsg::Added(done)));
    assert!(app.launch.is_none());
    assert!(after.contains(&Effect::Request(Request::LoadBots)));
    let said = &app.entries().last().expect("a note").text;
    assert!(
        said.starts_with("Added product-owner, architect."),
        "{said}"
    );
}

/// A narrowing forged doesn't take holds the add, says why under the bot,
/// and `p` opens what you wrote; an untickled bot's narrowing isn't sent.
#[test]
fn a_narrowing_not_taken_holds_the_add_and_is_yours_to_edit() {
    let mut app = picking();
    let mine = "[bot]\nid = \"developer\"\nwider\n".to_string();
    press(&mut app, KeyCode::Down);
    let call = app.starter_narrowed("developer", mine.clone()).unwrap();
    let Request::Starter(call) = call else {
        panic!()
    };
    app.update(Msg::Starter(StarterMsg::Failed(
        call,
        "developer: wider".into(),
    )));
    let form = app.launch.as_ref().unwrap();
    assert_eq!(form.picks[1].bot.refused, ["developer: wider"]);
    assert!(form.held().is_some());
    assert!(calls(&press(&mut app, KeyCode::Enter)).is_empty());
    let reopened = press(&mut app, KeyCode::Char('p'));
    assert!(
        matches!(reopened.as_slice(), [Effect::Edit(Editing::Starter { text, .. })] if *text == mine)
    );
    let screen = crate::tui::view::tests::screen(&app, 120, 40);
    assert!(screen.contains("your change isn't taken"), "{screen}");
    let held = "Nothing to add yet: developer's permissions aren't taken: p.";
    assert!(screen.contains(held), "{screen}");

    // Unticked, it isn't added, nor its narrowing sent.
    press(&mut app, KeyCode::Char(' '));
    let added = calls(&press(&mut app, KeyCode::Enter));
    assert_eq!(
        added,
        [StarterCall::Add {
            bots: vec!["product-owner".into()],
            narrowed: BTreeMap::new(),
        }]
    );
}

/// A reply about a narrowing you've since changed is old news.
#[test]
fn a_check_of_an_older_narrowing_changes_nothing() {
    let mut app = picking();
    app.starter_narrowed("developer", "one".into());
    app.starter_narrowed("developer", "two".into());
    let mut old = suggestions(None);
    old.bots[1].refused = vec!["no".into()];
    let one = StarterCall::Check {
        bot: "developer".into(),
        text: "one".into(),
    };
    reply(&mut app, one.clone(), old);
    app.update(Msg::Starter(StarterMsg::Failed(one, "no".into())));
    let pick = &app.launch.as_ref().unwrap().picks[1];
    assert!(pick.checking && pick.bot.refused.is_empty());
}

#[test]
fn an_add_refused_keeps_the_list_and_says_why() {
    let mut app = picking();
    let call = calls(&press(&mut app, KeyCode::Enter)).remove(0);
    app.update(Msg::Starter(StarterMsg::Failed(
        call,
        "the factory can't be used".into(),
    )));
    let form = app.launch.as_ref().unwrap();
    assert_eq!(form.step, Step::Picking);
    assert_eq!(form.refused.as_deref(), Some("the factory can't be used"));
}

/// Opened with /starter where bots are: those can't be ticked again.
#[test]
fn a_bot_the_factory_has_cant_be_ticked() {
    let mut app = with_bots();
    app.update(Msg::Resized {
        width: 120,
        height: 40,
    });
    type_text(&mut app, "/starter");
    press(&mut app, KeyCode::Enter);
    reply(&mut app, suggest(false, ""), suggestions(None));
    press(&mut app, KeyCode::Enter);
    reply(&mut app, suggest(false, ""), suggestions(None));
    settle(&mut app);
    let form = app.launch.as_ref().unwrap();
    assert_eq!(form.step, Step::Picking);
    assert!(!form.picks[0].ticked);
    let screen = crate::tui::view::tests::screen(&app, 120, 40);
    assert!(
        screen.contains("Forge's starter bots, for this factory."),
        "{screen}"
    );
    assert!(!screen.contains("no bots yet"), "{screen}");
    press(&mut app, KeyCode::Char(' '));
    assert!(!app.launch.as_ref().unwrap().picks[0].ticked);
    assert!(press(&mut app, KeyCode::Char('p')).is_empty());
    assert_eq!(app.starter_narrowed("product-owner", "x".into()), None);
    // One it doesn't have is yours to tick.
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char(' '));
    assert!(app.launch.as_ref().unwrap().picks[2].ticked);
}

/// As docs/design/Launch.html draws it.
#[test]
fn the_list_shows_each_bot_ticked_or_why_not() {
    let app = picking();
    let screen = crate::tui::view::tests::screen(&app, 120, 40);
    for want in [
        "Welcome. This factory has no bots yet.",
        "May I read the repo in /code/shop?",
        "you: features",
        "I suggest 2 bots.",
        "› [x] product-owner  product-owner's job · asks before commands",
        "  [x] developer  developer's job · asks before commands",
        "  [ ] architect  add later if the codebase grows",
    ] {
        assert!(screen.contains(want), "{want}:\n{screen}");
    }
}
