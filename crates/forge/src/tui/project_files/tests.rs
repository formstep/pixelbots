//! What becomes of a project's files as bots write and remove them while you
//! read, and where the keys and your draft are then.

use super::*;
use crate::tui::app::Msg;
use crate::tui::composer::Outgoing;
use crate::tui::keys::tests::{confirm, hint_line, planned, press, type_text};
use crate::tui::mouse::tests::click_on;
use crate::tui::places::Place as SidebarPlace;
use crate::tui::project::tests::{SMALL, forty, resize};
use crate::tui::view::tests::screen;
use forge_proto::FileVersion;
use ratatui::crossterm::event::KeyCode;

/// Noon on December 26, 2026.
pub(crate) const NOW: i64 = 1_798_286_400_000;
const DAY: i64 = 24 * 60 * 60 * 1000;

/// File `number` of `shop`, which `by` wrote `days` ago in run 412 for #83.
fn file(number: u64, name: &str, by: &str, days: i64) -> FileInfo {
    FileInfo {
        number,
        project: "shop".into(),
        name: name.into(),
        yours: false,
        removed_at_ms: None,
        newest: FileVersion {
            version: 9,
            bytes: 1200,
            tainted: false,
            at_ms: NOW - days * DAY,
            by: Some(by.into()),
            run: Some(412),
            card: Some(83),
        },
    }
}

/// The sketch's four, `websites.md` tainted.
pub(crate) fn four() -> Vec<FileInfo> {
    let mut websites = file(7, "websites.md", "researcher", 0);
    websites.newest.tainted = true;
    vec![
        websites,
        file(5, "plan.md", "writer", 0),
        file(8, "contacted.csv", "writer", 1),
        file(3, "mail-texts.md", "writer", 4),
    ]
}

/// forged lists `shop`'s files.
pub(crate) fn listed(app: &mut App, files: Vec<FileInfo>) -> Vec<Effect> {
    app.update(Msg::ProjectFiles(ProjectFilesMsg::Listed {
        project: "shop".into(),
        answer: Ok(files),
    }))
}

pub(crate) fn unlisted(app: &mut App, why: &str) {
    app.update(Msg::ProjectFiles(ProjectFilesMsg::Listed {
        project: "shop".into(),
        answer: Err(why.into()),
    }));
}

/// forged sends `text` as the newest version of the lit file.
pub(crate) fn sends(app: &mut App, text: &str) {
    let lit = app.lit_file().expect("a file").clone();
    sends_of(app, &lit, text);
}

fn sends_of(app: &mut App, file: &FileInfo, text: &str) {
    let detail = FileDetail {
        file: file.clone(),
        shown: file.newest.clone(),
        text: text.into(),
        versions: vec![file.newest.clone()],
    };
    app.update(Msg::ProjectFiles(ProjectFilesMsg::Read {
        number: file.number,
        answer: Ok(Box::new(detail)),
    }));
}

pub(crate) fn unread(app: &mut App, why: &str) {
    let number = app.lit_file().expect("a file").number;
    app.update(Msg::ProjectFiles(ProjectFilesMsg::Read {
        number,
        answer: Err(why.into()),
    }));
}

/// `app` in the files of the project it's on, on the first; what it asks for
/// of them.
pub(crate) fn open(app: &mut App) -> Vec<Effect> {
    let place = SidebarPlace::Project(app.current.clone());
    of_files(app.go_to_view(&place, Some(View::Files), Focus::Within))
}

/// Those of `effects` that ask for files or their texts: a chat's messages
/// are asked for beside them.
fn of_files(mut effects: Vec<Effect>) -> Vec<Effect> {
    effects.retain(|e| matches!(e, Effect::Request(Request::ProjectFiles(_))));
    effects
}

/// `shop`'s files opened, with a text of `lines` in the first.
pub(crate) fn opened(lines: usize) -> App {
    let mut app = forty();
    app.now_ms = NOW;
    listed(&mut app, four());
    open(&mut app);
    let text: Vec<String> = (1..=lines).map(|n| format!("- line {n} of it")).collect();
    sends(&mut app, &text.join("\n"));
    app
}

fn list_of(project: &str) -> Effect {
    Effect::Request(Request::ProjectFiles(ProjectFilesCall::List(
        project.into(),
    )))
}

fn reads(file: &FileInfo) -> Effect {
    Effect::Request(Request::ProjectFiles(ProjectFilesCall::Read {
        project: "shop".into(),
        number: file.number,
        name: file.name.clone(),
    }))
}

