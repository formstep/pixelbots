//! A card changed since it was made whose details don't load: all else of
//! its page is there, and why its text has no author stays in view.

use super::*;

const WHY: &str = "can't reach forged";
const SAYS: &str = "   × who wrote its text didn't load: can't reach forged";
const SMALLEST: Size = (60, 20);

fn fails(app: &mut App, card: u64, why: &str) {
    let why = why.into();
    app.update(Msg::Board(BoardMsg::Unopened { card, why }));
}

/// `app`'s open card, changed since, opened again without its details.
fn without_details(mut app: App, why: &str) -> App {
    change(&mut app, |_| ());
    app.close_card();
    press(&mut app, KeyCode::Enter);
    let open = app.card_page().expect("a card");
    assert_shows(&app, SMALL, "loading what was said…");
    fails(&mut app, open, why);
    app
}

/// #83 at work, whose details didn't load.
pub(crate) fn unopened() -> App {
    without_details(at_work(), WHY)
}

/// The same with a reason that takes all the rows it may.
pub(crate) fn unopened_at_length() -> App {
    let why = "forged answered something this version of Forge can't read, so it may be older \
               or newer than the terminal: stop it with forge down and start it again";
    without_details(at_work(), why)
}

#[test]
fn a_card_whose_details_dont_load_shows_what_was_said_and_why() {
    for size in [SMALLEST, SMALL, BIG] {
        let mut app = unopened();
        resize(&mut app, size);
        assert_eq!(app.place_here(), &Place::Newest);
        assert_shows(&app, size, "Keep the comma for the API");
        // It stays under the facts whatever key you press.
        for key in [KeyCode::Down, KeyCode::Up, KeyCode::Home] {
            press(&mut app, key);
            let shown = rows(&app, size);
            let facts = shown.iter().position(|row| row.contains("in progress ·"));
            assert_eq!(shown[facts.expect("the facts") + 1], SAYS, "{key:?}");
        }
        // `home` goes to the text, though the row that says so gave way.
        assert_shows(&app, size, "· someone");
        assert_shows(&app, size, "Excel in German and Norwegian");

        let card = app.board.current().expect("the card").clone();
        detailed(&mut app, &card, Vec::new());
        assert_shows(&app, size, "✹ lead 14:03");
        assert_eq!(row_of(&app, size, "didn't load"), None);
        assert_eq!(row_of(&app, size, "someone"), None);
        assert_eq!(app.board.unopened, None);
    }
}

/// It has rows of its own: the text starts under its last one.
#[test]
fn a_long_reason_covers_nothing_of_the_text() {
    let mut app = unopened_at_length();
    resize(&mut app, SMALLEST);
    press(&mut app, KeyCode::Home);
    let shown = rows(&app, SMALLEST);
    let first = row_of(&app, SMALLEST, "× who wrote its text").expect("the reason");
    assert!(shown[first + 2].ends_with('…'), "{shown:#?}");
    assert!(shown[first + 3].contains("· someone"), "{shown:#?}");
}

/// What a key came to stands in its rows until the next key, and nothing
/// under them moves.
#[test]
fn what_came_of_a_key_takes_the_reasons_place_for_as_long() {
    let mut app = unopened_at_length();
    resize(&mut app, SMALLEST);
    let before = rows(&app, SMALLEST);
    let first = row_of(&app, SMALLEST, "× who wrote its text").expect("the reason");
    app.board.notice = Some(Notice::refusal("developer works on it".into()));
    let after = rows(&app, SMALLEST);
    assert_eq!(after[first], "   developer works on it");
    assert_eq!(after[first + 1..first + 3], ["", ""]);
    assert_eq!(after[first + 3..], before[first + 3..]);
    press(&mut app, KeyCode::Down);
    assert_shows(&app, SMALLEST, "× who wrote its text");
}

/// It says only what the page lacks.
#[test]
fn it_isnt_said_where_no_author_is_missing() {
    let mut known = at_work();
    change(&mut known, |_| ());
    fails(&mut known, 83, WHY);
    assert_shows(&known, SMALL, "✹ lead 14:03");
    assert_eq!(row_of(&known, SMALL, "didn't load"), None, "its author");

    let mut empty = in_backlog();
    asks_for(&mut empty, "");
    let empty = without_details(empty, WHY);
    assert_shows(&empty, SMALL, "Not on the phone's layout yet");
    assert_eq!(row_of(&empty, SMALL, "didn't load"), None, "no text");

    let mut other = unopened();
    other.open_card(84);
    fails(&mut other, 83, WHY);
    assert_eq!(row_of(&other, SMALL, "didn't load"), None, "another card");
    assert_eq!(other.board.unopened, None);
}

#[test]
fn a_connection_that_comes_back_asks_for_the_details_again() {
    let mut app = unopened();
    let asked = app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    let open = Effect::Request(Request::Board(BoardCall::Open(83)));
    assert!(asked.contains(&open), "{asked:?}");
}
