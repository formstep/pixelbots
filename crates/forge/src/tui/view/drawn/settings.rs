//! The Settings screen as drawn (card #245's sketch): only what you set on
//! this Mac, and where everything else is. A factory with nothing to set
//! but this Mac's display, one with everything, a value being typed, long
//! names and what couldn't be read, at every size, in color and without. To
//! print them:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge the_settings_screens_as_drawn -- --nocapture --test-threads 1
//! ```

use super::*;
use crate::tui::at_once::Number;
use crate::tui::secrets::SecretsMsg;
use crate::tui::secrets::tests::{secret, server};
use crate::tui::settings::Setting;
use crate::tui::settings::lines::Line;
use crate::tui::settings::lines::tests::{on_factory, select};
use crate::tui::settings::models::{Choice, Status};
use forge_proto::{BotsAtOnce, McpConnect, McpServerInfo, SecretInfo, SecretUse};

const SIZES: [(u16, u16); 4] = [(60, 20), (80, 24), (130, 50), (164, 44)];

/// `secret`, which `bots` get for `commands` each.
fn given(name: &str, set: bool, bots: &[&str], commands: &[&str]) -> SecretInfo {
    let used = |bot: &&str| SecretUse {
        bot: (*bot).into(),
        commands: commands.iter().map(ToString::to_string).collect(),
    };
    SecretInfo {
        store: "keychain".into(),
        used_by: bots.iter().map(used).collect(),
        ..secret(name, set)
    }
}

fn listed(app: &mut App, secrets: Vec<SecretInfo>, servers: Vec<McpServerInfo>) {
    app.update(Msg::Secrets(SecretsMsg::Listed(secrets, servers)));
}

/// The factory the sketch shows: a secret, and a server that's connected
/// beside one that isn't. One that needs nothing isn't in Settings.
fn sketched() -> App {
    let mut app = on_factory();
    app.settings.models.status = Status::Ready(Choice::Claude("opus".into()));
    let mut github = server("github", McpConnect::Token);
    github.connected = true;
    let servers = vec![
        github,
        server("files", McpConnect::Nothing),
        server("sentry", McpConnect::SignIn),
    ];
    let stripe = given("STRIPE_TEST_KEY", true, &["qa"], &["npm test"]);
    listed(&mut app, vec![stripe], servers);
    app
}

/// Prints `app` in a terminal `size` big, as the runtime says it, in
/// color and without, and returns each drawing's rows.
fn print(name: &str, app: &mut App, (width, height): (u16, u16)) -> [Vec<String>; 2] {
    app.update(Msg::Resized { width, height });
    [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")].map(|(theme, colors)| {
        let drawn = rows(&buffer(app, &theme, width, height));
        println!(
            "\n== {name}, {width}×{height}, {colors}\n{}",
            drawn.join("\n")
        );
        drawn
    })
}

/// `app` at every size, where each drawing `has` these rows one after
/// another.
fn holds(name: &str, app: &mut App, has: &str) {
    for size in SIZES {
        for drawn in print(name, app, size) {
            assert_holds(&drawn, has, &format!("{name}, {size:?}"));
        }
    }
}

/// Every line you can pick, on one screen at 80×24. Where everything else
/// is stands below it there, until you go on to the last line.
const PAGE: &str = "   colors                      on
   the mouse                   Forge takes it
   the prompt                  shown
   go on after a limit         on
 › bots at once                4

   The others wait their turn, and a lower number stops nobody at work.

   Models
   provider                    Claude Code
   model                       opus

   Secrets
   STRIPE_TEST_KEY             set · for qa · not given yet

   MCP servers
   github                      connected
   sentry                      needs connecting";

const LAST: &str = "   MCP servers
   github                      connected
 › sentry                      needs connecting

   https://sentry.example/mcp

   Everything else is in the factory's files. Ask a bot to change it.";

/// Nothing to set but this Mac's display.
const NOTHING: &str = " › colors                      on
   the mouse                   Forge takes it
   the prompt                  shown
   go on after a limit         on
   bots at once                4

   Off, a status still has its glyph and its word.

   Models
   provider                    this Mac doesn't support";

mod the_settings_screens_as_drawn {
    use super::*;

