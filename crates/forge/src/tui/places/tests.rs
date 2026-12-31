use super::*;
use crate::tui::app::{Focus, Msg};
use crate::tui::keys::tests::with_bots;
use crate::tui::project_files::ProjectFilesMsg;
use crate::tui::project_files::tests::four;
use crate::tui::projects::tests::{listed, project, shop};

/// `lead` and `developer`, with the main project `shop`, a newer `checkout`
/// and a quiet `old`.
fn three_projects() -> App {
    let mut app = with_bots();
    let old = ProjectInfo {
        quiet: true,
        ..project("old", &[])
    };
    app.update(listed(vec![shop(&[]), old, project("checkout", &[])]));
    app
}

fn in_project(name: &str) -> Place {
    Place::Project(name.into())
}

#[test]
fn the_places_stand_in_the_order_of_the_sidebar() {
    let mut app = three_projects();
    // forged lists a bot before the lead; the lead still stands first.
    app.bots.reverse();
    let bot = |id: &str| Place::Bot(id.into());
    assert_eq!(
        app.places(),
        [
            Place::Waiting,
            Place::Factory,
            in_project("shop"),
            in_project("checkout"),
            in_project("old"),
            bot("lead"),
            bot("developer"),
        ]
    );
}

/// Also while there's no project yet, and only where a bot may propose one.
#[test]
fn new_project_is_the_last_row_under_the_projects() {
    let mut app = three_projects();
    let after = |app: &App| {
        let stops = app.stops();
        let at = stops
            .iter()
            .position(|stop| *stop == Stop::New(Wanted::Project))?;
        Some(stops[at - 1].clone())
    };
    assert_eq!(after(&app), Some(Stop::Place(in_project("old"))));
    app.update(listed(Vec::new()));
    assert_eq!(after(&app), Some(Stop::Place(Place::Factory)));
    let mut bots = app.bots.clone();
    for bot in &mut bots {
        bot.proposes_projects = false;
    }
    app.update(Msg::Bots(bots));
    assert_eq!(after(&app), None);
    let places = app.places().into_iter().map(Stop::Place);
    assert_eq!(app.stops(), places.collect::<Vec<_>>());
}

#[test]
fn without_a_factory_only_the_place_that_asks_for_one_stands_there() {
    let mut app = App::default();
    app.update(Msg::NoFactory(crate::tui::new_factory::tests::in_shop()));
    assert_eq!(app.places(), [Place::Factory]);
    assert!(!app.has_other_stops());
    assert_eq!(app.place_lit(), Place::Factory, "where its form is");
    assert_eq!(app.view_lit(), Some(View::New));
    let views = app.views_of(&Place::Factory);
    assert_eq!(views, [View::New, View::Settings]);
}

#[test]
fn a_place_has_the_views_that_are_built_and_a_projects_files_once_it_has_some() {
    let mut app = three_projects();
    let shop = in_project("shop");
    let views = |app: &App, place: &Place| {
        let views = app.views_of(place).into_iter().map(View::name);
        views.collect::<Vec<_>>().join(" · ")
    };
    assert_eq!(views(&app, &shop), "board · chat · about");
    app.update(Msg::ProjectFiles(ProjectFilesMsg::Listed {
        project: "shop".into(),
        answer: Ok(four()),
    }));
    assert_eq!(views(&app, &shop), "board · chat · files · about");
    assert_eq!(
        views(&app, &in_project("checkout")),
        "board · chat · about",
        "another's files are its own"
    );
    assert_eq!(views(&app, &Place::Bot("lead".into())), "work · memory");
    let all = "chat · activity · used · knowledge · settings";
    assert_eq!(views(&app, &Place::Factory), all);
    assert_eq!(app.views_of(&Place::Waiting), []);
}

#[test]
fn the_screen_you_are_on_says_which_place_and_view_are_lit() {
    let mut app = three_projects();
    app.open("shop");
    for (screen, view) in [
        (Screen::Project, View::Board),
        (Screen::Card, View::Board),
        (Screen::Chat, View::Chat),
        (Screen::ProjectFiles, View::Files),
        (Screen::About, View::About),
    ] {
        app.screen = screen;
        assert_eq!(app.place_lit(), in_project("shop"), "{screen:?}");
        assert_eq!(app.view_lit(), Some(view), "{screen:?}");
    }
    app.open_memory("developer");
    assert_eq!(app.place_lit(), Place::Bot("developer".into()));
    assert_eq!(app.view_lit(), Some(View::Memory));
    app.open(LEAD_CHAT);
    app.show(Screen::Chat, Focus::Typing);
    assert_eq!(app.place_lit(), Place::Factory, "its chat is the lead's");
    assert_eq!(app.view_lit(), Some(View::Chat));
    for (screen, view) in [
        (Screen::Factory, View::Activity),
        (Screen::Knowledge, View::Knowledge),
        (Screen::Settings, View::Settings),
    ] {
        app.show(screen, Focus::Within);
        let there = (Place::Factory, Some(view));
        assert_eq!((app.place_lit(), app.view_lit()), there);
    }
    app.show(Screen::Waiting, Focus::Within);
    assert_eq!((app.place_lit(), app.view_lit()), (Place::Waiting, None));
}
