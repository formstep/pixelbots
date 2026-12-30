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
    open_again(&mut app);
    let open = app.card_page().expect("a card");
    assert_shows(&app, SMALL, "loading…");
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

/// The row the reason starts on.
fn reason_at(app: &App, size: Size) -> usize {
    row_of(app, size, "× who wrote its text").expect("the reason")
}

/// The row that says the text is above, as it's drawn.
fn above() -> String {
    format!("   {ABOVE}")
}

#[test]
fn a_card_whose_details_dont_load_shows_what_was_said_and_why() {
    for size in [SMALLEST, WIDE, BIG] {
        let mut app = unopened();
        resize(&mut app, size);
        assert_eq!(app.place_here(), &Place::Newest);
        assert_shows(&app, size, "Keep the comma for the API");
        // It stays under the facts whatever key you press.
        for key in [KeyCode::Down, KeyCode::Up, KeyCode::Home] {
            press(&mut app, key);
            let shown = rows(&app, size);
            let facts = shown.iter().position(|row| row.contains("then #84 starts"));
            assert_eq!(shown[facts.expect("the facts") + 1], SAYS, "{key:?}");
        }
        // With the text in view, the row between them is blank.
        let shown = rows(&app, size);
        let reason = reason_at(&app, size);
        assert_eq!(
            shown[reason + 1..reason + 3],
            ["", "    ·  written by someone"]
        );
        assert_shows(&app, size, "Excel in German and Norwegian");

        let card = app.board.current().expect("the card").clone();
        detailed(&mut app, &card, Vec::new());
        assert_shows(&app, size, "▟█▙ written by lead");
        assert_eq!(row_of(&app, size, "didn't load"), None);
        assert_eq!(row_of(&app, size, "someone"), None);
        assert_eq!(app.board.unopened, None);
    }
}

/// It has rows of its own: under its last one comes the row that's always
/// there, and then the text.
#[test]
fn a_long_reason_covers_nothing_of_the_text() {
    let mut app = unopened_at_length();
    resize(&mut app, SMALLEST);
    press(&mut app, KeyCode::Home);
    let shown = rows(&app, SMALLEST);
    let first = reason_at(&app, SMALLEST);
    assert!(shown[first + 2].ends_with('…'), "{shown:#?}");
    assert_eq!(
        shown[first + 3..first + 5],
        ["", "    ·  written by someone"]
    );
}

/// The reason is about a text that's out of view, so the page says where.
#[test]
fn under_the_reason_a_click_goes_to_the_text_above() {
    for (mut app, tall) in [(unopened(), 1), (unopened_at_length(), 3)] {
        resize(&mut app, SMALLEST);
        let under = reason_at(&app, SMALLEST) + tall;
        assert_eq!(rows(&app, SMALLEST)[under], above());
        click_on(&mut app, ABOVE);
        assert_shows(&app, SMALLEST, "·  written by someone");
        assert_eq!(rows(&app, SMALLEST)[under], "");
    }
}

/// What a key came to stands in its rows until the next key, and nothing
/// under them moves.
#[test]
fn what_came_of_a_key_takes_the_reasons_place_for_as_long() {
    for (mut app, tall) in [(unopened(), 1), (unopened_at_length(), 3)] {
        resize(&mut app, SMALLEST);
        let before = rows(&app, SMALLEST);
        let first = reason_at(&app, SMALLEST);
        let under = first + tall;
        app.board.notice = Some(Notice::refusal("developer works on it".into()));
        let after = rows(&app, SMALLEST);
        assert_eq!(after[first], "   developer works on it");
        assert!(after[first + 1..under].iter().all(String::is_empty));
        assert_eq!(after[under], above());
        assert_eq!(after[under..], before[under..]);
        press(&mut app, KeyCode::Down);
        assert_shows(&app, SMALLEST, "× who wrote its text");
    }
}

/// Taller than the reason, it takes the row under it too and covers the
/// text's first rows, which stay where they are.
#[test]
fn a_notice_taller_than_the_reason_moves_nothing_either() {
    let mut app = unopened();
    resize(&mut app, SMALLEST);
    let before = rows(&app, SMALLEST);
    let first = reason_at(&app, SMALLEST);
    let long = "developer works on it ".repeat(12);
    app.board.notice = Some(Notice::refusal(long));
    let after = rows(&app, SMALLEST);
    for row in &after[first..first + 3] {
        assert!(row.contains("works on"), "{after:#?}");
    }
    assert_eq!(row_of(&app, SMALLEST, ABOVE), None);
    assert_eq!(after[first + 3..], before[first + 3..]);
}

