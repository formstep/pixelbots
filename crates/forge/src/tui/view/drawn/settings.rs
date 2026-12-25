//! The Settings screen as drawn (card #71, designer's sketch for card #73):
//! each frame of the sketch at its size, in color and with `NO_COLOR`, and
//! the rows the sketch leaves to words: a width at its end, a width you
//! set, a long secret's name, a server that needs nothing and failed, the
//! parts while they load or can't be listed; the projects, with what's
//! said of each one's folder (card #117); and what came of `⏎` on the last
//! line of a long list (card #82, designer's sketch for #87).

use super::*;
use crate::tui::secrets::SecretsMsg;
use crate::tui::secrets::tests::secret;
use crate::tui::settings::Setting;
use crate::tui::settings::lines::Line;
use crate::tui::settings::lines::tests::{on_factory, project, select};
use crate::tui::settings::tests::on_settings;
use crate::tui::view::settings::tests::results::{
    UNREACHED, answer, ask, fifteen_of_each, routine_line,
};
use forge_proto::ProjectInfo;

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

const TOP: &str = "   This Mac
   How Forge looks and works on this Mac, kept for next time and never shared
   with your team.

 › details on the chat         off
   details on projects         off
   details on files            off
   details on settings         off
   details on a bot's memory   off
   colors                      on
   the mouse                   Forge takes it
   the prompt                  shown
   the list's width            26 columns, by the terminal's width

   Details are each step, run and step numbers, ids, paths and tokens.
   v shows or hides them on their own screen too.";

const WIDTH: &str = "   the prompt                  shown
 › the list's width            ‹ 28 columns ›

   The right side keeps 51 columns in this terminal; 16 to 35 fit here.

   Projects";

const ROUTINE: &str = "   shop                        main
   docs

   Routines on this Mac
   Work that starts on its own when something happens, such as a commit to
   main. Each is a file in the factory's routines/; switching one here
   changes this Mac only.

   review-on-commit            on
 › heal-incident               off after failing

   On a commit to main, it starts reviewer.
   The factory page shows what it did.";

const PROJECTS: &str = "   Projects
   What the bots work on: each project has its board, and a folder on this
   Mac or none. When a message or a card names no project, it goes to the
   main one.
   In a terminal, `forge project` makes and changes them, and `forge folder`
   says where their folders are on this Mac.
";

const LAST: &str = "   MCP servers
   Tools from outside Forge that bots can call, listed in the factory's
   mcp/servers.toml. Some need connecting on this Mac first.

 › github                      token · not connected · × failed
   files                       needs nothing

   ⏎ asks for its token.
   × it failed: 401 Unauthorized
   https://github.example/mcp

   In the factory's files
   The rest of the factory's settings, and the file that holds each. Edit
   them in the factory's folder; a change to permissions waits for your yes.

   the factory                 forge.toml · default model, budgets
   lead                        bots/lead/bot.toml · model, permissions
   developer                   bots/developer/bot.toml · model, permissions";

const WIDE: &str = "   Routines on this Mac
   Work that starts on its own when something happens, such as a commit to main. Each is a file in the
   factory's routines/; switching one here changes this Mac only.

   review-on-commit            on
 › heal-incident               off after failing";

const SMALL: &str = "   colors                      on
 › the mouse                   Forge takes it
   the prompt                  shown
   the list's width            hidden under 64 columns

   Taken, the wheel scrolls and you drag the edge of a
   project's list.
   Given back, a drag selects text. /mouse switches it
   too.";

const ROUTINE_HELP: &str = "
   On a commit to main, it starts reviewer.
   The factory page shows what it did.";

/// The rows of the lines `of` a list not picked, each with `value`.
fn others(name: &str, of: std::ops::RangeInclusive<usize>, value: &str) -> String {
    let row = |n| format!("   {:<28}{value}", format!("{name}-{n}"));
    let rows: Vec<String> = of.map(|n| row(n).trim_end().to_string()).collect();
    rows.join("\n")
}

mod the_settings_screens_as_drawn {
    use super::*;

    /// The sketch's frames of a routine, each a whole body: the last of 15
    /// picked, and `⏎` failed or worked.
    #[test]
    fn what_came_of_enter_on_the_last_of_15_routines() {
        let worked = " › routine-15                  off
                               routine-15 is off on this Mac";
        let worked_60 = " › routine-15                  off
                               routine-15 is off on this
                               Mac";
        let failed = " › routine-15                  on
                               × forge: can't reach forged: No such file or
                               directory (os error 2)";
        let failed_60 = " › routine-15                  on
                               × forge: can't reach
                               forged: No such file or
                               directory (os error 2)";
        let list = |of| others("routine", of, "on");
        for (came, size, body) in [
            (
                Ok(()),
                (80, 24),
                [&list(2..=14), worked, ROUTINE_HELP].join("\n"),
            ),
            (
                Err(UNREACHED),
                (80, 24),
                [&list(3..=14), failed, ROUTINE_HELP].join("\n"),
            ),
            (
                Ok(()),
                (60, 20),
                [&list(7..=14), worked_60, ROUTINE_HELP].join("\n"),
            ),
            (
                Err(UNREACHED),
                (60, 20),
                [&list(8..=14), failed_60, ROUTINE_HELP].join("\n"),
            ),
        ] {
            came_on(&routine_line(15), came, size, &body);
        }
    }

