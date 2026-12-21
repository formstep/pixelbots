//! The Settings screen as drawn (card #71, designer's sketch for card #73):
//! each frame of the sketch at its size, in color and with `NO_COLOR`, and
//! the rows the sketch leaves to words: a width at its end, a width you
//! set, a long secret's name, a server that needs nothing and failed, the
//! parts while they load or can't be listed, and no project linked.

use super::*;
use crate::tui::secrets::SecretsMsg;
use crate::tui::secrets::tests::secret;
use crate::tui::settings::Setting;
use crate::tui::settings::lines::Line;
use crate::tui::settings::lines::tests::{on_factory, select};
use crate::tui::settings::tests::on_settings;

/// The factory the sketch shows: as `on_factory`, its secret not set here.
fn sketched() -> App {
    let mut app = on_factory();
    let servers = app.secrets.servers.clone();
    app.update(Msg::Secrets(SecretsMsg::Listed(
        vec![secret("STRIPE_TEST_KEY", false)],
        servers,
    )));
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

/// Whether some row of `drawn` is `row`.
fn has(drawn: &[String], row: &str) -> bool {
    drawn.iter().any(|r| r == row)
}

const TOP: &str = "     This Mac
     How Forge looks and works on this Mac, kept for next time and never
     shared with your team.

   › details on the chat         off
     details on the board        off
     details on files            off
     details on settings         off
     details on a bot's memory   off
     colors                      on
     the mouse                   Forge takes it
     the sidebar's width         26 columns, by the terminal's width

     Details are each step, run and step numbers, ids, paths and tokens.
     v shows or hides them on their own screen too.

     Projects
     The code the bots work on, each in its folder on this Mac. When a
     message or a card names no project, bots work in the default: the first";

const WIDTH: &str = "     the mouse                   Forge takes it
   › the sidebar's width         ‹ 28 columns ›

     The chat keeps 51 columns in this terminal; 16 to 35 fit here.

     Projects";

const AUTOMATION: &str = "     Projects
     The code the bots work on, each in its folder on this Mac. When a
     message or a card names no project, bots work in the default: the first
     one you linked.
     `forge project link <id> <folder>` in a terminal links one, or moves its
     folder.

     shop                        default
     docs

     Automations on this Mac
     Work that starts on its own when something happens, such as a commit to
     main. Each is a file in the factory's automations/; switching one here
     changes this Mac only.

     review-on-commit            on
   › heal-incident               off after failing

     On a commit to main, it starts reviewer.
     The Runs screen's automations tab shows what it did.";

const LAST: &str = "     MCP servers
     Tools from outside Forge that bots can call, listed in the factory's
     mcp/servers.toml. Some need connecting on this Mac first.

   › github                      token · not connected · × failed
     files                       needs nothing

     ⏎ asks for its token.
     × it failed: 401 Unauthorized
     https://github.example/mcp

     In the factory's files
     The rest of the factory's settings, and the file that holds each. Edit
     them in the factory's folder; a change to permissions waits for your
     yes.

     the factory                 forge.toml · default model, budgets
     lead                        bots/lead/bot.toml · model, permissions
     developer                   bots/developer/bot.toml · model, permissions";

const WIDE: &str = "     Automations on this Mac
     Work that starts on its own when something happens, such as a commit to main. Each is a file in the
     factory's automations/; switching one here changes this Mac only.

     review-on-commit            on
   › heal-incident               off after failing";

const SMALL: &str = "     colors                      on
   › the mouse                   Forge takes it
     the sidebar's width         hidden under 64 columns

     Taken, the wheel scrolls and you drag the sidebar's
     edge in the chat.
     Given back, a drag selects text. /mouse switches it
     too.";

mod the_settings_screens_as_drawn {
    use super::*;

    #[test]
    fn the_top_shows_this_macs_rows_and_the_first_one_switches_on() {
        let mut app = sketched();
        for drawn in print("the top, the first row picked", &mut app, (80, 24)) {
            assert_holds(&drawn, TOP, "the top");
            let footer = drawn.last().expect("a footer");
            assert!(
                footer.starts_with("  ↑/↓ setting   ⏎ switch on   esc screens"),
                "{footer}"
            );
        }
    }

    #[test]
    fn changing_the_sidebars_width() {
        let mut app = sketched();
        select(&mut app, &Line::Mac(Setting::Sidebar));
        let before = print("the sidebar's width picked", &mut app, (80, 24));
        for drawn in before {
            let words = "     The chat's list of channels and bots; under 64 columns it hides.";
            assert!(has(&drawn, words), "{}", drawn.join("\n"));
        }
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Right);
        for drawn in print("changing the sidebar's width", &mut app, (80, 24)) {
            assert_holds(&drawn, WIDTH, "changing the width");
            let footer = drawn.last().expect("a footer");
            assert!(
                footer.starts_with("  ←/→ narrower, wider   ⏎ keep   esc put back"),
                "{footer}"
            );
        }
        for _ in 0..20 {
            press(&mut app, KeyCode::Left);
        }
        for drawn in print("changing the width, at 16 columns", &mut app, (80, 24)) {
            let row = "   › the sidebar's width           16 columns ›";
            assert!(has(&drawn, row), "{}", drawn.join("\n"));
        }
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Enter);
        for drawn in print("a width you set", &mut app, (80, 24)) {
            let row = "   › the sidebar's width         18 columns, as you set it";
            assert!(has(&drawn, row), "{}", drawn.join("\n"));
            let footer = drawn.last().expect("a footer");
            assert!(
                footer.starts_with("  ↑/↓ setting   ⏎ change   d terminal's width"),
                "{footer}"
            );
        }
    }

    #[test]
    fn an_automation_picked_scrolls_past_the_projects_that_cant_be() {
        let mut app = sketched();
        select(&mut app, &Line::Automation("heal-incident".into()));
        for drawn in print("an automation picked", &mut app, (80, 24)) {
            assert_holds(&drawn, AUTOMATION, "an automation");
        }
        for drawn in print("an automation picked", &mut app, (130, 50)) {
            assert_holds(&drawn, WIDE, "an automation, wide");
            assert!(has(&drawn, "     This Mac"), "from the top");
        }
    }

    #[test]
    fn the_last_row_picked_scrolls_to_the_factorys_files_at_the_end() {
        let mut app = sketched();
        select(&mut app, &Line::Server("github".into()));
        for drawn in print("the last row picked", &mut app, (80, 24)) {
            assert_holds(&drawn, LAST, "the page's end");
            let footer = drawn.last().expect("a footer");
            assert!(
                footer.starts_with("  ↑/↓ setting   ⏎ connect   esc screens"),
                "{footer}"
            );
        }
        app.switch_details_of(Screen::Settings);
        for drawn in print("the last row picked, details on", &mut app, (80, 24)) {
            let rows = "     the factory                 forge.toml · [defaults] model, [budgets]
     lead                        bots/lead/bot.toml · [model] model,
                                 [permissions]";
            assert_holds(&drawn, rows, "the files' keys");
        }
        for drawn in print("the last row picked, details on", &mut app, (130, 50)) {
            let row = "     lead                        bots/lead/bot.toml · [model] model, [permissions]";
            assert!(has(&drawn, row), "{}", drawn.join("\n"));
        }
    }

    #[test]
    fn at_60_columns_the_sidebar_is_hidden_and_the_help_wraps() {
        let mut app = sketched();
        select(&mut app, &Line::Mac(Setting::Mouse));
        for drawn in print("the mouse picked", &mut app, (60, 20)) {
            assert_holds(&drawn, SMALL, "60×20");
        }
        select(&mut app, &Line::Automation("review-on-commit".into()));
        print("an automation picked", &mut app, (60, 20));
    }

    #[test]
    fn a_long_secret_name_and_a_server_that_needs_nothing_failed() {
        let mut app = sketched();
        let mut servers = app.secrets.servers.clone();
        servers[1].last_error = Some("spawn failed: no such file or directory".into());
        let mut long = secret("GITHUB_PERSONAL_ACCESS_TOKEN_FOR_CI", true);
        long.last_used_ms = Some(1);
        app.update(Msg::Secrets(SecretsMsg::Listed(
            vec![long, secret("STRIPE_TEST_KEY", false)],
            servers,
        )));
        select(&mut app, &Line::Server("github".into()));
        for drawn in print("a failed server", &mut app, (80, 24)) {
            let failed =
                "     files                       needs nothing · × failed: spawn failed: no
                                 such file or directory";
            assert_holds(&drawn, failed, "a failed server");
        }
        for drawn in print("a long name, a failed server", &mut app, (130, 50)) {
            let long = "     GITHUB_PERSONAL_ACCESS_TOKEN_FOR_CI
                                 set · last given 01:00";
            assert_holds(&drawn, long, "a long name");
            let failed = "     files                       \
                          needs nothing · × failed: spawn failed: no such file or directory";
            assert!(has(&drawn, failed), "{}", drawn.join("\n"));
        }
    }

    /// Designer's rule for rows no line stands on: `↓` again and again from
    /// the top shows every row of the page, reading on past the lines.
    #[test]
    fn reading_on_with_down() {
        use crate::tui::view::settings::tests::{fresh, twelve_projects};
        let strip = |row: &str| row.replace('›', " ").trim_end().to_string();
        for (name, fixture) in [
            ("a fresh factory", fresh as fn() -> App),
            ("12 projects", twelve_projects),
        ] {
            let mut app = fixture();
            app.update(Msg::Resized {
                width: 80,
                height: 24,
            });
            let tall = rows(&buffer(&app, &Theme::plain(), 80, 400));
            let page: Vec<String> = tall[2..tall.len() - 2].iter().map(|r| strip(r)).collect();
            let mut seen = std::collections::HashSet::new();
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
            let missed: Vec<&String> = page.iter().filter(|r| !seen.contains(*r)).collect();
            assert!(missed.is_empty(), "{name}: never shown: {missed:?}");
        }
    }

    #[test]
    fn loading_cant_list_and_no_project() {
        let mut app = on_settings();
        select(&mut app, &Line::Mac(Setting::Sidebar));
        for drawn in print("loading", &mut app, (80, 24)) {
            assert!(has(&drawn, "     Loading the projects…"), "{drawn:?}");
        }
        app.update(Msg::Projects(Ok(Vec::new())));
        for drawn in print("no project linked", &mut app, (80, 24)) {
            assert!(has(&drawn, "     No project linked yet."), "{drawn:?}");
        }
        app.update(Msg::Projects(Err("no factory `acme`".into())));
        for drawn in print("can't list", &mut app, (80, 24)) {
            let row = "     × can't list them: no factory `acme`";
            assert!(has(&drawn, row), "{drawn:?}");
        }
    }
}