/// An ask that needs the rows takes the one under the reason first, and
/// then the reason's own from its end.
#[test]
fn an_ask_takes_the_row_under_the_reason_before_the_reasons_own() {
    let mut app = unopened_at_length();
    resize(&mut app, SMALLEST);
    let first = reason_at(&app, SMALLEST);
    let reason = rows(&app, SMALLEST)[first..first + 3].to_vec();
    show(&mut app, vec![ask(7, "#83", "cargo test", &["cargo test"])]);
    let mut left = Vec::new();
    for height in (20..30).rev() {
        let size = (SMALLEST.0, height);
        resize(&mut app, size);
        let shown = rows(&app, size);
        let pairs = reason.iter().zip(&shown[first..]);
        let kept = pairs.take_while(|(was, is)| was == is).count();
        left.push((kept, shown.contains(&above())));
    }
    left.dedup();
    let gives_way = [(3, true), (3, false), (2, false), (1, false), (0, false)];
    assert_eq!(left, gives_way);
}

/// It says only what the page lacks.
#[test]
fn it_isnt_said_where_no_author_is_missing() {
    let mut known = at_work();
    resize(&mut known, WIDE);
    change(&mut known, |_| ());
    fails(&mut known, 83, WHY);
    press(&mut known, KeyCode::Home);
    assert_shows(&known, WIDE, "▟█▙ written by lead");
    assert_eq!(row_of(&known, WIDE, "didn't load"), None, "its author");

    // As it was made, only yours says it all by itself.
    for (by, says) in [(Actor::You, false), (Actor::Bot("lead".into()), true)] {
        let mut made = in_backlog();
        change(&mut made, |card| (card.created_by, card.version) = (by, 0));
        assert_eq!(made.board.current().map(|card| card.version), Some(1));
        open_again(&mut made);
        fails(&mut made, 84, WHY);
        assert_eq!(row_of(&made, SMALL, "didn't load").is_some(), says);
        assert_eq!(row_of(&made, SMALL, "written by someone").is_some(), says);
    }

    // Without a text it's who wrote the title.
    let mut yours = in_backlog();
    change(&mut yours, |card| {
        (card.created_by, card.version) = (Actor::You, 0);
        card.description.clear();
    });
    open_again(&mut yours);
    fails(&mut yours, 84, WHY);
    assert_eq!(row_of(&yours, SMALL, "didn't load"), None, "as you made it");
    assert_eq!(row_of(&yours, SMALL, "someone"), None, "as you made it");

    let mut other = unopened();
    other.open_card(84);
    fails(&mut other, 83, WHY);
    assert_eq!(row_of(&other, SMALL, "didn't load"), None, "another card");
    assert_eq!(other.board.unopened, None);
}

/// #84 without a text, changed since, whose details didn't load.
pub(crate) fn unopened_without_a_text() -> App {
    let mut empty = in_backlog();
    asks_for(&mut empty, "");
    without_details(empty, WHY)
}

/// Nothing says that the title is clean: that it isn't known who wrote it
/// is the first fact, and why stands under them.
#[test]
fn without_a_text_its_the_titles_author_that_is_missing() {
    for size in [SMALLEST, SMALL, BIG] {
        let mut app = unopened_without_a_text();
        resize(&mut app, size);
        assert_shows(&app, size, "Not on the phone's layout yet");
        let facts = row_of(&app, size, "   title by someone · backlog · ");
        let why = "   × who wrote its title didn't load: can't reach forged";
        let why = row_of(&app, size, why).expect("the reason");
        assert!(facts.is_some_and(|facts| facts < why), "{size:?}");
        assert_eq!(row_of(&app, size, "who wrote its text"), None);

        let card = app.board.current().expect("the card").clone();
        detailed(&mut app, &card, Vec::new());
        assert_eq!(row_of(&app, size, "someone"), None);
        assert_eq!(row_of(&app, size, "didn't load"), None);
    }
    // While they load the page says that alone.
    let mut app = unopened_without_a_text();
    open_again(&mut app);
    assert_shows(&app, SMALL, "loading…");
    assert_eq!(row_of(&app, SMALL, "someone"), None);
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