    #[test]
    fn every_line_you_can_pick_is_on_one_screen() {
        let mut app = sketched();
        select(&mut app, &Line::Mac(Setting::AtOnce));
        for size in [(80, 24), (130, 50), (164, 44)] {
            for drawn in print("everything", &mut app, size) {
                assert_holds(&drawn, PAGE, "everything");
                assert!(!drawn.join("\n").contains("files.example"));
            }
        }
        print("everything", &mut app, (60, 20));
        select(&mut app, &Line::Server("sentry".into()));
        for size in [(80, 24), (130, 50), (164, 44)] {
            for drawn in print("the last line lit", &mut app, size) {
                assert_holds(&drawn, LAST, "the page's end");
            }
        }
        print("the last line lit", &mut app, (60, 20));
    }

    /// The first page has every setting of this Mac, the models and the
    /// first secret, also with the line about `NO_COLOR` over them.
    #[test]
    fn the_first_page_has_a_part_of_everything() {
        for no_color in [false, true] {
            let mut app = sketched();
            app.settings.no_color = no_color;
            app.settings.selected = Line::default();
            for drawn in print("the first page", &mut app, (80, 24)) {
                let page = drawn[2..20].join("\n");
                for name in [
                    "colors",
                    "the mouse",
                    "the prompt",
                    "go on after a limit",
                    "bots at once",
                    "provider",
                    "model",
                    "STRIPE_TEST_KEY",
                ] {
                    assert!(page.contains(&format!("{name}  ")), "{name}: {page}");
                }
                let said = "Colors stay off: NO_COLOR is set where Forge started.";
                assert_eq!(page.contains(said), no_color, "{page}");
            }
        }
    }

    #[test]
    fn a_part_with_nothing_in_it_isnt_there() {
        let mut app = on_factory();
        listed(
            &mut app,
            Vec::new(),
            vec![server("files", McpConnect::Nothing)],
        );
        app.settings.models.status = Status::Unsupported("this Mac doesn't support".into());
        app.settings.selected = Line::default();
        for size in SIZES {
            for drawn in print("nothing to set but the display", &mut app, size) {
                assert_holds(&drawn, NOTHING, "nothing to set");
                let page = drawn.join("\n");
                for gone in ["Secrets", "MCP servers", "files.example", "secret"] {
                    assert!(!page.contains(gone), "{gone}: {page}");
                }
                assert!(page.contains("Everything else is in the factory's files."));
            }
        }
    }

    #[test]
    fn the_prompt_hidden_here_gives_the_page_its_rows() {
        let mut app = sketched();
        select(&mut app, &Line::Mac(Setting::Prompt));
        holds(
            "the prompt lit",
            &mut app,
            " › the prompt                  shown",
        );
        press(&mut app, KeyCode::Enter);
        for size in [(80, 24), (60, 20)] {
            for drawn in print("the prompt, hidden", &mut app, size) {
                let row = " › the prompt                  hidden until you write";
                assert_holds(&drawn, row, "the prompt, hidden");
                let rules = drawn.iter().filter(|row| row.starts_with('─'));
                assert_eq!(rules.count(), 2, "the header's and the footer's");
            }
        }
    }

    #[test]
    fn how_many_bots_work_at_once() {
        /// A state's name, what brings the app into it and the value drawn.
        type State = (&'static str, fn(&mut App), &'static str);
        let states: [State; 6] = [
            (
                "loading",
                |app| app.at_once.number = Number::Loading,
                "loading…",
            ),
            (
                "that couldn't be read",
                |app| {
                    app.update(Msg::BotsAtOnce(Err("forged: refused".into())));
                },
                "× forged: refused",
            ),
            (
                "that can't be",
                |app| {
                    app.update(Msg::BotsAtOnce(Ok(BotsAtOnce {
                        runs: 4,
                        most: 6,
                        problem: Some("local.toml says 9; it has to be 1 to 6".into()),
                    })));
                },
                "4\n                               × local.toml says 9; it",
            ),
            (
                "being typed",
                |app| {
                    press(app, KeyCode::Enter);
                    press(app, KeyCode::Char('2'));
                },
                "2▏",
            ),
            (
                "on its way",
                |app| {
                    for key in [KeyCode::Enter, KeyCode::Char('2'), KeyCode::Enter] {
                        press(app, key);
                    }
                },
                "4",
            ),
            (
                "that wasn't kept",
                |app| {
                    let why = "can't write local.toml: No space left on device";
                    app.update(Msg::BotsAtOnceSet(Err(why.into())));
                },
                "4\n                               × can't write local.toml:",
            ),
        ];
        for (name, make, value) in states {
            let mut app = sketched();
            select(&mut app, &Line::Mac(Setting::AtOnce));
            make(&mut app);
            let row = format!(" › bots at once                {value}");
            for size in [(60, 20), (80, 24), (120, 40)] {
                for drawn in print(&format!("a number {name}"), &mut app, size) {
                    // The places may stand at the left, and more words at
                    // the right.
                    let at = drawn.iter().position(|row| row.contains("› bots at once"));
                    let shown = &drawn[at.expect("its row")..];
                    for (shown, row) in shown.iter().zip(row.lines()) {
                        assert!(shown.contains(row), "{name}: {}", drawn.join("\n"));
                    }
                }
            }
        }
    }

