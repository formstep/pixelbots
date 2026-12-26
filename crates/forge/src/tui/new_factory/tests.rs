use super::*;
use crate::tui::app::Msg;
use crate::tui::app::tests::message;
use crate::tui::first_launch::tests as launch;
use crate::tui::keys::tests::{press, type_text};
use crate::tui::projects::tests::{listed, shop};
use crate::tui::view::tests::screen;

/// Forge started in `/Users/erik/code/shop`, a Git checkout, with no
/// factory yet.
pub fn asked() -> App {
    let mut app = App::default();
    app.update(Msg::NoFactory(in_shop()));
    app
}

/// On the factory's folder, one `⏎` from making it.
pub fn naming() -> App {
    let mut app = asked();
    press(&mut app, KeyCode::Enter);
    app
}

pub fn in_shop() -> Here {
    Here {
        folder: "/Users/erik/code/shop/src".into(),
        home: Some("/Users/erik".into()),
        checkout: Some("/Users/erik/code/shop".into()),
    }
}

fn connected() -> Msg {
    Msg::Connected {
        daemon: "1".into(),
        factory: "shop".into(),
    }
}

fn form(app: &App) -> &NewFactory {
    app.new_factory.as_ref().expect("the form")
}

#[test]
fn it_suggests_the_checkout_youre_in_and_a_factory_named_after_it() {
    let mut app = asked();
    let text = screen(&app, 108, 40);
    for said in [
        "Welcome to Forge",
        "▌ ~/code/shop",
        "▌ ~/factories/shop",
        "⏎ next",
    ] {
        assert!(text.contains(said), "{said:?} in {text}");
    }
    press(&mut app, KeyCode::Enter);
    assert!(screen(&app, 108, 40).contains("⏎ make the factory"));
    let asked = press(&mut app, KeyCode::Enter);
    let plan = Plan {
        factory: "/Users/erik/factories/shop".into(),
        project: Some("/Users/erik/code/shop".into()),
    };
    assert_eq!(asked, [Effect::Request(Request::NewFactory(plan))]);
    assert!(screen(&app, 108, 40).contains("Making it…"));
    assert_eq!(press(&mut app, KeyCode::Enter), [], "asked once");
}

#[test]
fn the_factorys_folder_follows_your_codes_name_until_you_write_your_own() {
    let mut app = App::default();
    let here = Here {
        checkout: None,
        ..in_shop()
    };
    app.update(Msg::NoFactory(here));
    assert_eq!(form(&app).project.text(), "", "no checkout to suggest");
    assert_eq!(form(&app).factory.text(), "~/factories/my-factory");
    type_text(&mut app, "/code/Web App");
    assert_eq!(form(&app).factory.text(), "~/factories/web-app");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "s");
    press(&mut app, KeyCode::Up);
    type_text(&mut app, "s");
    assert_eq!(form(&app).project.text(), "/code/Web Apps");
    assert_eq!(form(&app).factory.text(), "~/factories/web-apps", "yours");
    // forged says there's none on each try; what you wrote stays.
    app.update(Msg::NoFactory(in_shop()));
    assert_eq!(form(&app).project.text(), "/code/Web Apps");
}

#[test]
fn a_paste_goes_into_the_field_youre_in_on_one_line() {
    let mut app = asked();
    press(&mut app, KeyCode::Tab);
    crate::tui::keys::tests::ctrl(&mut app, 'u');
    app.paste("~/teams/acme\n");
    assert_eq!(form(&app).factory.text(), "~/teams/acme");
    assert_eq!(form(&app).project.text(), "~/code/shop");
    assert_eq!(app.composer.text(), "");
}

#[test]
fn what_forged_wont_do_is_said_in_the_field_to_put_right() {
    let mut app = asked();
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let why = "There's no folder ~/code/shop.";
    app.update(Msg::FactoryMade(Made::Refused(Field::Project, why.into())));
    assert!(screen(&app, 80, 24).contains(why));
    assert_eq!(
        (form(&app).field, form(&app).stage),
        (Field::Project, Stage::Asking)
    );
    type_text(&mut app, "2");
    assert!(!screen(&app, 80, 24).contains(why), "you're on it");

    press(&mut app, KeyCode::Tab);
    crate::tui::keys::tests::ctrl(&mut app, 'u');
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert!(screen(&app, 80, 24).contains("The factory needs a folder."));
}

