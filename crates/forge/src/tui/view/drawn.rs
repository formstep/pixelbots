//! The chat and Waiting as whole screens, beside the sketch they're built
//! from (DESIGN.md), Knowledge and a run's steps where they scroll, Settings
//! (`settings`), and your `@all` as you send it (`an_all_you_send_as_drawn`)
//! and while it goes on (both in `roll_call`). To look at them, all or one
//! by its test's name:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge the_chat_screens_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_cards_page_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_commands_ask_in_a_small -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_run_that_waits_in_a_short -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_finished_card_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge no_room_for_its_message_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge work_on_its_way_in_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_card_in_done_that_lacks_something_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_message_to_a_card_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_roll_call_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge the_projects_screens_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_projects_files_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge what_a_project_is_about_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge what_a_bot_wrote_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge the_header_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge the_places_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge every_other_page_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_bots_page_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_bots_memory_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge drawn::faces -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge the_knowledge_tab_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge the_settings_screens_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge your_limits_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge the_limit_switch_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge after_the_review_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_question_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_plan_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge a_new_bot_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge the_usage_page_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge your_previous_message_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge what_your_answers_leave_as_drawn -- --nocapture --test-threads 1
//! ```

use super::tests::{app, beside, buffer, in_shop};
use crate::tui::activity::tests::{call, event};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Focus, Msg, Part, Screen};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::shop_board;
use crate::tui::keys::asks::tests::{ask, settle, show};
use crate::tui::keys::tests::{press, run};
use crate::tui::knowledge::KnowledgeMsg;
use crate::tui::knowledge::tests::document;
use crate::tui::theme::Theme;
use forge::when::clock;
use forge_proto::{
    ApprovalInfo, ArtifactKind, Ask, AskTarget, AskedWrite, DiffKind, DiffLine, FileOp, Keep,
    RunStatus,
};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Modifier;

mod about;
mod after_limit;
mod after_review;
mod answers;
mod arriving;
pub(super) mod asks;
mod card;
mod card_comments;
mod done;
mod faces;
mod forms;
mod header;
mod in_done;
mod keys_on;
mod knowledge;
mod limits;
mod markdown;
mod markdown_files;
mod memory;
mod mentions;
mod new_bot;
mod one_cursor;
mod pages;
mod plan;
mod pointer;
mod previous;
mod project;
mod project_files;
mod projects;
mod prompts;
mod question;
mod requests;
mod roll_call;
mod saying_no;
mod settings;
mod sidebar;
mod small;
mod states;
mod to_card;
mod usage;
mod words;
mod work;
mod written;

const SAID: &str = "I found the cause. **Checks:**\n\
    - `cargo test` fails in `checkout::retry` one run in five, because the retry races the \
    timer and the test reads the clock twice\n\
    - see #61 and #61\n\n\
    ```\nfn retry() {\n    sleep(1);\n}\n```";

/// The chat where you asked developer for something and `said` is what it
/// wrote before `calls`.
fn chat(said: &str, calls: &[(&str, &str)]) -> App {
    let mut app = in_shop();
    app.update(Msg::Board(BoardMsg::Loaded(shop_board())));
    app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Waiting)]));
    let yours = "Fix the flaky checkout test, see #61";
    app.update(posted(1, &message(1, "shop", "you", "you", yours)));
    let mut reply = message(10, "shop", "developer", "bot", said);
    reply.run_id = Some("r1".into());
    app.update(posted(10, &reply));
    let calls = calls.iter().zip(1..);
    let events = calls.map(|((tool, on), seq)| event(seq, 20, &call("r1", tool, on)));
    app.update(Msg::Activity(events.collect()));
    let ended = message(40, "shop", "forge", "forge", "run #1 ended");
    app.update(posted(40, &ended));
    app
}