    #[test]
    fn what_is_said_of_a_line_is_one_sentence() {
        for (line, says) in [
            (
                Line::Mac(Setting::Mouse),
                "   Given to the terminal, a drag selects text.",
            ),
            (
                Line::Mac(Setting::Prompt),
                "   Hidden, it's there again while you write.",
            ),
            (Line::Models, "   :model @bot says which model a bot has."),
            (
                Line::Secret("STRIPE_TEST_KEY".into()),
                "   Only qa's npm test gets it.",
            ),
        ] {
            let mut app = sketched();
            select(&mut app, &line);
            holds(&format!("{line:?} lit"), &mut app, says);
        }
    }

    /// What a value is kept in and who gets it stand over it where you type
    /// it, and so does where a server's goes.
    #[test]
    fn a_value_being_typed() {
        let mut app = sketched();
        select(&mut app, &Line::Secret("STRIPE_TEST_KEY".into()));
        press(&mut app, KeyCode::Enter);
        app.paste("sk_test");
        let typing = "   Kept in this Mac's Keychain and never shown.
   Only qa's npm test gets it.

   STRIPE_TEST_KEY: •••••••▏";
        holds("a secret typed", &mut app, typing);

        let mut app = sketched();
        select(&mut app, &Line::Server("github".into()));
        press(&mut app, KeyCode::Enter);
        app.paste("ghp_1");
        let typing = "   https://github.example/mcp

   github token: •••••▏";
        holds("a token typed", &mut app, typing);
    }

    #[test]
    fn a_long_secret_name_many_bots_and_a_server_that_failed() {
        let mut app = sketched();
        let long = "GITHUB_PERSONAL_ACCESS_TOKEN_FOR_CI";
        let bots = [
            "developer",
            "developer-two",
            "ios-developer",
            "qa",
            "reviewer",
        ];
        let mut sentry = server("sentry", McpConnect::SignIn);
        sentry.last_error = Some("401 Unauthorized".into());
        listed(
            &mut app,
            vec![
                given(long, false, &bots, &["npm run …", "make e2e"]),
                given("STRIPE_TEST_KEY", true, &["qa"], &["npm test"]),
            ],
            vec![sentry],
        );
        select(&mut app, &Line::Secret(long.into()));
        let named = " › GITHUB_PERSONAL_ACCESS_TOKEN_FOR_CI
                               not set here · for developer, developer-two,
                               ios-developer, qa, reviewer";
        for drawn in print("a long name lit", &mut app, (80, 24)) {
            assert_holds(&drawn, named, "a long name");
        }
        let every = "   Only these get it:
   developer · npm run …
   developer · make e2e";
        for size in [(60, 20), (130, 50), (164, 44)] {
            for drawn in print("a long name lit", &mut app, size) {
                assert_holds(&drawn, every, "who gets it");
            }
        }
        select(&mut app, &Line::Server("sentry".into()));
        let failed = "   × failed: 401 Unauthorized
   https://sentry.example/mcp";
        holds("a server that failed", &mut app, failed);
        // A glyph and its word are one status: they stay on one row.
        let narrow = " › sentry                      needs connecting ·
                               ×\u{a0}failed";
        for drawn in print("a server that failed", &mut app, (60, 20)) {
            assert_holds(&drawn, narrow, "its status");
        }
    }