    /// `came` of `⏎` on `line`, drawn: the body's rows are `body`.
    fn came_on(line: &Line, came: Result<(), &str>, size: (u16, u16), body: &str) {
        let mut app = fifteen_of_each();
        app.update(Msg::Resized {
            width: size.0,
            height: size.1,
        });
        ask(&mut app, line);
        answer(&mut app, line, came);
        if let (Line::Routine(name), Ok(())) = (line, came) {
            // As the list forged's event has loaded again says.
            let mut list = app.routines.list.clone().expect("listed");
            for a in list.routines.iter_mut().filter(|a| a.name == *name) {
                a.switch = forge_proto::RoutineSwitch::Off;
            }
            let listed = crate::tui::routines::RoutinesMsg::Listed(list);
            app.update(Msg::Routines(listed));
        }
        let what = if came.is_ok() { "worked" } else { "failed" };
        for drawn in print(&format!("⏎ on {line:?} {what}"), &mut app, size) {
            // Under the page are its prompt's two rows.
            assert_eq!(drawn[2..drawn.len() - 4].join("\n"), body, "{line:?}");
        }
    }

    #[test]
    fn the_top_shows_this_macs_rows_and_the_first_one_switches_on() {
        let mut app = sketched();
        for drawn in print("the top, the first row picked", &mut app, (80, 24)) {
            assert_holds(&drawn, TOP, "the top");
            let footer = drawn.last().expect("a footer");
            assert!(
                footer.starts_with("   ↑/↓ setting   tab ask   ⏎ switch on   esc screens"),
                "{footer}"
            );
        }
    }

    #[test]
    fn the_prompt_hidden_here_gives_the_page_its_rows() {
        let mut app = sketched();
        select(&mut app, &Line::Mac(Setting::Prompt));
        for size in [(80, 24), (60, 20)] {
            for drawn in print("the prompt picked", &mut app, size) {
                assert!(has(&drawn, " › the prompt                  shown"));
            }
        }
        press(&mut app, KeyCode::Enter);
        for size in [(80, 24), (60, 20)] {
            for drawn in print("the prompt, hidden", &mut app, size) {
                let row = " › the prompt                  hidden until you write";
                assert!(has(&drawn, row), "{}", drawn.join("\n"));
                let rules = drawn.iter().filter(|row| row.starts_with('─'));
                assert_eq!(rules.count(), 2, "the header's and the footer's");
                assert!(has(&drawn, "   ⇧tab hides and shows it too."));
            }
        }
    }