fn changed(project: &str) -> Msg {
    let changed = FileChanged {
        project: project.into(),
        number: 7,
        version: 10,
        run: None,
    };
    Msg::Event(EventRecord {
        seq: 900,
        factory: "acme".into(),
        ts_ms: NOW,
        kind: FileChanged::KIND.into(),
        subject: "file:7".into(),
        data: serde_json::to_value(changed).expect("json"),
    })
}

fn lit(app: &App) -> Option<u64> {
    app.lit_file().map(|file| file.number)
}

fn shows(app: &App, words: &str) -> bool {
    screen(app, 80, 24).contains(words)
}

#[test]
fn the_view_is_there_once_a_project_has_files_and_the_arrows_stop_on_it() {
    let mut app = forty();
    let without = "   shop  › board    chat    about\n";
    assert!(shows(&app, without));
    listed(&mut app, Vec::new());
    assert!(shows(&app, without));

    listed(&mut app, four());
    assert!(shows(&app, "   shop  › board    chat    files    about\n"));
    app.put_keys(Focus::Navigating);
    let screens = [Screen::Chat, Screen::ProjectFiles, Screen::About];
    for screen in screens {
        press(&mut app, KeyCode::Right);
        assert_eq!(app.screen, screen);
    }
    press(&mut app, KeyCode::Left);
    assert_eq!(app.screen, Screen::ProjectFiles);
    listed(&mut app, Vec::new());
    let on_its_board = (Screen::Project, Focus::Navigating);
    assert_eq!((app.screen, app.focus()), on_its_board, "it's gone");
    assert!(shows(&app, without));
}

#[test]
fn its_first_file_is_read_and_esc_and_enter_lead_out_and_back_to_where_you_were() {
    let mut app = forty();
    listed(&mut app, four());
    let effects = open(&mut app);
    assert_eq!(effects, [reads(&four()[0])]);
    assert_eq!(
        (app.screen, app.focus()),
        (Screen::ProjectFiles, Focus::Within)
    );
    assert_eq!(press(&mut app, KeyCode::Enter), [], "no text to open yet");
    assert_eq!(press(&mut app, KeyCode::Down), [reads(&four()[1])]);
    sends(&mut app, "The plan.");
    press(&mut app, KeyCode::Esc);
    let on_the_views = (Screen::ProjectFiles, Focus::Navigating);
    assert_eq!((app.screen, app.focus()), on_the_views);
    app.go_to_place(&SidebarPlace::Factory, Focus::Navigating);
    let shop = SidebarPlace::Project("shop".into());
    // A bot may have written some while the factory's chat was open.
    let back = app.go_to_place(&shop, Focus::Navigating);
    assert_eq!(of_files(back), [list_of("shop")]);
    press(&mut app, KeyCode::Enter);
    assert_eq!(lit(&app), Some(5), "where you were");
}

#[test]
fn a_click_and_the_wheel_light_a_file_and_read_its_text() {
    use crate::tui::wheel::Turn;
    let mut app = opened(60);
    assert_eq!(click_on(&mut app, "plan.md"), [reads(&four()[1])]);
    assert_eq!(lit(&app), Some(5));
    let at = |y| ratatui::layout::Position::new(10, y);
    app.wheel(Turn {
        at: at(4),
        notches: 9,
    });
    assert_eq!(lit(&app), Some(3), "the last, and no further");
    app.wheel(Turn {
        at: at(4),
        notches: -9,
    });
    sends(&mut app, &"- a line\n".repeat(60));
    screen(&app, 80, 24);
    app.wheel(Turn {
        at: at(12),
        notches: 1,
    });
    assert_eq!((lit(&app), app.project_files.from), (Some(7), 3));
}

#[test]
fn its_text_is_read_to_its_end_and_another_starts_at_its_top() {
    let mut app = opened(60);
    press(&mut app, KeyCode::PageDown);
    assert!(app.project_files.from > 0);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::PageDown);
    assert!(shows(&app, "line 60 of it"));
    let end = app.project_files.from;
    press(&mut app, KeyCode::PageUp);
    assert!(app.project_files.from < end, "the way back moves at once");
    press(&mut app, KeyCode::Home);
    assert!(shows(&app, "line 1 of it"));
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.project_files.from, 0);
}

/// One written while you're elsewhere is on top of the list, and one written
/// while you read takes the keys from nothing.
#[test]
fn a_file_written_above_yours_leaves_yours_lit() {
    let mut app = opened(3);
    let mut files = four();
    files.insert(0, file(9, "answers.md", "qa", 0));
    assert_eq!(listed(&mut app, files), []);
    assert_eq!(lit(&app), Some(7));

    let mut app = forty();
    listed(&mut app, four());
    let mut files = four();
    files.insert(0, file(9, "answers.md", "qa", 0));
    listed(&mut app, files);
    open(&mut app);
    assert_eq!(lit(&app), Some(9), "you hadn't opened them yet");
}

