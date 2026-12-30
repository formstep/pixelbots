//! The footer never names a key that does nothing: for an app in each
//! mode, every key a hint names is pressed on a fresh copy, and it
//! must ask forged for something or change what the app holds. The same
//! apps, drawn at 80×24, show those keys and fit, with color or without.

use super::KeyMode;
use super::fixtures::FIXTURES;
use crate::tui::app::{App, ComposerMode, Screen};
use crate::tui::completion::What;
use crate::tui::keys::hint::Hint;
use crate::tui::keys::hints;
use crate::tui::keys::tests::press;
use crate::tui::view::tests::screen;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// The keys a hint names. `↑/↓` and its kind name two keys, either of
/// which acts (one may be at an end); `1–4` names keys that each act.
pub(super) fn keys(hint: &str) -> (Vec<KeyEvent>, bool) {
    let plain = |code| KeyEvent::new(code, KeyModifiers::NONE);
    let either = |a, b| (vec![plain(a), plain(b)], false);
    match hint {
        _ if hint.contains(", ") => {
            let all = hint.split(", ").flat_map(|key| keys(key).0);
            (all.collect(), true)
        }
        "↑/↓" => either(KeyCode::Up, KeyCode::Down),
        "←/→" => either(KeyCode::Left, KeyCode::Right),
        "pgup/pgdn" => either(KeyCode::PageUp, KeyCode::PageDown),
        "↓" => (vec![plain(KeyCode::Down)], true),
        "⏎" => (vec![plain(KeyCode::Enter)], true),
        "esc" => (vec![plain(KeyCode::Esc)], true),
        "tab" => (vec![plain(KeyCode::Tab)], true),
        "alt+⏎" => (vec![KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)], true),
        "↑" => (vec![plain(KeyCode::Up)], true),
        "⇧tab" => (vec![plain(KeyCode::BackTab)], true),
        "space" => (vec![plain(KeyCode::Char(' '))], true),
        "any other key" => (vec![plain(KeyCode::Char('x'))], true),
        // A command: `/` starts it.
        _ if hint.starts_with('/') => (vec![plain(KeyCode::Char('/'))], true),
        _ if hint.starts_with('^') => {
            let c = hint.chars().nth(1).expect("a letter after ^");
            (
                vec![KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)],
                true,
            )
        }
        _ if hint.contains('–') => {
            let (from, to) = hint.split_once('–').expect("a range");
            let (from, to): (u8, u8) = (from.parse().unwrap(), to.parse().unwrap());
            let digits = (from..=to).map(|d| plain(KeyCode::Char(char::from(b'0' + d))));
            (digits.collect(), true)
        }
        _ => {
            let mut chars = hint.chars();
            let c = chars.next().expect("a key");
            assert!(chars.next().is_none(), "a key the test can't press: {hint}");
            (vec![plain(KeyCode::Char(c))], true)
        }
    }
}

/// Whether `key` does something to the app `fixture` makes.
pub(super) fn acts(fixture: fn() -> App, key: KeyEvent) -> bool {
    let mut app = fixture();
    let before = format!("{app:?}");
    let effects = app.key(key);
    !effects.is_empty() || format!("{app:?}") != before
}

/// Hints that name a key which, in that state, does nothing yet: `⏎`
/// says what it will do once you've written something, or a name that
/// is somebody's, a card just drawn what its arrows do a moment later, and a
/// column with one card what they do in the next, so the footer doesn't
/// jump. And one digit is the number that's there already.
const SAID_AHEAD: &[(&str, &str)] = &[
    ("typing how many bots work at once", "1–6"),
    ("in the board's cards", "↑/↓"),
    ("typing, empty", "⏎"),
    ("typing in a project's chat", "⏎"),
    ("under the board, empty", "⏎"),
    ("under the board, refused", "⏎"),
    ("saying what's missing, empty", "⏎"),
    ("a permission ask not yet seen", "↑/↓"),
];

#[test]
fn every_key_the_footer_names_does_something() {
    let mut idle = Vec::new();
    for (name, fixture) in FIXTURES {
        for Hint { key, does, .. } in hints::hints(&fixture()) {
            if SAID_AHEAD.contains(&(*name, key.as_ref())) {
                continue;
            }
            let (presses, each) = keys(&key);
            let acted: Vec<bool> = presses.iter().map(|k| acts(*fixture, *k)).collect();
            let ok = if each {
                acted.iter().all(|a| *a)
            } else {
                acted.iter().any(|a| *a)
            };
            if !ok {
                idle.push(format!("{name}: {key} {does}"));
            }
        }
    }
    assert!(
        idle.is_empty(),
        "hinted keys that do nothing:\n{}",
        idle.join("\n")
    );
}