    #[test]
    fn changing_the_lists_width() {
        let mut app = sketched();
        select(&mut app, &Line::Mac(Setting::ListWidth));
        let before = print("the list's width picked", &mut app, (80, 24));
        for drawn in before {
            let words =
                "   A project's cards, beside its chat; under 64 columns one of the two shows.";
            assert!(has(&drawn, words), "{}", drawn.join("\n"));
        }
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Right);
        for drawn in print("changing the list's width", &mut app, (80, 24)) {
            assert_holds(&drawn, WIDTH, "changing the width");
            let footer = drawn.last().expect("a footer");
            assert!(
                footer.starts_with("   ←/→ narrower, wider   ⏎ keep   esc put back"),
                "{footer}"
            );
        }
        for _ in 0..20 {
            press(&mut app, KeyCode::Left);
        }
        for drawn in print("changing the width, at 16 columns", &mut app, (80, 24)) {
            let row = " › the list's width              16 columns ›";
            assert!(has(&drawn, row), "{}", drawn.join("\n"));
        }
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Enter);
        for drawn in print("a width you set", &mut app, (80, 24)) {
            let row = " › the list's width            18 columns, as you set it";
            assert!(has(&drawn, row), "{}", drawn.join("\n"));
            let footer = drawn.last().expect("a footer");
            assert!(
                footer.starts_with("   ↑/↓ setting   tab ask   ⏎ change   d terminal's width"),
                "{footer}"
            );
        }
    }

    /// The projects as designer had them for card #117, read only: the main
    /// one first and the others by name; a folder that isn't on this Mac is
    /// said with details on or off.
    #[test]
    fn the_projects_and_their_folders() {
        let elsewhere = |main| ProjectInfo {
            path: None,
            ..project("shop", main)
        };
        let faq = ProjectInfo {
            name: "faq".into(),
            folder: None,
            path: None,
            ..project("faq", false)
        };
        let listed = [project("web", false), faq, project("shop", true)];
        let mut app = sketched();
        app.update(Msg::Projects(Ok(listed.to_vec())));
        let folded = "   shop                        main
   faq
   web";
        let whole = "   shop                        main · /code/shop
   faq                         no folder
   web                         /code/web";
        let missing = "   shop                        main · folder shop isn't linked here
   faq
   web";
        for size in [(80, 40), (130, 50)] {
            select(&mut app, &Line::Routine("review-on-commit".into()));
            for drawn in print("the projects", &mut app, size) {
                if size.0 == 80 {
                    assert_holds(&drawn, &format!("{PROJECTS}\n{folded}"), "80 columns");
                }
                assert_holds(&drawn, folded, "the projects");
            }
            app.switch_details_of(Screen::Settings);
            for drawn in print("the projects, details on", &mut app, size) {
                assert_holds(&drawn, whole, "their folders");
            }
            app.switch_details_of(Screen::Settings);
        }

        let mut app = sketched();
        let mut listed = listed;
        listed[2] = elsewhere(true);
        app.update(Msg::Projects(Ok(listed.to_vec())));
        select(&mut app, &Line::Routine("review-on-commit".into()));
        for drawn in print("a folder not on this Mac", &mut app, (80, 24)) {
            assert_holds(&drawn, missing, "a folder not on this Mac");
        }
        for drawn in print("a folder not on this Mac", &mut app, (60, 24)) {
            let wrapped = "   shop                        main · folder shop isn't
                               linked here";
            assert_holds(&drawn, wrapped, "60 columns");
        }
    }

    #[test]
    fn a_routine_picked_scrolls_past_the_projects() {
        let mut app = sketched();
        select(&mut app, &Line::Routine("heal-incident".into()));
        for drawn in print("a routine picked", &mut app, (80, 24)) {
            assert_holds(&drawn, ROUTINE, "a routine");
        }
        for drawn in print("a routine picked", &mut app, (130, 50)) {
            assert_holds(&drawn, WIDE, "a routine, wide");
            assert!(has(&drawn, "   This Mac"), "from the top");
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
                footer.starts_with("   ↑/↓ setting   tab ask   ⏎ connect   esc screens"),
                "{footer}"
            );
        }
        app.switch_details_of(Screen::Settings);
        for drawn in print("the last row picked, details on", &mut app, (80, 24)) {
            let rows = "   the factory                 forge.toml · [defaults] model, [budgets]
   lead                        bots/lead/bot.toml · [model] model,
                               [permissions]";
            assert_holds(&drawn, rows, "the files' keys");
        }
        for drawn in print("the last row picked, details on", &mut app, (130, 50)) {
            let row =
                "   lead                        bots/lead/bot.toml · [model] model, [permissions]";
            assert!(has(&drawn, row), "{}", drawn.join("\n"));
        }
    }

    #[test]
    fn at_60_columns_the_list_is_hidden_and_the_help_wraps() {
        let mut app = sketched();
        select(&mut app, &Line::Mac(Setting::Mouse));
        for drawn in print("the mouse picked", &mut app, (60, 20)) {
            assert_holds(&drawn, SMALL, "60×20");
        }
        select(&mut app, &Line::Routine("review-on-commit".into()));
        print("a routine picked", &mut app, (60, 20));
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
            let failed = "   files                       needs nothing · × failed: spawn failed: no
                               such file or directory";
            assert_holds(&drawn, failed, "a failed server");
        }
        for drawn in print("a long name, a failed server", &mut app, (130, 50)) {
            let long = "   GITHUB_PERSONAL_ACCESS_TOKEN_FOR_CI
                               set · last given 01:00";
            assert_holds(&drawn, long, "a long name");
            let failed = "   files                       \
                          needs nothing · × failed: spawn failed: no such file or directory";
            assert!(has(&drawn, failed), "{}", drawn.join("\n"));
        }
    }

    /// Designer's rule for rows no line stands on: `↓` again and again from
    /// the top shows every row of the page, reading on past the lines.
    #[test]
    fn reading_on_with_down() {
        use crate::tui::view::settings::tests::{fresh, idle_servers};
        let strip = |row: &str| row.replace('›', " ").trim_end().to_string();
        for (name, fixture) in [
            ("a fresh factory", fresh as fn() -> App),
            ("40 idle servers", idle_servers),
        ] {
            let mut app = fixture();
            app.update(Msg::Resized {
                width: 80,
                height: 24,
            });
            let tall = rows(&buffer(&app, &Theme::plain(), 80, 400));
            let page: Vec<String> = tall[2..tall.len() - 6].iter().map(|r| strip(r)).collect();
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
    fn loading_and_cant_list() {
        let mut app = on_settings();
        app.projects = crate::tui::projects::Projects::default();
        select(&mut app, &Line::Mac(Setting::ListWidth));
        for drawn in print("loading", &mut app, (80, 24)) {
            assert!(has(&drawn, "   Loading the projects…"), "{drawn:?}");
        }
        app.update(Msg::Projects(Err("no factory `acme`".into())));
        for drawn in print("can't list", &mut app, (80, 24)) {
            let row = "   × can't list them: no factory `acme`";
            assert!(has(&drawn, row), "{drawn:?}");
        }
    }
}