#[test]
fn a_new_version_takes_the_place_of_the_old_once_its_here_and_you_stay_where_you_read() {
    let mut app = opened(60);
    press(&mut app, KeyCode::PageDown);
    let from = app.project_files.from;
    assert_eq!(app.update(changed("shop")), [list_of("shop")]);
    let mut files = four();
    files[0].newest.version = 10;
    files[0].newest.tainted = false;
    let taint = "! Written after its run read untrusted content";
    assert_eq!(listed(&mut app, files.clone()), [reads(&files[0])]);
    assert!(shows(&app, taint) && shows(&app, "of it"));
    let old = four().remove(0);
    let text = "- line of the new\n".repeat(60);
    sends_of(&mut app, &files[0], &text);
    assert!(!shows(&app, taint) && shows(&app, "of the new"));
    assert_eq!(app.project_files.from, from);
    assert_eq!(app.page_said(), None);

    // An answer that was slower is older.
    sends_of(&mut app, &old, "- line of the old");
    assert!(shows(&app, "of the new"));
}

#[test]
fn a_new_version_that_cant_be_read_leaves_the_text_you_read() {
    let mut app = opened(60);
    let mut files = four();
    files[0].newest.version = 10;
    listed(&mut app, files.clone());
    unread(&mut app, "the database is busy");
    assert!(shows(&app, "line 1 of it"));
    assert_eq!(listed(&mut app, files.clone()), [reads(&files[0])]);
}

/// The text of a file you've moved on from never shows under another's name.
#[test]
fn an_answer_for_a_file_that_isnt_lit_is_let_go() {
    let mut app = opened(3);
    press(&mut app, KeyCode::Down);
    sends_of(&mut app, &four()[0], "of the first");
    assert!(!shows(&app, "of the first"));
}

#[test]
fn that_a_text_loads_is_said_once_it_takes_long() {
    let mut app = opened(3);
    press(&mut app, KeyCode::Down);
    assert!(app.will_say_file_loads() && !shows(&app, "loading…"));
    app.now_ms += SAYS_LOADING_MS;
    assert!(!app.will_say_file_loads() && shows(&app, "loading…"));
    unread(&mut app, "the database is busy");
    assert!(shows(&app, "   × can't read it: the database is busy\n"));
    let lit = app.lit_file().expect("a file").clone();
    app.show(Screen::Project, Focus::Within);
    assert_eq!(open(&mut app), [reads(&lit)], "again");
}

/// Each project's are asked for when you turn to it, and again when one of
/// them changes while you're there.
#[test]
fn the_files_are_asked_for_when_theyre_needed() {
    let mut app = forty();
    assert!(app.open("shop").contains(&list_of("shop")), "not here yet");
    listed(&mut app, four());
    assert!(!app.open("shop").contains(&list_of("shop")));
    assert_eq!(app.update(changed("csv-export")), []);
    assert_eq!(app.update(changed("shop")), [list_of("shop")]);
    let to = app.go_to_project("csv-export");
    assert!(to.contains(&list_of("csv-export")));
    assert!(
        app.files_of_project().is_empty(),
        "the other's stay its own"
    );
    assert!(app.open("shop").contains(&list_of("shop")), "old by now");
    // What's written in the factory's chat is the main project's.
    app.open("csv-export");
    assert!(app.open(LEAD_CHAT).contains(&list_of("shop")));
    assert_eq!(app.update(changed("shop")), [list_of("shop")]);
    assert_eq!(app.update(changed("csv-export")), []);
    assert!(app.files_of_project().is_empty(), "it's no project");
    app.open("shop");
    let back = app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    assert!(back.contains(&list_of("shop")));
}

#[test]
fn files_that_cant_be_listed_say_why_until_they_can() {
    let mut app = forty();
    app.now_ms = NOW;
    unlisted(&mut app, "the database is busy");
    assert!(shows(&app, "   shop  › board    chat    files    about\n"));
    assert_eq!(open(&mut app), [list_of("shop")], "it tries again");
    assert!(shows(
        &app,
        "   × can't read the files: the database is busy\n"
    ));
    assert_eq!(app.page_about(), Some(About::Project(None)));
    assert!(shows(&app, " ❯ Write to shop · @ a bot · / commands\n"));
    assert_eq!(listed(&mut app, four()), [reads(&four()[0])]);
    unlisted(&mut app, "the database is busy");
    assert!(shows(&app, "websites.md") && !shows(&app, "can't read"));

    // There were none all along: nothing was removed.
    let mut app = forty();
    unlisted(&mut app, "the database is busy");
    open(&mut app);
    listed(&mut app, Vec::new());
    assert_eq!(app.screen, Screen::Project);
    assert_eq!(app.page_said(), None);
}