fn worked() -> App {
    chat(
        SAID,
        &[
            ("read_skill", "forge-rust-style/SKILL.md"),
            ("list_files", "."),
            ("list_files", "crates/forge"),
            ("read_file", "src/lib.rs"),
            ("propose_glossary_term", "knowledge/GLOSSARY.md: Order"),
            ("github__create_issue", r#"{"title":"x"}"#),
            ("run_command", "cargo test"),
        ],
    )
}

fn command_ask() -> ApprovalInfo {
    ask(
        7,
        "shop",
        "cargo test --workspace --locked",
        &["cargo test …"],
    )
}

fn asking() -> App {
    let mut app = worked();
    show(&mut app, vec![command_ask()]);
    app
}

/// developer would change a file: a short diff, and why.
pub(super) fn file_ask() -> ApprovalInfo {
    let line = |kind, line, text: &str| DiffLine {
        kind,
        line,
        text: text.into(),
    };
    let mut asked = ask(8, "shop", "", &["files.write"]);
    if let Ask::Permission(p) = &mut asked.ask {
        p.tool = "edit_file".into();
        p.reason = Some("the test reads the clock twice".into());
        p.keep = Keep::Rules(vec!["files.write".into()]);
        p.target = AskTarget::File {
            op: FileOp::Write,
            path: "src/checkout/retry.rs".into(),
            write: Some(AskedWrite {
                new: false,
                empty: false,
                added: 2,
                removed: 1,
                diff: vec![
                    line(DiffKind::Kept, 12, "fn retry() {"),
                    line(DiffKind::Removed, 13, "    sleep(1);"),
                    line(DiffKind::Added, 13, "    clock.advance(RETRY);"),
                    line(DiffKind::Kept, 14, "}"),
                    line(DiffKind::Gap, 40, ""),
                    line(DiffKind::Added, 55, "    // the timer fires once"),
                ],
                more: 0,
            }),
        };
    }
    asked
}

fn file_asking() -> App {
    let mut app = worked();
    show(&mut app, vec![file_ask()]);
    app
}

fn waiting() -> App {
    let mut app = worked();
    app.update(Msg::Asks(vec![command_ask(), file_ask()]));
    app.open_waiting();
    press(&mut app, KeyCode::Down);
    settle(&mut app);
    app
}

/// The rows of a drawn screen, its times made one.
fn rows(drawn: &Buffer) -> Vec<String> {
    drawn
        .content()
        .chunks(usize::from(drawn.area.width))
        .map(|row| {
            let row: String = row.iter().map(ratatui::buffer::Cell::symbol).collect();
            row.replace(&clock(1), "01:00").trim_end().to_string()
        })
        .collect()
}

/// `app` in a terminal of 80×24.
fn in_80_columns(app: &mut App, t: &Theme) -> Vec<String> {
    app.update(Msg::Resized {
        width: 80,
        height: 24,
    });
    rows(&buffer(app, t, 80, 24))
}

/// Whether `rows` holds the rows of `sketch`, one right after another, over
/// their whole width or right of the sidebar.
fn assert_holds(rows: &[String], sketch: &str, what: &str) {
    let sketch: Vec<&str> = sketch.lines().collect();
    let whole = rows.windows(sketch.len()).any(|w| w == sketch);
    let page: Vec<&str> = rows.iter().map(|row| beside(row)).collect();
    assert!(
        whole || page.windows(sketch.len()).any(|w| w == sketch),
        "{what} isn't as sketched:\n{}\n\nthe sketch:\n{}",
        rows.join("\n"),
        sketch.join("\n")
    );
}

/// 80×50, details on, `NO_COLOR`: from the bot's words to the prompt's rule.
const PLAIN: &str = r#"     │ • `cargo test` fails in `checkout::retry` one run in five, because the
     │   retry races the timer and the test reads the clock twice
     │ • see #61 and #61
     │
     │ │ fn retry() {
     │ │     sleep(1);
     │ │ }

       read     skill forge-rust-style/SKILL.md
       list     .
       list     crates/forge
       read     src/lib.rs
       propose  term Order
       call     github create_issue {"title":"x"}
       run      cargo test

       forge 01:00 · run #1 ended


     ◆ developer wants to run a command

   │
   │ $ cargo test --workspace --locked
   │
   │ in       /code/shop
   │ reason   check the fix
   │

     as       you, on this Mac

       1  allow once
       2  allow for this run · recommended
       3  always allow `cargo test …` for developer, on this Mac
       4  always allow, and share with the team · proposes developer's
          bot.toml
       n  deny · say why if you like
       e  edit the command first


────────────────────────────────────────────────────────────────────────────────"#;

/// The same in color, where a background marks the code and the box.
const COLOR: &str = r"     │ • see #61 and #61
     │
     │   fn retry() {
     │       sleep(1);
     │   }

       read     skill forge-rust-style/SKILL.md";
const COLOR_ASK: &str = r"       forge 01:00 · run #1 ended


     ◆ developer wants to run a command


     $ cargo test --workspace --locked

     in       /code/shop
     reason   check the fix


     as       you, on this Mac

       1  allow once";

/// Details off, the same size: a short chat's four spare rows stand above
/// the ask's blank row and the top of its panel.
const FOLDED: &str = r"     ▌ you
     ▌ Fix the flaky checkout test, see #61

   ▚▄▞ developer
     │ I found the cause. Checks:";
const FOLD: &str = r"     │ │ }
       · 4 reads · 1 command · 2 other steps

       forge 01:00 · run #1 ended


     ◆ developer wants to run a command";

const SMALL: &str = r"       forge 01:00 · run #1 ended

     ◆ developer wants to run a command
     $ cargo test --workspace --locked
     in       /code/shop
     reason   check the fix
     as       you, on this Mac
       1  allow once
       2  allow for this run · recommended
       3  always allow `cargo test …` for developer, on this Mac
       4  always allow, and share with the team · proposes developer's
          bot.toml
       n  deny · say why if you like
       e  edit the command first
────────────────────────────────────────────────────────────────────────────────";

const SMALL_FOLDED: &str = r"     ▌ Fix the flaky checkout test, see #61

   ▚▄▞ developer
     │ I found the cause. Checks:
     │ • `cargo test` fails in `checkout::retry` one run in five, because the
     │   retry races the timer and the test reads the clock twice
     │ • see #61 and #61
     │
     │ │ fn retry() {
     │ │     sleep(1);
     │ │ }
       · 4 reads · 1 command · 2 other steps

       forge 01:00 · run #1 ended";

const FILE: &str = r"     ◆ developer wants to write a file

   │
   │ src/checkout/retry.rs
   │
   │   12   fn retry() {
   │   13 -     sleep(1);
   │   13 +     clock.advance(RETRY);
   │   14   }
   │      ⋯ 40 unchanged lines
   │   55 +     // the timer fires once
   │
   │ reason   the test reads the clock twice
   │

     in       the project
     write    changes the file: takes away 1 line, adds 2
     as       you

       1  allow once
       2  allow for this run · recommended
       3  always allow `files.write` for developer, on this Mac
       4  always allow, and share with the team · proposes developer's
          bot.toml
       n  deny · say why if you like
";

const SMALL_FILE: &str = r"       ◆ wants to write a file
       src/checkout/retry.rs
         12   fn retry() {
         13 -     sleep(1);
         13 +     clock.advance(RETRY);
         14   }
            ⋯ 40 unchanged lines
         55 +     // the timer fires once
       reason   the test reads the clock twice
       in the project · write changes the file: takes away 1 line, adds 2 ·
       as you
         1  allow once
         2  allow for this run · recommended
         3  always allow `files.write` for developer, on this Mac
         4  always allow, and share with the team · proposes developer's
            bot.toml
         n  deny · say why if you like";

/// `app` with its chat's details on.
fn detailed(mut app: App) -> App {
    app.switch_details();
    app
}

/// Each screen is a test of its own, so one can be printed by itself.
mod the_chat_screens_as_drawn {
    use super::*;

    const BIG: (u16, u16) = (80, 50);
    const SMALL_SIZE: (u16, u16) = (80, 24);

    /// Prints `app`'s screen, in color and without, and returns it.
    fn print(name: &str, app: &App, size: (u16, u16)) -> [Vec<String>; 2] {
        [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")].map(|(theme, colors)| {
            let drawn = rows(&buffer(app, &theme, size.0, size.1));
            let text = drawn.join("\n");
            println!("\n== {name}, {}×{}, {colors}\n{text}", size.0, size.1);
            drawn
        })
    }

    /// Whether `drawn` holds each of `words`, in this order.
    fn assert_in_order(drawn: &[String], words: &[&str]) {
        let mut rows = drawn.iter();
        for word in words {
            assert!(
                rows.any(|row| row.contains(word)),
                "no {word:?} in its place:\n{}",
                drawn.join("\n")
            );
        }
    }

    /// Card #55: what the top of a chat says of its older messages. The
    /// chat starts on the screen's row 2 at 80×24, 4 at 108×50.
    #[test]
    fn older_messages() {
        use crate::tui::messages::tests::{older, opened, page, to_the_top};
        for (size, top) in [(SMALL_SIZE, 2), (BIG, 4)] {
            let above = |name: &str, app: &App, held: [&str; 3]| {
                for drawn in print(name, app, size) {
                    assert_eq!(drawn[top..top + 3], held, "{name}, {size:?}");
                    assert_eq!(drawn[top + 3], "", "one blank row, {name}");
                }
            };
            let mut app = opened(450, size);
            to_the_top(&mut app);
            let loading = "       ⋯ loading older messages…";
            above("loading older messages", &app, ["", "", loading]);
            older(&mut app, Err("forged closed the connection".into()));
            print("they didn't load", &app, size);
            press(&mut app, KeyCode::PageUp);
            above("trying again", &app, ["", "", loading]);
            older(&mut app, Err("the disk is full ".repeat(12).trim().into()));
            print("a long reason", &app, size);
            press(&mut app, KeyCode::PageUp);
            print("a long reason, after pgup", &app, size);

            let mut app = opened(201, size);
            to_the_top(&mut app);
            older(&mut app, Ok(page("all", 201, Some(2))));
            print("the first of 201 messages", &app, size);
        }
    }

    /// Card #65: the `/` menu, all of it and narrowed to `/cancel`, which
    /// `/c` shows with others and `/ca` alone.
    #[test]
    fn the_command_palette() {
        for typed in ["/", "/c", "/ca"] {
            let mut app = in_shop();
            crate::tui::keys::tests::type_text(&mut app, typed);
            for size in [SMALL_SIZE, (130, 50)] {
                for drawn in print(&format!("the palette, {typed}"), &app, size) {
                    let of = |row: &String| row.contains("/cancel run") && row.contains("stop a");
                    let shown = drawn.iter().any(|row| row.contains("/cancel"));
                    assert_eq!(shown, drawn.iter().any(of), "{typed} at {size:?}");
                    assert!(shown || typed == "/", "{typed} at {size:?}");
                }
            }
        }
    }

    /// Card #95: where a message without `@` goes, in the empty prompt of the
    /// factory's chat and of a project's, and a bot by its name in the `@`
    /// list.
    #[test]
    fn the_lead_screens() {
        use crate::tui::projects::tests::{listed, project, shop};
        let with_a_lead = || {
            let mut app = in_shop();
            let mut bots = app.bots.clone();
            let lead = bots.iter_mut().find(|bot| bot.id == "lead");
            lead.expect("Travis").description = "Turns requests into specs".into();
            app.update(Msg::Bots(bots));
            app.update(listed(vec![
                shop(&["developer"]),
                project("incidents", &["developer", "qa"]),
                project("night", &["qa"]),
            ]));
            app
        };
        for (open, asks) in [
            ("all", "Write to lead · @ another bot · / commands"),
            ("incidents", "Write to incidents · @ a bot · / commands"),
            ("night", "Write to night · @ a bot · / commands"),
        ] {
            let mut app = with_a_lead();
            app.open(open);
            for size in [SMALL_SIZE, (130, 50)] {
                for drawn in print(&format!("{open}, nothing written"), &app, size) {
                    assert_in_order(&drawn, &[asks]);
                }
            }
        }
        let mut app = with_a_lead();
        app.show(crate::tui::app::Screen::Knowledge, Focus::Within);
        print("the knowledge's prompt", &app, SMALL_SIZE);
        // In its own chat every message without a name is the lead's.
        let about = "Travis · Turns requests into specs";
        for (open, typed, listed) in [
            ("all", "@", None),
            ("night", "@", Some(about)),
            ("night", "@tra", Some(about)),
        ] {
            let mut app = with_a_lead();
            app.open(open);
            crate::tui::keys::tests::type_text(&mut app, typed);
            for size in [SMALL_SIZE, (130, 50)] {
                for drawn in print(&format!("{typed} in {open}"), &app, size) {
                    let row = drawn.iter().find(|row| row.contains("@lead"));
                    let holds = listed.is_none_or(|about| row.is_some_and(|r| r.contains(about)));
                    assert!(holds && row.is_some() == listed.is_some(), "{row:?}");
                }
            }
        }
    }

    /// Card #70: a run of 107 steps, six of them failed, at its newest,
    /// paged back once, and at its first step; always with its details.
    /// `failed`'s 107 steps, six of them failed.
    fn of_107_steps(failed: &forge_proto::RunSummary) -> forge_proto::RunDetail {
        use crate::tui::view::tests::{detail, step};
        use forge_proto::{StepKind, StepStatus};
        let mut d = detail(failed);
        d.steps = (1..=107)
            .map(|n| {
                let status = match n {
                    58 | 83 | 85 | 86 | 87 | 97 => StepStatus::Failed,
                    _ => StepStatus::Finished,
                };
                let what = format!("run_command cargo test --test t{n}");
                step(n, StepKind::ToolCall, Some("run_command"), &what, status)
            })
            .collect();
        d
    }

    #[test]
    fn runs_a_run_of_107_steps() {
        let mut app = in_shop();
        let mut failed = run(41, "shop", RunStatus::Failed);
        failed.tokens_in = 1_200_000;
        failed.tokens_out = 48_000;
        failed.error = Some("cargo test exited 101".into());
        app.update(Msg::Runs(vec![
            failed.clone(),
            run(40, "shop", RunStatus::Completed),
            run(39, "@developer", RunStatus::Completed),
        ]));
        app.open_part(Part::Runs);
        app.update(Msg::Run(Box::new(of_107_steps(&failed))));
        let summary = "steps 58, 83, 85, 86, 87, 97 failed";
        for size in [SMALL_SIZE, (130, 50)] {
            app.update(Msg::Resized {
                width: size.0,
                height: size.1,
            });
            app.steps_from = None;
            for drawn in print("runs, 107 steps at the newest", &app, size) {
                let words = ["steps, saved as they ran", summary, "earlier steps · "];
                assert_in_order(&drawn, &[&words[..], &["107 "]].concat());
                assert!(!drawn.iter().any(|row| row.contains("later steps")));
            }
            press(&mut app, KeyCode::PageUp);
            for drawn in print("runs, 107 steps, a page back", &app, size) {
                assert_in_order(&drawn, &[summary, "earlier steps", "later steps"]);
            }
            for _ in 0..107 {
                press(&mut app, KeyCode::PageUp);
            }
            for drawn in print("runs, 107 steps from the first", &app, size) {
                assert_in_order(&drawn, &[summary, "1   run", "later steps · 6 failed"]);
                assert!(!drawn.iter().any(|row| row.contains("earlier steps")));
            }
        }
    }

    /// Card #70: with 8 runs, the selected one tainted, the list under
    /// 30 rows keeps a third of the page, so the steps keep their rows. A
    /// page back at 80×24 there are four: two steps, and what is cut above
    /// and below them.
    #[test]
    fn runs_eight_runs_and_a_tainted_one() {
        let mut app = in_shop();
        let mut tainted = run(41, "shop", RunStatus::Failed);
        tainted.tainted = true;
        tainted.taint_sources = vec!["a web page".into()];
        tainted.error = Some("cargo test exited 101".into());
        let mut runs = vec![tainted.clone()];
        runs.extend(
            (34..=40)
                .rev()
                .map(|n| run(n, "shop", RunStatus::Completed)),
        );
        app.update(Msg::Runs(runs));
        app.open_part(Part::Runs);
        app.update(Msg::Run(Box::new(of_107_steps(&tainted))));
        let size = SMALL_SIZE;
        app.update(Msg::Resized {
            width: size.0,
            height: size.1,
        });
        for drawn in print("runs, 8 runs, a tainted one at its newest", &app, size) {
            let words = [
                "! it read a web page",
                "steps, saved as they ran",
                "earlier steps",
                "107 ",
            ];
            assert_in_order(&drawn, &words);
        }
        press(&mut app, KeyCode::PageUp);
        for drawn in print("runs, 8 runs, a tainted one a page back", &app, size) {
            assert_in_order(&drawn, &["earlier steps", "103 run", "… 4 later steps"]);
        }
        for drawn in print("runs, two rows more", &app, (80, 26)) {
            let words = ["earlier steps", "104 run", "… 3 later steps"];
            assert_in_order(&drawn, &words);
        }
    }

    /// The last of more documents than show is the list's last row.
    #[test]
    fn knowledge_on_the_last_one() {
        let mut app = in_shop();
        app.show(Screen::Knowledge, Focus::Within);
        let named = |id| {
            let title = format!("spec {id}");
            document(id, ArtifactKind::Brief, &title, "knowledge/briefs/s.md")
        };
        let listed = (10..50).map(named).collect();
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
        for _ in 10..50 {
            press(&mut app, KeyCode::Down);
        }
        for size in [SMALL_SIZE, (164, 40)] {
            for drawn in print("knowledge, the last one", &app, size) {
                assert_in_order(&drawn, &["spec 48", "› spec 49"]);
            }
        }
    }

    #[test]
    fn a_command_ask_with_details_on() {
        let app = detailed(asking());
        let [color, plain] = print("a command ask, details on", &app, BIG);
        assert_holds(&plain, PLAIN, "the chat, NO_COLOR");
        assert_holds(&color, COLOR, "the chat");
        assert_holds(&color, COLOR_ASK, "the ask");
    }

    #[test]
    fn a_command_ask_with_details_off() {
        let [_, plain] = print("a command ask, details off", &asking(), BIG);
        assert_holds(&plain, FOLDED, "your message");
        assert_holds(&plain, FOLD, "the spare rows");
    }

    #[test]
    fn a_command_ask_in_a_small_terminal() {
        let [on, _] = print("details on", &detailed(asking()), SMALL_SIZE);
        let [off, _] = print("details off", &asking(), SMALL_SIZE);
        assert_holds(&on, SMALL, "the ask at 80×24, details on");
        assert_holds(&off, SMALL, "the ask at 80×24, details off");
    }

    #[test]
    fn nothing_asked() {
        print("nothing asked, details on", &detailed(worked()), SMALL_SIZE);
        let [_, plain] = print("nothing asked, details off", &worked(), SMALL_SIZE);
        assert_holds(&plain, SMALL_FOLDED, "the chat after the ask");
    }

    #[test]
    fn a_file_ask() {
        let [_, plain] = print("a file ask", &file_asking(), BIG);
        assert_holds(&plain, FILE, "the file ask");
        print("a file ask", &file_asking(), SMALL_SIZE);
    }

    #[test]
    fn waiting_with_a_file_ask() {
        for size in [BIG, SMALL_SIZE] {
            let [color, plain] = print("Waiting", &waiting(), size);
            if size == BIG {
                assert_holds(&color, SMALL_FILE, "the file ask");
            } else {
                // What's cut of the file is counted; the answers never are.
                let words = ["⋯ 2 more lines · forge approval show 8", "n  deny"];
                assert_in_order(&color, &words);
            }
            // Without color the lit ask has an edge, and so has its box.
            let edges = " │     ◆ wants to write a file\n │   │ src/checkout/retry.rs";
            assert_holds(&plain, edges, "the file ask, NO_COLOR");
        }
    }

    /// The same rows without color, where the code block has an edge.
    fn plain_of(sketch: &str) -> String {
        sketch
            .replace("     │   sh", "     │ │ sh")
            .replace("     │   cargo", "     │ │ cargo")
    }

    #[test]
    fn a_message_with_everything_marked_up() {
        let app = said(MARKED);
        let [color, plain] = print("everything marked up", &app, BIG);
        assert_holds(&color, MARKED_BIG, "the message");
        assert_holds(&plain, &plain_of(MARKED_BIG), "the message, NO_COLOR");
    }

    #[test]
    fn a_message_with_everything_marked_up_in_a_small_terminal() {
        let app = said(MARKED);
        let [color, plain] = print("everything marked up", &app, SMALL_SIZE);
        let last = MARKED_BIG.find("     │ 1. Release").unwrap();
        let end = &MARKED_BIG[last..];
        assert_holds(&color, end, "the message's end");
        assert_holds(&plain, &plain_of(end), "its end, NO_COLOR");
        let [color, plain] = print("the same, all of it", &app, (60, 48));
        assert_holds(&color, MARKED_SMALL, "the message");
        assert_holds(&plain, &plain_of(MARKED_SMALL), "the message, NO_COLOR");
    }

    #[test]
    fn a_table_too_wide_for_the_pane() {
        let app = said(JOBS);
        let [color, plain] = print("a table too wide", &app, (60, 20));
        assert_holds(&color, JOBS_SMALL, "the table");
        assert_holds(&plain, JOBS_SMALL, "the table, NO_COLOR");
        print("a table too wide", &app, BIG);
    }

    #[test]
    fn a_fence_alone_and_a_line_set_in_deep() {
        let fence = "```rust\nfn main() {}\n```";
        let app = detailed(chat(fence, &[("run_command", "cargo run")]));
        let [_, plain] = print("a fence as the whole message", &app, SMALL_SIZE);
        let alone = "   ▚▄▞ developer 01:00 · run #1\n     │ │ rust\n     │ │ fn main() {}\n\n       \
                     run      cargo run";
        assert_holds(&plain, alone, "a fence as the whole message");

        let deep = format!("{}a line set in deeper than the pane", " ".repeat(40));
        let app = chat(&format!("Look:\n{deep}\n- and a list\n  - in a list"), &[]);
        let [color, _] = print("a line set in deep", &app, (60, 20));
        let half = " ".repeat(25);
        let capped = format!(
            "     │ Look:\n     │ {half}a line set in deeper than\n     │ {half}the pane\n     \
             │ • and a list\n     │   • in a list"
        );
        assert_holds(&color, &capped, "a line set in deep");
    }
}

