use super::*;
use crate::tui::app::{Focus, Msg};
use crate::tui::keys::asks::tests::ask;
use crate::tui::project_files::tests::{four, listed as files};
use crate::tui::view::tests::{app, buffer};
use ratatui::layout::Position;

/// On `shop`'s board, which has files, with three things waiting.
fn on_shop() -> App {
    let mut app = app();
    app.go_to_place(&Place::Project("shop".into()), Focus::Navigating);
    files(&mut app, four());
    let asks = (7..10).map(|id| ask(id, "shop", "cargo test", &["cargo test"]));
    app.update(Msg::Asks(asks.collect()));
    app
}

/// The header's two rows in a terminal `width` wide.
fn header(app: &App, width: u16) -> [String; 2] {
    let drawn = buffer(app, &Theme::color(), width, 24);
    [0, 1].map(|y| {
        let row = (0..width).map(|x| drawn[(x, y)].symbol());
        row.collect::<String>().trim_end().to_string()
    })
}

#[test]
fn a_narrow_header_is_the_sketchs() {
    let app = on_shop();
    let [views, under] = header(&app, 60);
    assert_eq!(
        views,
        "   shop › board   chat   files   about     ◆ 3 waiting ^o"
    );
    assert_eq!(under, "─".repeat(60));
    let [views, _] = header(&app, 80);
    let right = "◆ 3 waiting ^o";
    assert!(views.starts_with("   shop  › board    chat    files    about   "));
    assert!(views.ends_with(right) && wide(&views) == 77, "{views}");
}

/// A cell between the names goes first, then the key, then the word, and
/// then the name, which the page says instead. The number never goes.
#[test]
fn a_header_too_narrow_leaves_out_a_cell_then_the_key_then_the_word_then_the_name() {
    let mut app = on_shop();
    let right = |app: &App, width| {
        let [views, _] = header(app, width);
        views[views.find('◆').expect("a count")..].to_string()
    };
    assert!(header(&app, 61)[0].starts_with("   shop  › board    chat"));
    assert_eq!(right(&app, 57), "◆ 3 waiting ^o");
    assert_eq!(right(&app, 56), "◆ 3 waiting");
    assert_eq!(right(&app, 53), "◆ 3 ^o", "the key has the word's room");
    assert_eq!(right(&app, 48), "◆ 3");
    assert!(header(&app, 46)[0].starts_with("   shop › board   chat   files"));
    assert_eq!(left_out(&app, 46), None);
    let gone = header(&app, 45)[0].clone();
    assert!(
        gone.starts_with(" › board   chat   files   about"),
        "{gone}"
    );
    assert!(gone.contains("◆ 3"), "{gone}");
    assert_eq!(left_out(&app, 45).as_deref(), Some("shop"));
    let least = header(&app, 36)[0].clone();
    assert!(
        least.ends_with("about  ◆ 3"),
        "the margin goes last: {least}"
    );
    app.update(Msg::Asks(Vec::new()));
    assert!(!header(&app, 80)[0].contains('◆'), "nothing waits");
}

/// The widths designer gives for the factory's five views, each the first
/// that has room for more than the one before.
#[test]
fn the_factorys_five_views_say_more_from_each_of_these_widths() {
    let mut app = on_shop();
    app.go_to_view(&Place::Factory, Some(View::Knowledge), Focus::Within);
    let nameless = "   chat   activity   used › knowledge   settings";
    let named = "   factory   chat   activity   used › knowledge   settings";
    let apart = "   factory    chat    activity    used  › knowledge    settings";
    let from = [
        (56, nameless, "◆ 3"),
        (59, nameless, "◆ 3 ^o"),
        (64, nameless, "◆ 3 waiting"),
        (66, named, "◆ 3"),
        (69, named, "◆ 3 ^o"),
        (74, named, "◆ 3 waiting"),
        (77, named, "◆ 3 waiting ^o"),
        (82, apart, "◆ 3 waiting ^o"),
    ];
    for (at, (first, views, count)) in from.iter().enumerate() {
        let next = from.get(at + 1).map_or(110, |(width, ..)| *width);
        for width in *first..next {
            let [row, _] = header(&app, width);
            let (left, right) = row.split_at(row.find('◆').expect("a count"));
            assert_eq!((left.trim_end(), right), (*views, *count), "{width}");
            let says = left_out(&app, width).is_some();
            assert_eq!(says, *views == nameless, "{width}: the page's first row");
        }
    }
    app.update(Msg::Asks(Vec::new()));
    assert_eq!(left_out(&app, 60).as_deref(), Some("factory"), "by a cell");
    assert_eq!(left_out(&app, 61), None);
    assert_eq!(header(&app, 80)[0], apart);
}

#[test]
fn waiting_is_its_name_and_its_count_in_one() {
    let mut app = on_shop();
    app.go_to_place(&Place::Waiting, Focus::Within);
    assert_eq!(header(&app, 60)[0], "   ◆ 3 waiting");
    app.update(Msg::Asks(Vec::new()));
    assert_eq!(header(&app, 60)[0], "   ◆ waiting");
}

#[test]
fn beside_the_sidebar_only_the_views_stand_there() {
    let mut app = on_shop();
    app.update(Msg::Resized {
        width: 120,
        height: 24,
    });
    let [views, under] = header(&app, 120);
    assert!(
        views.ends_with("│ › board    chat    files    about"),
        "{views}"
    );
    assert!(under.ends_with(&"─".repeat(90)), "{under}");
    // Waiting has none, so its page starts on the first row.
    app.go_to_place(&Place::Waiting, Focus::Within);
    assert!(!header(&app, 120)[1].contains("────"));
}

#[test]
fn a_click_on_a_view_or_on_the_count_has_the_cells_around_it() {
    let app = on_shop();
    header(&app, 80);
    let at = |x| app.spots.at(Position::new(x, 0));
    let [board, chat] = [View::Board, View::Chat].map(|view| Some(Target::View(view)));
    assert_eq!(at(8), board, "from the cell before its mark");
    assert_eq!(at(16), board, "to the one after its name");
    assert_eq!(at(17), chat);
    assert_eq!(at(70), Some(Target::Waiting));
}

/// `←` and `→` go to another view while the keys are on the views or among
/// the places, and the mark is yours then. Only on the views alone is the
/// view what's lit.
#[test]
fn the_mark_of_the_view_says_whether_the_arrows_change_it() {
    let t = Theme::color();
    let mark = |app: &App, width: u16| {
        let drawn = buffer(app, &t, width, 24);
        let at = (0..width).rfind(|x| drawn[(*x, 0)].symbol() == "›");
        let cell = &drawn[(at.expect("a mark"), 0)];
        (Some(cell.fg), Some(cell.bg))
    };
    let mut app = on_shop();
    for (width, lit) in [(80, t.picked.bg), (120, t.canvas.bg)] {
        app.update(Msg::Resized { width, height: 24 });
        app.put_keys(Focus::Navigating);
        assert_eq!(mark(&app, width), (t.accent.fg, lit), "{width}");
        for away in [Focus::Within, Focus::Typing] {
            app.put_keys(away);
            assert_eq!(mark(&app, width), (t.muted.fg, t.canvas.bg), "{width}");
        }
    }
}