    /// Why stands under what the line says now, in the value column, and only
    /// there.
    #[test]
    fn what_wasnt_kept_or_connected() {
        let failed = |app: &mut App, line: &Line, why: &str| {
            let (line, why) = (line.clone(), why.into());
            app.update(Msg::Secrets(SecretsMsg::Failed { line, why }));
        };
        let short = "a secret's value is at least 8 characters: Forge couldn't tell a shorter \
                     one from other text, to keep it out of what bots and you see";
        let mut app = sketched();
        let stripe = Line::Secret("STRIPE_TEST_KEY".into());
        select(&mut app, &stripe);
        failed(&mut app, &stripe, short);
        for (size, says) in [
            (
                (60, 20),
                " › STRIPE_TEST_KEY             set · for qa · not given
                               yet
                               × a secret's value is at
                               least 8 characters: Forge",
            ),
            (
                (80, 24),
                " › STRIPE_TEST_KEY             set · for qa · not given yet
                               × a secret's value is at least 8 characters:
                               Forge couldn't tell a shorter one from other
                               text, to keep it out of what bots and you see",
            ),
        ] {
            for drawn in print("a value that wasn't kept", &mut app, size) {
                assert_holds(&drawn, says, "why, on its line");
            }
        }

        let mut app = sketched();
        let sentry = Line::Server("sentry".into());
        select(&mut app, &sentry);
        failed(&mut app, &sentry, "sentry refused the sign-in");
        for size in [(60, 20), (80, 24)] {
            for drawn in print("a connection that failed", &mut app, size) {
                let says = " › sentry                      needs connecting
                               × sentry refused the";
                let page = drawn.join("\n");
                assert!(page.contains(says), "{page}");
            }
        }

        let mut app = sketched();
        select(&mut app, &stripe);
        press(&mut app, KeyCode::Enter);
        app.paste("sk_test");
        app.update(Msg::Disconnected);
        for size in [(60, 20), (80, 24)] {
            for drawn in print("cut short as it was typed", &mut app, size) {
                let page = drawn.join("\n");
                assert!(page.contains("× not kept: the"), "{page}");
                assert!(page.contains("   esc go on"), "{page}");
                assert!(!page.contains('•'), "{page}");
            }
        }
    }

    #[test]
    fn what_couldnt_be_read() {
        let mut app = on_factory();
        app.secrets = crate::tui::secrets::SecretsPage::default();
        app.settings.models.status = Status::Unavailable("forged: refused".into());
        app.update(Msg::Secrets(SecretsMsg::Unlisted("forged: refused".into())));
        app.settings.selected = Line::default();
        let says = "   Models
   provider                    × forged: refused

   Secrets and servers
   × can't be read: forged: refused";
        holds("couldn't be read", &mut app, says);
    }

    #[test]
    fn slash_secrets_where_no_bot_is_granted_one() {
        let mut app = on_factory();
        app.secrets = crate::tui::secrets::SecretsPage::default();
        app.open_secrets();
        for size in SIZES {
            for drawn in print("/secrets, loading", &mut app, size) {
                assert!(drawn.join("\n").contains("loading the secrets…"));
            }
        }
        listed(&mut app, Vec::new(), Vec::new());
        for size in SIZES {
            for drawn in print("/secrets, none granted", &mut app, size) {
                assert!(drawn.join("\n").contains("No bot is granted a secret"));
            }
        }
    }

    /// Designer's rule for rows no line stands on: `↓` again and again from
    /// the top shows every row of the page, reading on past the lines.
    #[test]
    fn reading_on_with_down() {
        use crate::tui::view::settings::tests::{fresh, much_used};
        let strip = |row: &str| row.replace('›', " ").trim_end().to_string();
        for (name, fixture) in [
            ("a fresh factory", fresh as fn() -> App),
            ("a secret 40 commands get", much_used),
        ] {
            let mut app = fixture();
            app.update(Msg::Resized {
                width: 80,
                height: 24,
            });
            let mut seen = Vec::new();
            for press_n in 0..60 {
                let drawn = rows(&buffer(&app, &Theme::plain(), 80, 24));
                let what = format!("{name}, after {press_n} × ↓");
                println!("\n== {what}, 80×24, NO_COLOR\n{}", drawn.join("\n"));
                seen.extend(drawn.iter().map(|r| strip(r)));
                let before = (app.settings_line(), app.settings.read);
                press(&mut app, KeyCode::Down);
                if (app.settings_line(), app.settings.read) == before {
                    break;
                }
            }
            // With the last line lit, as it ended.
            let tall = rows(&buffer(&app, &Theme::plain(), 80, 400));
            let mut page = tall[2..tall.len() - 6].iter().map(|r| strip(r));
            let missed = page.find(|row| !seen.contains(row));
            assert_eq!(missed, None, "{name}: never shown");
        }
    }
}