/// The factory opens on the runtime's next try, which may come before
/// forged's answer has: the bots are suggested once, after both.
#[test]
fn the_bots_are_suggested_once_the_factory_and_its_code_are_there() {
    let suggests = |effects: &[Effect]| {
        let starter = |e: &&Effect| matches!(e, Effect::Request(Request::Starter(_)));
        effects.iter().filter(starter).count()
    };
    let load = |app: &mut App| {
        app.update(listed(vec![shop(&[])]));
        app.update(launch::chat(Vec::new()));
        app.update(launch::travis_alone())
    };
    let making = || {
        let mut app = asked();
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Enter);
        app
    };
    let mut app = making();
    assert_eq!(suggests(&app.update(Msg::FactoryMade(Made::All))), 0);
    app.update(connected());
    assert!(app.new_factory.is_none());
    assert_eq!(suggests(&load(&mut app)), 1);

    let mut app = making();
    app.update(connected());
    assert_eq!(suggests(&load(&mut app)), 0, "not yet");
    assert_eq!(suggests(&app.update(Msg::FactoryMade(Made::All))), 1);
    assert_eq!(suggests(&load(&mut app)), 0, "once");
}

/// A factory made elsewhere meanwhile opens, and the form is gone with
/// what's in it.
#[test]
fn a_factory_made_elsewhere_opens_in_its_place() {
    let mut app = asked();
    app.update(connected());
    assert!(app.new_factory.is_none());
    app.update(crate::tui::app::tests::posted(
        1,
        &message(1, "all", "you", "you", "hello"),
    ));
    assert!(screen(&app, 80, 24).contains("hello"));
}

/// And so is one it couldn't make, once another is open: a refusal is said
/// in the chat, not in a form over it.
#[test]
fn a_factory_refused_after_another_opened_leaves_the_chat() {
    let mut app = asked();
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    app.update(connected());
    let why = "The folder isn't empty.";
    app.update(Msg::FactoryMade(Made::Refused(Field::Factory, why.into())));
    assert!(app.new_factory.is_none());
    let said = &app.entries().last().expect("a note").text;
    assert!(said.contains(why), "{said}");
}

/// Why forged serves none here is said in the chat, which the form would
/// cover, whether you're still writing or yours was just made.
#[test]
fn why_forged_serves_no_factory_shows_in_the_chat() {
    let why = "no factory `foo` is open";
    let mut made = asked();
    press(&mut made, KeyCode::Enter);
    press(&mut made, KeyCode::Enter);
    made.update(Msg::FactoryMade(Made::All));
    for mut app in [asked(), made] {
        app.update(Msg::Refused(why.into()));
        let text = screen(&app, 108, 24);
        assert!(text.contains(why), "{text}");
    }
}

/// An ask can come while the form is up. Its card isn't on screen, so no
/// key answers it.
#[test]
fn an_ask_under_the_form_takes_no_key() {
    use crate::tui::keys::asks::tests::{ask, show};
    let mut app = asked();
    app.focus = Focus::Navigating;
    show(&mut app, vec![ask(7, "all", "ls", &["ls"])]);
    assert!(!screen(&app, 108, 40).contains("allow once"));
    assert!(app.live_card().is_none());
    for key in ['1', '2', 'y', 'n', 'e'] {
        let effects = press(&mut app, KeyCode::Char(key));
        assert!(effects.is_empty(), "{key}: {effects:?}");
    }
}

#[test]
fn other_screens_say_where_to_make_one_and_a_command_can_be_written() {
    let mut app = asked();
    press(&mut app, KeyCode::Esc);
    for screen_shown in [Screen::Project, Screen::Knowledge, Screen::Factory] {
        app.show(screen_shown, Focus::Navigating);
        // Beside the places, or once you're in it.
        let beside = screen(&app, 120, 32);
        app.focus = Focus::Within;
        for text in [beside, screen(&app, 80, 24)] {
            assert!(text.contains("No factory yet."), "{text}");
            assert!(!text.to_lowercase().contains("loading"), "{text}");
        }
    }
    app.show(Screen::Chat, Focus::Navigating);
    press(&mut app, KeyCode::Char('/'));
    let text = screen(&app, 80, 24);
    assert!(text.contains("commands · type to filter"), "{text}");
}

#[test]
fn a_long_folder_wraps_with_the_cursor_in_it_and_small_terminals_show_the_fields() {
    let mut app = asked();
    type_text(&mut app, &"/a-folder".repeat(12));
    for (width, height) in [(60, 20), (80, 24), (164, 44)] {
        let text = screen(&app, width, height);
        for said in ["▌ ~/code/shop/a-folder", "▌ ~/factories/a-folder", "⏎ next"] {
            assert!(text.contains(said), "{width}×{height}, {said:?}:\n{text}");
        }
    }
}
