//! First launch's form: nothing is read before your yes, the list ticks,
//! narrows and adds only what you see, and a check's reply changes only
//! the bot it was for.

use super::*;
use crate::tui::app::tests::message;
use crate::tui::app::{Msg, Screen};
use crate::tui::install::TemplateCall;
use crate::tui::keys::tests::{press, type_text, with_bots};
use crate::tui::messages::Page;
use crate::tui::project::tests::resize;
use crate::tui::projects::tests::{listed, shop};
use crate::tui::settling::CARD_HEIGHT;
use crate::tui::view::tests::screen;
use forge_proto::MessageInfo;
use ratatui::crossterm::event::KeyModifiers;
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
            bot("lead", true),
            bot("qa", true),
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

/// A suggestion asked for; with `read`, of `/code/shop`, which you said
/// yes to.
fn suggest(read: bool, answer: &str) -> StarterCall {
    StarterCall::Suggest {
        yes: read.then(|| "/code/shop".into()),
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

/// The factory's bots, loaded: Travis, who leads, and nobody else.
pub(crate) fn travis_alone() -> Msg {
    let mut lead = with_bots().bots.remove(0);
    lead.name = "Travis".into();
    Msg::Bots(vec![lead])
}

/// The lead's chat, loaded with `said` in it.
pub(crate) fn chat(said: Vec<MessageInfo>) -> Msg {
    Msg::History {
        channel: "all".into(),
        page: Page::new(said),
    }
}

/// A factory where Travis is alone and nothing has been said, and what
/// loading that asked for.
fn new_factory() -> (App, Vec<StarterCall>) {
    let mut app = App::default();
    app.update(Msg::Resized {
        width: 120,
        height: 40,
    });
    app.update(travis_alone());
    app.update(listed(vec![shop(&[])]));
    let opened = app.update(chat(Vec::new()));
    (app, calls(&opened))
}

/// A factory where Travis is alone, its form asking whether to read
/// `/code/shop`.
pub(crate) fn asking() -> App {
    let (mut app, opened) = new_factory();
    assert_eq!(opened, [suggest(false, "")]);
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

/// As in an ask: `⏎` answers nothing until the arrows have picked, and
/// then gives what's lit.
#[test]
fn the_arrows_pick_an_answer_and_enter_gives_it() {
    let mut app = asking();
    assert_eq!(press(&mut app, KeyCode::Enter), [], "nothing picked");
    assert_eq!(step(&app), Step::Asking);
    press(&mut app, KeyCode::Down);
    let text = screen(&app, 108, 40);
    assert!(text.contains("› y  yes, read it"), "{text}");
    assert!(text.contains("⏎ give it"), "{text}");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert!(screen(&app, 108, 40).contains("› n  no, go on without it"));
    press(&mut app, KeyCode::Up);
    let asked = calls(&press(&mut app, KeyCode::Enter));
    assert_eq!(asked, [suggest(true, "")]);

    let mut app = asking();
    press(&mut app, KeyCode::Up);
    assert_eq!(calls(&press(&mut app, KeyCode::Enter)), [], "not read");
    assert_eq!(step(&app), Step::Answering);
}

#[test]
fn your_answer_is_edited_where_the_cursor_is() {
    let mut app = answering();
    type_text(&mut app, "ests");
    press(&mut app, KeyCode::Home);
    type_text(&mut app, "t");
    press(&mut app, KeyCode::End);
    type_text(&mut app, "!");
    let asked = calls(&press(&mut app, KeyCode::Enter));
    assert_eq!(asked, [suggest(false, "tests!")]);
}

#[test]
fn nothing_is_read_before_your_yes_nor_after_a_no() {
    // No: nothing asks for a read, then or with your answer.
    let mut app = answering();
    type_text(&mut app, "tests/and !more");
    assert_eq!(
        app.launch.as_ref().unwrap().answer.text(),
        "tests/and !more"
    );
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

/// It opens whichever of the three comes last, and never before all have.
#[test]
fn it_opens_once_the_lead_is_known_to_be_alone_and_unspoken_to() {
    let load: [fn() -> Msg; 3] = [
        travis_alone,
        || listed(vec![shop(&[])]),
        || chat(Vec::new()),
    ];
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0], [0, 2, 1]] {
        let mut app = App::default();
        let opened = order.map(|at| calls(&app.update(load[at]())).len());
        assert_eq!(opened, [0, 0, 1], "{order:?}");
    }
}

#[test]
fn it_stays_away_where_somebody_has_spoken_or_another_bot_is() {
    let opens = |bots: Msg, said: Vec<MessageInfo>| {
        let mut app = App::default();
        app.update(listed(vec![shop(&[])]));
        app.update(chat(said));
        calls(&app.update(bots)).len()
    };
    let said = |author, kind| vec![message(1, "all", author, kind, "hello")];
    assert_eq!(opens(travis_alone(), said("forge", "forge")), 1);
    assert_eq!(opens(travis_alone(), said("you", "you")), 0);
    assert_eq!(opens(travis_alone(), said("lead", "bot")), 0);
    assert_eq!(opens(Msg::Bots(with_bots().bots), Vec::new()), 0);
    let without_the_lead = with_bots().bots.split_off(1);
    assert_eq!(opens(Msg::Bots(without_the_lead), Vec::new()), 0);
}

/// Travis answers what you write to him, so the form is over then.
#[test]
fn a_message_to_the_lead_closes_it_but_not_while_bots_are_added() {
    let write = |app: &mut App| {
        app.composer = "hello".into();
        press(app, KeyCode::Enter)
    };
    let mut app = asking();
    let sent = write(&mut app);
    assert!(matches!(
        sent.as_slice(),
        [Effect::Request(Request::Post(_))]
    ));
    assert!(app.launch.is_none());
    let said = &app.entries().last().expect("a note").text;
    assert!(said.starts_with("No bots were added."), "{said}");

    let mut app = picking();
    press(&mut app, KeyCode::Enter);
    assert_eq!(step(&app), Step::Adding);
    write(&mut app);
    assert_eq!(step(&app), Step::Adding);
}

#[test]
fn it_opens_by_itself_once() {
    let mut app = asking();
    press(&mut app, KeyCode::Esc);
    assert!(app.launch.is_none());
    assert!(calls(&app.update(travis_alone())).is_empty());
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

    // p opens qa's bot.toml; a narrowing is checked, and adds
    // wait for it.
    press(&mut app, KeyCode::Up);
    let opened = press(&mut app, KeyCode::Char('p'));
    let [Effect::Edit(Editing::Starter { bot, text })] = opened.as_slice() else {
        panic!("{opened:?}");
    };
    assert_eq!(
        (bot.as_str(), text.as_str()),
        ("qa", "[bot]\nid = \"qa\"\n")
    );
    let mine = format!("{text}# mine\n");
    let check = app.starter_narrowed(bot, mine.clone());
    let want = StarterCall::Check {
        bot: "qa".into(),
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
    checked.bots[1].permissions = "reads files only".into();
    for b in &mut checked.bots {
        b.ticked = !b.ticked;
        b.why = Some("changed".into());
    }
    checked.bots[2].permissions = "changed".into();
    checked.bots[2].refused = vec!["changed".into()];
    reply(&mut app, want, checked);
    let form = app.launch.as_ref().unwrap();
    let ticks: Vec<bool> = form.picks.iter().map(|p| p.ticked).collect();
    assert_eq!(ticks, [true, false, true], "a check changes no tick");
    assert_eq!(form.picks[0].bot.permissions, "reads files only");
    assert_eq!(form.picks[0].bot.why, None);
    assert_eq!(form.picks[1].bot.permissions, "asks before commands");
    assert!(form.picks[1].bot.refused.is_empty());

    let added = calls(&press(&mut app, KeyCode::Enter));
    let narrowed = BTreeMap::from([("qa".to_string(), mine)]);
    assert_eq!(
        added,
        [StarterCall::Add {
            bots: vec!["qa".into(), "architect".into()],
            narrowed,
        }]
    );
    assert_eq!(step(&app), Step::Adding);
    // Sent: esc can't take it back, nor bots that load meanwhile.
    press(&mut app, KeyCode::Esc);
    app.update(Msg::Bots(with_bots().bots));
    assert_eq!(step(&app), Step::Adding);

    let done = StarterAdded {
        bots: vec!["qa".into(), "architect".into()],
        files: Vec::new(),
        setups: vec!["architect".into()],
    };
    let after = app.update(Msg::Starter(StarterMsg::Added(done)));
    assert!(app.launch.is_none());
    assert!(after.contains(&Effect::Request(Request::LoadBots)));
    let said = &app.entries().last().expect("a note").text;
    assert!(said.starts_with("Added qa, architect."), "{said}");
    // A setup that waits is named, and how to start it, never started.
    assert!(
        said.ends_with("`/setup architect` starts it when you're ready."),
        "{said}"
    );
    assert!(
        !after
            .iter()
            .any(|e| matches!(e, Effect::Request(Request::Setup(_))))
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
    let shown = screen(&app, 120, 40);
    assert!(shown.contains("your change isn't taken"), "{shown}");
    let held = "Nothing to add yet: developer's permissions aren't taken: p.";
    assert!(shown.contains(held), "{shown}");

    // Unticked, it isn't added, nor its narrowing sent.
    press(&mut app, KeyCode::Char(' '));
    let added = calls(&press(&mut app, KeyCode::Enter));
    assert_eq!(
        added,
        [StarterCall::Add {
            bots: vec!["qa".into()],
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
    old.bots[2].refused = vec!["no".into()];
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
    let mut suggested = suggestions(None);
    suggested.bots.retain(|bot| bot.id != "qa");
    reply(&mut app, suggest(false, ""), suggested);
    settle(&mut app);
    let form = app.launch.as_ref().unwrap();
    assert_eq!(form.step, Step::Picking);
    assert!(!form.picks[0].ticked);
    let shown = screen(&app, 120, 40);
    assert!(
        shown.contains("Forge's starter bots, for this factory."),
        "{shown}"
    );
    assert!(shown.contains("I suggest no more bots."), "{shown}");
    // Its bots loading again leave it be: it was opened with them.
    app.update(Msg::Bots(with_bots().bots));
    assert!(app.launch.is_some());
    assert!(!shown.contains("Welcome to Forge"), "{shown}");
    press(&mut app, KeyCode::Char(' '));
    assert!(!app.launch.as_ref().unwrap().picks[0].ticked);
    assert!(press(&mut app, KeyCode::Char('p')).is_empty());
    assert_eq!(app.starter_narrowed("lead", "x".into()), None);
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
    let shown = screen(&app, 120, 40);
    for want in [
        "Welcome to Forge",
        "May I read the repo in /code/shop?",
        "you: features",
        "I suggest 2 bots.",
        "lead leads it, and is here already",
        "› [x] qa  qa's job · asks before commands",
        "  [x] developer  developer's job · asks before commands",
        "  [ ] architect  add later if the codebase grows",
    ] {
        let flat = crate::tui::view::tests::flat(&shown);
        assert!(
            shown.contains(want) || flat.contains(want),
            "{want}:\n{shown}"
        );
    }
    assert!(!shown.contains("] lead"), "he's no pick:\n{shown}");
}

/// Every row of it starts on the text's edge, and the lead's name has a
/// line of its own.
#[test]
fn the_welcome_is_set_flush() {
    // Wide enough that no row of it wraps.
    let mut app = asking();
    resize(&mut app, (100, 30));
    let shown = screen(&app, 100, 30);
    let rows: Vec<&str> = shown.lines().map(str::trim_end).collect();
    let at = rows
        .iter()
        .position(|row| row.ends_with("Welcome to Forge"));
    let at = at.unwrap_or_else(|| panic!("no welcome:\n{shown}"));
    let edge = rows[at].strip_suffix("Welcome to Forge").expect("its edge");
    let welcome = [
        "A team of AI bots that builds, tests, reviews and repairs your software.",
        "lead leads it, and is here already.",
        "Answer two questions, and I suggest others.",
    ];
    let welcome = welcome.map(|row| format!("{edge}{row}"));
    assert_eq!(rows[at + 1..=at + welcome.len()], welcome, "{shown}");
}

/// `/install` is offered beside the form: what you type for it is the
/// composer's, never the form's keys, and a template installed closes it.
#[test]
fn a_command_typed_over_the_form_is_the_composers() {
    for fixture in [asking, picking] {
        let mut app = fixture();
        let before = app.launch.clone().expect("the form");
        let mut sent = Vec::new();
        for c in "/install /repo".chars() {
            sent.extend(press(&mut app, KeyCode::Char(c)));
        }
        assert!(sent.is_empty(), "{sent:?}");
        let form = app.launch.as_ref().expect("still there");
        assert_eq!((form.step, form.read), (before.step, before.read));
        assert_eq!(form.picks, before.picks);
        let asked = press(&mut app, KeyCode::Enter);
        assert!(
            matches!(
                asked.as_slice(),
                [Effect::Request(Request::Template(TemplateCall::Preview(_)))]
            ),
            "{asked:?}"
        );
    }
    // Installed, the factory has bots: the form has nothing left to ask.
    let mut app = asking();
    app.update(Msg::Bots(with_bots().bots));
    assert!(app.launch.is_none());
    let said = &app.entries().last().expect("a note").text;
    assert!(said.contains("/starter"), "{said}");
}

/// An ask that comes while the form is on screen was never seen, so it takes
/// no key until it has been on screen once the form is gone.
#[test]
fn an_ask_that_came_behind_the_form_waits_to_be_seen() {
    use crate::tui::keys::asks::tests::ask;
    use crate::tui::keys::tests::{in_shop, type_text};
    let mut app = in_shop();
    app.update(Msg::Resized {
        width: 120,
        height: 40,
    });
    type_text(&mut app, "/starter");
    press(&mut app, KeyCode::Enter);
    assert!(app.launch.is_some());
    app.update(Msg::Asks(vec![ask(3, "shop", "cargo test", &["x"])]));
    settle(&mut app);
    assert!(app.card().is_none());
    press(&mut app, KeyCode::Esc);
    app.open("shop");
    assert!(app.card().is_some());
    assert_eq!(app.live_card(), None, "not seen yet");
}

/// In a terminal too short for a card the form never settles: keys are
/// the composer's, and nothing ticks for it.
#[test]
fn a_form_too_short_to_settle_takes_no_keys() {
    let mut app = asking();
    app.launch.as_mut().unwrap().drawn = Some(Instant::now());
    assert!(app.animating(), "it settles");
    settle(&mut app);
    assert!(!app.animating(), "settled");

    let mut app = asking();
    app.update(Msg::Resized {
        width: 90,
        height: CARD_HEIGHT - 1,
    });
    settle(&mut app);
    assert!(!app.animating());
    assert!(calls(&press(&mut app, KeyCode::Char('y'))).is_empty());
    assert_eq!(step(&app), Step::Asking);
    assert_eq!(app.composer.text(), "y");
}

/// A paste is your answer's while you write it, never the form's keys.
#[test]
fn a_paste_is_the_answers_and_never_keys() {
    let mut app = answering();
    assert!(app.paste("csv\nexport").is_empty());
    let ctrl = KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL);
    app.key(ctrl);
    assert_eq!(app.launch.as_ref().unwrap().answer.text(), "csv export");

    let mut app = asking();
    assert!(app.paste("y").is_empty());
    assert_eq!(step(&app), Step::Asking);
    assert_eq!(app.composer.text(), "");
    // Not yet seen, it lets the paste by to the composer.
    app.launch.as_mut().unwrap().drawn = Some(Instant::now());
    app.paste("y");
    assert_eq!((step(&app), app.composer.text()), (Step::Asking, "y"));
}

/// The starter's nine, listed in an 80x24 terminal, `at` selected.
fn nine_at(at: usize) -> App {
    let mut app = answering();
    app.update(Msg::Resized {
        width: 80,
        height: 24,
    });
    press(&mut app, KeyCode::Enter);
    let mut s = suggestions(None);
    s.bots = (0..9).map(|i| bot(&format!("bot-{i}"), true)).collect();
    reply(&mut app, suggest(false, ""), s);
    settle(&mut app);
    for _ in 0..at {
        press(&mut app, KeyCode::Down);
    }
    app
}

/// However the list scrolls, why `⏎` adds nothing stays in sight, as does
/// the bot selected, and a row says there are more.
#[test]
fn why_nothing_is_added_stays_in_sight() {
    let mut app = nine_at(2);
    let call = app.starter_narrowed("bot-1", "wider".into()).expect("sent");
    let Request::Starter(call) = call else {
        panic!("{call:?}");
    };
    app.update(Msg::Starter(StarterMsg::Failed(
        call,
        "bot-1: wider".into(),
    )));
    let shown = screen(&app, 80, 20);
    let flat = crate::tui::view::tests::flat(&shown);
    for want in [
        "Nothing to add yet: bot-1's permissions aren't taken: p.",
        "› [x] bot-2",
        "more rows",
    ] {
        assert!(flat.contains(want), "{want}:\n{shown}");
    }
    assert!(!flat.contains("[x] bot-8"), "it scrolled:\n{shown}");

    let mut app = nine_at(2);
    let call = calls(&press(&mut app, KeyCode::Enter)).remove(0);
    let why = "the factory wouldn't load with them; nothing was written";
    app.update(Msg::Starter(StarterMsg::Failed(call, why.into())));
    let shown = screen(&app, 80, 20);
    let flat = crate::tui::view::tests::flat(&shown);
    assert!(flat.contains(why), "{shown}");
    assert!(shown.contains("› [x] bot-2"), "{shown}");
    assert!(!flat.contains("[x] bot-8"), "it scrolled:\n{shown}");
}

/// The composer says the form has the keys, and no second prompt waits.
#[test]
fn the_composer_points_at_the_form() {
    let says = |app: &App, want: &str| {
        let shown = screen(app, 120, 40);
        assert!(shown.contains(want), "{want}:\n{shown}");
        assert!(!shown.contains("for something"), "{shown}");
    };
    says(&asking(), "Answer Forge above: y or n");
    says(&answering(), "Write your answer above");
    says(&picking(), "Pick the bots above");
}

/// A folder forged wouldn't read isn't asked about: Forge says why, and
/// asks what the bots should help with.
#[test]
fn a_folder_forge_wont_read_isnt_asked_about() {
    let (mut app, _) = new_factory();
    let mut s = suggestions(Some("/Users/you"));
    s.unread = Some("/Users/you isn't a project's folder, so I read nothing".into());
    reply(&mut app, suggest(false, ""), s);
    assert_eq!(step(&app), Step::Answering);
    let screen = crate::tui::view::tests::flat(&screen(&app, 120, 40));
    assert!(!screen.contains("May I read"), "{screen}");
    assert!(
        screen.contains("isn't a project's folder, so I read nothing."),
        "{screen}"
    );
    type_text(&mut app, "x");
    assert_eq!(
        calls(&press(&mut app, KeyCode::Enter)),
        [suggest(false, "x")]
    );
}
