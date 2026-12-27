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
        "   shop   board  chat  files  about        ◆ 3 waiting ^o"
    );
    assert!(under.starts_with("──────────━━━━━──────"), "{under}");
    let [views, _] = header(&app, 80);
    let right = "◆ 3 waiting ^o";
    assert!(views.starts_with("   shop   board  chat  files  about   "));
    assert!(views.ends_with(right) && wide(&views) == 77, "{views}");
}

/// The key goes first, then the word, then a cell between the views, and
/// then the name, which the page says instead. The number never goes.
#[test]
fn a_header_too_narrow_leaves_out_the_key_then_the_word_then_a_gap_then_the_name() {
    let mut app = on_shop();
    let right = |app: &App, width| {
        let [views, _] = header(app, width);
        views[views.find('◆').expect("a count")..].to_string()
    };
    assert_eq!(right(&app, 54), "◆ 3 waiting ^o");
    assert_eq!(right(&app, 53), "◆ 3 waiting");
    assert_eq!(right(&app, 50), "◆ 3 ^o", "the key has the word's room");
    assert_eq!(right(&app, 45), "◆ 3");
    assert!(header(&app, 43)[0].starts_with("   shop   board  chat  "));
    assert_eq!(left_out(&app, 43), None);
    let narrow = header(&app, 42)[0].clone();
    assert!(narrow.starts_with("   shop   board chat "), "{narrow}");
    let gone = header(&app, 39)[0].clone();
    assert!(gone.starts_with("   board  chat  files  about"), "{gone}");
    assert!(gone.contains("◆ 3"), "{gone}");
    assert_eq!(left_out(&app, 39).as_deref(), Some("shop"));
    app.update(Msg::Asks(Vec::new()));
    assert!(!header(&app, 80)[0].contains('◆'), "nothing waits");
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
        views.ends_with("│   board   chat   files   about"),
        "{views}"
    );
    let under: String = under.chars().skip(30).collect();
    assert!(under.starts_with("───━━━━━────"), "{under}");
    // Waiting has none, so its page starts on the first row.
    app.go_to_place(&Place::Waiting, Focus::Within);
    assert!(!header(&app, 120)[1].contains("────"));
}

#[test]
fn a_click_on_a_view_or_on_the_count_has_the_cells_around_it() {
    let app = on_shop();
    header(&app, 80);
    let at = |x| app.spots.at(Position::new(x, 0));
    assert_eq!(at(15), Some(Target::View(View::Board)), "a cell after it");
    assert_eq!(at(16), Some(Target::View(View::Chat)), "and one before");
    assert_eq!(at(70), Some(Target::Waiting));
}