/// The footer says it, and they're asked for once it's back.
#[test]
fn with_forge_off_what_was_listed_stays_and_nothing_says_it_failed() {
    for files in [Vec::new(), four()] {
        let mut app = forty();
        listed(&mut app, files.clone());
        app.update(Msg::Disconnected);
        unlisted(&mut app, "Forge's background service isn't connected yet");
        assert_eq!(app.files_unread(), None);
        assert_eq!(app.files_of_project(), files);
    }
}

const REMOVED: &str = "── that file was removed · its versions stay 30 days ──";

#[test]
fn when_the_lit_file_is_removed_the_next_is_lit_and_the_rule_says_so() {
    let mut app = opened(60);
    press(&mut app, KeyCode::Down);
    let mut files = four();
    files.remove(1);
    assert_eq!(listed(&mut app, files.clone()), [reads(&files[1])]);
    assert_eq!(lit(&app), Some(8));
    assert!(shows(&app, REMOVED));
    press(&mut app, KeyCode::PageDown);
    assert!(shows(&app, REMOVED), "until a key goes to the list");
    press(&mut app, KeyCode::Down);
    assert_eq!((lit(&app), app.page_said()), (Some(3), None));
    files.pop();
    listed(&mut app, files);
    assert_eq!(lit(&app), Some(8), "it was the last");
}

fn posts(app: &App) -> String {
    app.outgoing()
        .as_ref()
        .map(Outgoing::whole)
        .expect("a message")
}

/// What you wrote about one file must not be sent as if about another.
#[test]
fn a_draft_about_a_removed_file_is_about_no_file_until_you_light_one() {
    let mut app = opened(60);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "Drop the second");
    assert_eq!(posts(&app), "Drop the second\nfrom projects · file 7");
    listed(&mut app, four().split_off(1));
    assert_eq!((lit(&app), app.focus()), (Some(5), Focus::Typing));
    assert!(shows(&app, REMOVED));
    assert_eq!(posts(&app), "Drop the second\nfrom projects");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Tab);
    assert_eq!(posts(&app), "Drop the second\nfrom projects");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Tab);
    assert_eq!(posts(&app), "Drop the second\nfrom projects · file 8");
}

/// Turn the wheel over the list, `by` files on.
fn wheel(app: &mut App, by: isize) -> Vec<Effect> {
    screen(app, 80, 24);
    app.wheel(crate::tui::wheel::Turn {
        at: ratatui::layout::Position::new(10, 4),
        notches: by,
    })
}

/// The message must be about the file on screen, not the one it was begun
/// under.
#[test]
fn a_draft_is_about_the_file_you_light_while_you_write() {
    let mut app = opened(60);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "Drop the second");
    assert_eq!(wheel(&mut app, 1), [reads(&four()[1])]);
    assert_eq!((lit(&app), app.focus()), (Some(5), Focus::Typing));
    assert_eq!(posts(&app), "Drop the second\nfrom projects · file 5");
    wheel(&mut app, 9);
    assert_eq!(posts(&app), "Drop the second\nfrom projects · file 3");
}

#[test]
fn a_message_you_confirm_is_a_draft_again_once_you_light_another_file() {
    let confirming = || {
        let mut app = opened(60);
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "@developer drop it");
        confirm(&mut app, &["developer"]);
        assert!(app.composer.confirming().is_some());
        app
    };
    let mut app = confirming();
    wheel(&mut app, -1);
    assert!(app.composer.confirming().is_some(), "it's the first");
    wheel(&mut app, 1);
    assert_eq!(app.composer.confirming(), None);
    assert_eq!(posts(&app), "@developer drop it\nfrom projects · file 5");

    let mut app = confirming();
    click_on(&mut app, "plan.md");
    assert_eq!(app.composer.confirming(), None);
}

/// What forged says of the message as it was about the other file neither
/// posts it nor asks you to confirm it.
#[test]
fn an_answer_about_the_draft_as_it_was_starts_nothing() {
    let mut app = opened(60);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "@developer drop it");
    let message = app.outgoing().expect("a message");
    press(&mut app, KeyCode::Enter);
    wheel(&mut app, 1);
    let answer = forge_proto::PostPreview {
        mentioned: true,
        channel: String::new(),
        note: None,
        runs: vec![planned("developer")],
        unknown_mentions: Vec::new(),
    };
    let effects = app.update(Msg::Preview {
        message,
        answer: Ok(answer),
    });
    assert_eq!(effects, []);
    assert_eq!(app.composer.confirming(), None);
}