/// A message with everything a bot can mark up (card #54's sketch).
pub(super) const MARKED: &str = "\
# Retry fix, ready for review
It *read the clock twice*; ~~sleep longer~~ **one clock** fixes it. See #61.

## What I checked
| Check | Result | Where |
|---|---|---:|
| `cargo test` | passes, 40 runs in a row | `checkout::retry` |
| `cargo clippy` | no warnings | workspace |

### Left to do
1. Release note
   - [x] drafted
   - [ ] read by @qa
2. Merge after #62

> A retry must not outlive its checkout, whoever started it and however late.

```sh
cargo test checkout
```

Read [the retry guide](https://docs.example.com/checkout/retry) first.
---
<think> stays, and so does &amp;.";

const MARKED_BIG: &str = "   ▚▄▞ developer
     │ Retry fix, ready for review
     │ ───────────────────────────
     │ It read the clock twice; ~~sleep longer~~ one clock fixes it. See #61.
     │
     │ What I checked
     │ Check           Result                                Where
     │ ──────────────  ────────────────────────  ─────────────────
     │ `cargo test`    passes, 40 runs in a row  `checkout::retry`
     │ `cargo clippy`  no warnings                       workspace
     │
     │ Left to do
     │ 1. Release note
     │    • [x] drafted
     │    • [ ] read by @qa
     │ 2. Merge after #62
     │
     │ ▎ A retry must not outlive its checkout, whoever started it and
     │ ▎ however late.
     │
     │   sh
     │   cargo test checkout
     │
     │ Read the retry guide (https://docs.example.com/checkout/retry) first.
     │ ──────────────────────────────────────────────────────────────────────
     │ <think> stays, and so does &amp;.";

const MARKED_SMALL: &str = "   ▚▄▞ developer
     │ Retry fix, ready for review
     │ ───────────────────────────
     │ It read the clock twice; ~~sleep longer~~ one
     │ clock fixes it. See #61.
     │
     │ What I checked
     │ Check           Result                       Where
     │ ──────────────  ───────────────  ─────────────────
     │ `cargo test`    passes, 40 runs  `checkout::retry`
     │                 in a row
     │
     │ `cargo clippy`  no warnings              workspace
     │
     │ Left to do
     │ 1. Release note
     │    • [x] drafted
     │    • [ ] read by @qa
     │ 2. Merge after #62
     │
     │ ▎ A retry must not outlive its checkout, whoever
     │ ▎ started it and however late.
     │
     │   sh
     │   cargo test checkout
     │
     │ Read the retry guide
     │ (https://docs.example.com/checkout/retry) first.
     │ ──────────────────────────────────────────────────
     │ <think> stays, and so does &amp;.";

/// A table whose columns don't fit beside each other.
const JOBS: &str = "\
| Job | Runs on | Last result | Report |
|---|---|---|---|
| nightly | this Mac, at 02:00 | 2 failed, both in `checkout::retry` | \
https://ci.example.com/forge/runs/2026-12-19/nightly |
| weekly | this Mac, on Sunday | passed | |";

const JOBS_SMALL: &str = "     │ Job          nightly
     │ Runs on      this Mac, at 02:00
     │ Last result  2 failed, both in `checkout::retry`
     │ Report       https://ci.example.com/forge/runs/202
     │              6-12-19/nightly
     │
     │ Job          weekly
     │ Runs on      this Mac, on Sunday
     │ Last result  passed
     │ Report";

/// The chat where developer wrote `said` and nothing else is.
fn said(said: &str) -> App {
    let mut app = in_shop();
    app.update(Msg::Board(BoardMsg::Loaded(shop_board())));
    app.update(posted(1, &message(1, "shop", "developer", "bot", said)));
    app
}