/// Wherever the arrows go through a list or a text, `home` and `end` go to
/// its ends: as far as the arrows get, held.
#[test]
fn home_and_end_go_as_far_as_the_arrows_do() {
    let mut wrong = Vec::new();
    for (name, fixture) in FIXTURES {
        // A project's files have a text beside the list, and it's that they
        // go through.
        let mode = fixture().key_mode();
        if !matches!(mode, KeyMode::Within(screen) if screen != Screen::ProjectFiles) {
            continue;
        }
        // Down first, so that the way up has something to go through.
        let ends = [(KeyCode::Down, KeyCode::End), (KeyCode::Up, KeyCode::Home)];
        let (mut held, mut at_once) = (fixture(), fixture());
        for (arrow, end) in ends {
            for _ in 0..200 {
                press(&mut held, arrow);
            }
            press(&mut at_once, end);
            let [far, there] = [&held, &at_once].map(|app| screen(app, 80, 24));
            if far != there {
                wrong.push(format!("{name}, {end:?}:\n{far}\n{there}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Asks, forms and what's being filled in a list have `⇧tab` for
/// themselves or leave it alone. A card or a form that has just come
/// lets the keys through for a moment, to where you were typing.
#[test]
fn shift_tab_hides_the_prompt_wherever_it_isnt_taken() {
    for (name, fixture) in FIXTURES {
        let mut app = fixture();
        let taken = matches!(
            app.key_mode(),
            KeyMode::Card { settled: true, .. }
                | KeyMode::Install { settled: true }
                | KeyMode::Launch { settled: true }
                | KeyMode::Warning
                | KeyMode::Form
                | KeyMode::ModelSettings
                | KeyMode::NewFactory
                | KeyMode::AskEdit(_)
                | KeyMode::SayingNo(_)
                | KeyMode::Completing(_)
                | KeyMode::Entering(_)
        );
        // An ask on a card's page takes the letters only.
        let on_a_page = app.card().is_some() && matches!(app.focus_mode(), KeyMode::Within(_));
        let before = (app.prompt_off, app.prompt_shown());
        // As a terminal sends it.
        app.key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        let after = (app.prompt_off, app.prompt_shown());
        let hides = (!taken || on_a_page) && app.has_prompt();
        assert_eq!(after != before, hides, "{name}");
    }
}

/// Whether a drawn footer row shows `hints` as spec §17.1 has it: the
/// first (how to move) always, then some of the rest in their order,
/// nothing else, and then the service's state.
fn footer_shows(row: &str, hints: &[String]) -> Result<(), String> {
    let Some(first) = hints.first() else {
        return Ok(());
    };
    let mut rest = row.strip_prefix("   ").ok_or("no margin before the keys")?;
    rest = rest
        .strip_prefix(first.as_str())
        .ok_or_else(|| format!("doesn't start with {first}"))?;
    for hint in &hints[1..] {
        if let Some(after) = rest.strip_prefix(&format!("   {hint}")) {
            rest = after;
        }
    }
    match rest.trim_start().chars().next() {
        Some('●' | '○' | '×') => Ok(()),
        _ => Err("something not a key valid here before the state".into()),
    }
}

/// Spec §20 criterion 17: every screen, form and overlay in `FIXTURES`, with a
/// message too long for one line in the lead's chat, drawn at 80×24 in
/// color and with color off. No row is wider than the terminal, the footer shows
/// the keys valid there with how to move first, and with color off no
/// cell has a color.
#[test]
fn every_mode_fits_80_by_24_and_draws_no_color_when_color_is_off() {
    use crate::tui::app::tests::{message, posted};
    use crate::tui::theme::Theme;
    use crate::tui::view::tests::{buffer, flat};
    use forge::columns::wide;
    use ratatui::style::Color;

    let (width, height) = (80, 24);
    let long = "The export now streams rows as it reads them, so a shop with \
                    a million orders gets its CSV without waiting; see \
                    crates/shop/src/orders/export/streaming_writer_for_large_tables.rs";
    let mut wrong = Vec::new();
    // Each as made, then with its screen's details switched.
    let apps = FIXTURES.iter().flat_map(|(name, fixture)| {
        let mut switched = fixture();
        switched.switch_details();
        [(*name, fixture()), (*name, switched)]
    });
    for (name, mut app) in apps {
        let details = if app.details.shown() {
            "details on"
        } else {
            "details off"
        };
        app.update(posted(90, &message(90, "all", "developer", "bot", long)));
        let footer: Vec<String> = hints::hints(&app)
            .iter()
            .map(|hint| format!("{} {}", hint.key, hint.does))
            .collect();
        for (theme, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let drawn = buffer(&app, &theme, width, height);
            let rows: Vec<String> = drawn
                .content()
                .chunks(usize::from(width))
                .map(|row| row.iter().map(ratatui::buffer::Cell::symbol).collect())
                .collect();
            let at = format!("{name}, {details}, {colors}");
            if name == "typing, empty" && !flat(&rows.join("\n")).contains("export/streaming") {
                wrong.push(format!("{at}: the message isn't shown"));
            }
            for row in rows.iter().filter(|r| wide(r) > usize::from(width)) {
                wrong.push(format!("{at}: a row {} wide: {row}", wide(row)));
            }
            let last = rows.last().expect("24 rows");
            if let Err(why) = footer_shows(last, &footer) {
                wrong.push(format!("{at}: {why}: {last}"));
            }
            let colored = drawn
                .content()
                .iter()
                .any(|c| c.fg != Color::Reset || c.bg != Color::Reset);
            if colors == "NO_COLOR" && colored {
                wrong.push(format!("{at}: a cell has a color"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "at {width}×{height}:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn where_letters_are_text_or_an_answer_slash_and_bang_are_too() {
    let fixtures = [
        "a form, writing",
        "searching the log",
        "deleting a memory",
        "typing how many bots work at once",
        "typing a secret's value",
        "a secret's value cut short",
        "deleting a secret",
        "disconnecting a server",
        "editing an ask's command",
        "saying no, empty",
        "saying what's missing, empty",
        "a permission ask",
        "no factory yet",
        "first launch, your answer",
    ];
    for (name, fixture) in FIXTURES.iter().filter(|(n, _)| fixtures.contains(n)) {
        for c in ['/', '!'] {
            let mut app = fixture();
            let screen = app.screen;
            press(&mut app, KeyCode::Char(c));
            let opened = match c {
                '/' => app.completion().is_some(),
                _ => app.composer_mode() == ComposerMode::Shell,
            };
            // A focused card lets `/` by (spec §17.3): it answers nothing.
            let passes = *name == "a permission ask" && c == '/';
            assert_eq!(opened, passes, "{name}: {c}");
            if !passes {
                assert_eq!(app.screen, screen, "{name}: {c}");
            }
        }
    }
}

#[test]
fn the_fixtures_cover_every_mode() {
    let modes: Vec<KeyMode> = FIXTURES.iter().map(|(_, f)| f().key_mode()).collect();
    let has = |want: fn(&KeyMode) -> bool| modes.iter().any(want);
    assert!(has(|m| matches!(m, KeyMode::AskEdit(_))));
    assert!(has(|m| matches!(m, KeyMode::SayingNo(_))));
    assert!(has(|m| matches!(m, KeyMode::Card { settled: true, .. })));
    assert!(has(|m| matches!(m, KeyMode::Card { settled: false, .. })));
    assert!(has(|m| *m == KeyMode::Warning));
    assert!(has(|m| *m == KeyMode::Form));
    assert!(has(|m| *m == KeyMode::ModelSettings));
    assert!(has(|m| *m == KeyMode::NewFactory));
    assert!(has(|m| matches!(m, KeyMode::Launch { settled: true })));
    assert!(has(|m| matches!(m, KeyMode::Launch { settled: false })));
    assert!(has(|m| matches!(m, KeyMode::Completing(What::Commands))));
    assert!(has(|m| *m == KeyMode::Typing(ComposerMode::Empty)));
    assert!(has(|m| *m == KeyMode::Typing(ComposerMode::Message)));
    assert!(has(|m| *m == KeyMode::Typing(ComposerMode::Shell)));
    for screen in [Screen::Chat, Screen::Project, Screen::Work] {
        assert!(modes.contains(&KeyMode::Navigating(screen)), "{screen:?}");
    }
    for screen in [
        Screen::Work,
        Screen::Project,
        Screen::Card,
        Screen::ProjectFiles,
        Screen::About,
        Screen::Knowledge,
        Screen::Factory,
        Screen::Settings,
        Screen::Waiting,
        Screen::Memory,
    ] {
        assert!(modes.contains(&KeyMode::Within(screen)), "{screen:?}");
    }
    for screen in [Screen::Factory, Screen::Settings] {
        assert!(modes.contains(&KeyMode::Entering(screen)), "{screen:?}");
    }
}