#[test]
fn a_draft_whose_file_was_removed_is_about_the_one_you_light_while_you_write() {
    let mut app = opened(60);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "Drop the second");
    listed(&mut app, four().split_off(1));
    wheel(&mut app, -1);
    assert_eq!(lit(&app), Some(5));
    assert_eq!(posts(&app), "Drop the second\nfrom projects");
    assert!(shows(&app, REMOVED), "nothing further up: you lit none");
    wheel(&mut app, 1);
    assert_eq!(posts(&app), "Drop the second\nfrom projects · file 8");
    assert_eq!(app.page_said(), None);
}

#[test]
fn files_out_of_view_are_counted_at_every_height() {
    let many = |number| file(number, &format!("draft-{number}.md"), "writer", 0);
    let mut app = forty();
    listed(&mut app, (1..=40).map(many).collect());
    open(&mut app);
    for (width, height) in [(60, 20), (80, 24), (109, 30), (164, 44)] {
        resize(&mut app, (width, height));
        for by in [-40, 20, 40] {
            app.step_project_file(by);
            let shown = screen(&app, width, height);
            let drafts = shown.matches("draft-").count();
            let counts = shown.lines().find(|row| row.contains(" more"));
            let numbers = counts.unwrap_or_default().split(' ');
            let counted: usize = numbers.filter_map(|word| word.parse::<usize>().ok()).sum();
            assert_eq!(drafts + counted, 40, "{width}×{height}:\n{shown}");
        }
    }
}

#[test]
fn a_draft_you_begin_after_that_is_about_what_is_lit() {
    let mut app = opened(60);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "x");
    listed(&mut app, four().split_off(1));
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "Drop it");
    assert_eq!(posts(&app), "Drop it\nfrom projects · file 5");
}

#[test]
fn when_the_last_file_is_removed_youre_on_the_project_with_your_keys_and_draft() {
    let mut app = opened(3);
    listed(&mut app, Vec::new());
    let on_the_board = (Screen::Project, Focus::Within);
    assert_eq!((app.screen, app.focus()), on_the_board);
    assert!(shows(&app, REMOVED));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.page_said(), None);

    let mut app = opened(3);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "Drop it");
    listed(&mut app, Vec::new());
    let writing = (Screen::Project, Focus::Typing);
    assert_eq!((app.screen, app.focus()), writing);
    assert!(shows(&app, REMOVED));
    assert_eq!(posts(&app), "Drop it\nfrom projects");
}

#[test]
fn the_footer_names_only_the_keys_that_do_something() {
    let mut app = opened(60);
    resize(&mut app, SMALL);
    let says = hint_line(&app);
    assert!(
        says.starts_with("↑/↓ file · ⏎ open · pgup/pgdn read · tab ask"),
        "{says}"
    );
    press(&mut app, KeyCode::Down);
    let says = hint_line(&app);
    assert!(says.starts_with("↑/↓ file · tab ask"), "it loads: {says}");
    let mut app = opened(3);
    listed(&mut app, vec![four().remove(0)]);
    assert!(hint_line(&app).starts_with("⏎ open · tab ask"));
}

/// Its run and version don't show: `forge file show` says which version it is.
#[test]
fn over_its_text_stands_the_card_it_was_written_for_and_a_click_opens_it() {
    let mut app = opened(3);
    resize(&mut app, SMALL);
    assert!(shows(&app, "\n   card #83\n"));
    for gone in ["run #", "version", "a run that reads it"] {
        assert!(!shows(&app, gone), "{gone}");
    }
    click_on(&mut app, "#83");
    assert_eq!(app.card_page(), Some(83));

    let mut app = opened(3);
    let mut files = four();
    files[0].newest.card = None;
    files[0].newest.version = 10;
    listed(&mut app, files);
    sends(&mut app, "Nothing yet.");
    assert!(shows(&app, "Nothing yet.") && !shows(&app, "card #"));
}

/// A card's number is one card's, and a file's isn't.
#[test]
fn a_message_from_a_file_names_no_card() {
    let from = |about| Outgoing {
        about: Some(about),
        bot: None,
        ..Outgoing::in_chat("shop", "split it")
    };
    assert_eq!(from(About::Project(Some(7))).page_card(), Some(7));
    for about in [
        About::ProjectFile(7),
        About::Runs(Some(7)),
        About::Card(7),
        About::Knowledge,
    ] {
        assert_eq!(from(about).page_card(), None, "{about:?}");
    }
}
