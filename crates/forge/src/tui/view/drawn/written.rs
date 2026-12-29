//! The project's files a bot wrote, named under its message in the chat (the
//! end of part 3 of docs/design/project-files-screens.md). To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge what_a_bot_wrote_as_drawn -- --nocapture --test-threads 1
//! ```

use super::project::said;
use super::{assert_holds, buffer, rows};
use crate::tui::activity::tests::{call, event};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Effect, Focus, Msg, Request, Screen};
use crate::tui::keys::tests::{press, run};
use crate::tui::mouse::tests::click_on;
use crate::tui::project::tests::{BIG, SMALL, SMALLEST, resize};
use crate::tui::project_files::ProjectFilesCall;
use crate::tui::project_files::tests::{NOW, four, listed};
use crate::tui::theme::Theme;
use forge_proto::{FileInfo, LEAD_CHAT, RunStatus, StepStatus};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Modifier;

/// A tool, what it acted on and what came of it.
type Call = (&'static str, &'static str, StepStatus);

const DONE: StepStatus = StepStatus::Finished;
const NO: StepStatus = StepStatus::Failed;

fn write(file: &'static str) -> Call {
    ("write_kept_file", file, DONE)
}

fn refused(file: &'static str) -> Call {
    ("write_kept_file", file, NO)
}

fn twelve_reads() -> Vec<Call> {
    vec![("read_file", "notes.md", DONE); 12]
}

/// `chat` with `shop` having `files`, where a bot wrote and then made
/// `calls`.
fn chat(chat: &str, files: Vec<FileInfo>, calls: &[Call]) -> App {
    let mut app = said();
    app.now_ms = NOW;
    listed(&mut app, files);
    app.go_to_chat(chat, Focus::Typing);
    app.update(Msg::Runs(vec![run(1, chat, RunStatus::Completed)]));
    let mut reply = message(10, chat, "qa", "bot", "Nine sites, the likeliest first.");
    reply.run_id = Some("r1".into());
    app.update(posted(10, &reply));
    let events = calls.iter().zip(1..).map(|((tool, on, status), seq)| {
        let mut call = call("r1", tool, on);
        call.status = *status;
        event(seq, 20 + seq, &call)
    });
    app.update(Msg::Activity(events.collect()));
    app
}

fn with(first: &[Call], more: Vec<Call>) -> Vec<Call> {
    first.iter().copied().chain(more).collect()
}

/// What was done, and the row that says it.
fn states() -> Vec<(&'static str, Vec<Call>, &'static str)> {
    let site = write("websites.md");
    vec![
        ("A file", vec![write("plan.md")], "· wrote plan.md"),
        (
            "A marked file, after reading",
            with(&[site], twelve_reads()),
            "· wrote ! websites.md · 12 reads",
        ),
        (
            "One file twice, by its name and its number",
            vec![site, write("7")],
            "· wrote ! websites.md",
        ),
        (
            "Two files",
            with(&[site, write("plan.md")], twelve_reads()),
            "· wrote 2 files · 12 reads",
        ),
        (
            "A removed file",
            with(&[write("notes.md")], twelve_reads()),
            "· wrote notes.md · 12 reads",
        ),
        (
            "A removed file, by its number",
            vec![write("12")],
            "· wrote project file 12",
        ),
        (
            "A refused write",
            vec![refused("websites.md")],
            "· 1 step · × 1 failed",
        ),
        (
            "A refused write, after reading",
            with(&[refused("websites.md")], twelve_reads()),
            "· 12 reads · 1 other step · × 1 failed",
        ),
        (
            "A refused write, then one that worked",
            vec![refused("plan.md"), write("plan.md")],
            "· wrote plan.md · 1 other step · × 1 failed",
        ),
    ]
}

#[test]
fn list_fences_as_drawn() {
    for (prefix, marker) in [
        ("- ", "•"),
        ("1. ", "1."),
        ("- 1. ", "• 1."),
        ("\t- ", "    •"),
    ] {
        for (theme, colors, code_edge) in [
            (Theme::color(), "color", "  "),
            (Theme::plain(), "NO_COLOR", "│ "),
        ] {
            for size in [(80, 24), (120, 40)] {
                let mut app = chat("shop", four(), &[]);
                resize(&mut app, size);
                let indent =
                    " ".repeat(prefix.bytes().map(|b| if b == b'\t' { 4 } else { 1 }).sum());
                let text = format!(
                    "{prefix}```sh\n{indent}@qa #7\n{indent}  extra indent\n```\n@developer after #62"
                );
                let reply = message(11, "shop", "qa", "bot", &text);
                app.update(posted(11, &reply));
                let shown = rows(&buffer(&app, &theme, size.0, size.1));
                println!(
                    "\n== List fence {prefix:?}, {colors}, {}×{}\n{}",
                    size.0,
                    size.1,
                    shown.join("\n")
                );
                let opening = format!("     │ {marker} {code_edge}sh");
                assert_holds(&shown, &opening, "the item's marker stands beside code");
                let code_line = format!("     │ {indent}{code_edge}@qa #7");
                assert_holds(&shown, &code_line, "code stays literal under its item");
                let extra = code_line.replace("@qa #7", "  extra indent");
                assert_holds(&shown, &extra, "extra code indentation survives");
                assert_holds(
                    &shown,
                    "     │ @developer after #62",
                    "words after the fence",
                );
            }
        }
    }
}

#[test]
fn what_a_bot_wrote_as_drawn() {
    for (name, calls, says) in states() {
        for size in [SMALLEST, SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = chat("shop", four(), &calls);
                resize(&mut app, size);
                let shown = rows(&buffer(&app, &t, size.0, size.1));
                println!("\n== {name}, {}×{}, {colors}\n", size.0, size.1);
                println!("{}", shown.join("\n"));
                assert_holds(&shown, &format!("       {says}"), name);
            }
        }
    }
    let calls = [refused("7"), write("websites.md"), write("12")];
    let mut app = chat("shop", four(), &calls);
    app.switch_details();
    for size in [SMALLEST, SMALL, BIG] {
        resize(&mut app, size);
        let shown = rows(&buffer(&app, &Theme::color(), size.0, size.1));
        println!("\n== The steps opened, {}×{}\n", size.0, size.1);
        println!("{}", shown.join("\n"));
        let steps = "
       write    websites.md · failed
       write    websites.md
       write    project file 12
";
        assert_holds(&shown, steps, "the steps opened");
    }
}

/// The columns of `words` in the row they're in, and that row.
fn place(app: &App, words: &str) -> (std::ops::Range<u16>, u16) {
    let shown = rows(&buffer(app, &Theme::color(), 80, 24));
    let found = shown.iter().enumerate().find_map(|(y, row)| {
        let before = &row[..row.find(words)?];
        Some((before.chars().count(), y))
    });
    let (x, y) = found.unwrap_or_else(|| panic!("no {words}:\n{}", shown.join("\n")));
    let column = |n: usize| u16::try_from(n).expect("on the screen");
    (column(x)..column(x + words.chars().count()), column(y))
}

fn is_underlined(app: &App, words: &str) -> bool {
    let (columns, y) = place(app, words);
    let drawn = buffer(app, &Theme::color(), 80, 24);
    let mut cells = columns.map(|x| drawn[(x, y)].modifier);
    cells.all(|m| m.contains(Modifier::UNDERLINED))
}

#[test]
fn what_opens_is_underlined_and_its_mark_isnt() {
    let app = chat("shop", four(), &[write("websites.md")]);
    assert!(is_underlined(&app, "websites.md"));
    assert!(!is_underlined(&app, "! "));
    let two = [write("websites.md"), write("notes.md")];
    assert!(is_underlined(&chat("shop", four(), &two), "2 files"));
    assert!(!is_underlined(&chat("shop", Vec::new(), &two), "2 files"));
    let gone = chat("shop", four(), &[write("notes.md")]);
    assert!(!is_underlined(&gone, "notes.md"));
}

/// Which file a click on `words` leads to, if it leads to the files.
fn leads_to(mut app: App, words: &str) -> Option<String> {
    resize(&mut app, SMALL);
    click_on(&mut app, words);
    let there = app.screen == Screen::ProjectFiles;
    app.lit_file()
        .filter(|_| there)
        .map(|file| file.name.clone())
}

#[test]
fn a_click_on_what_it_wrote_opens_it_and_one_beside_it_the_steps() {
    let shop = |calls: &[Call]| chat("shop", four(), calls);
    let plan = [write("plan.md"), ("read_file", "a.md", DONE)];
    let name = |name: &str| Some(name.to_string());
    assert_eq!(leads_to(shop(&plan), "plan.md"), name("plan.md"));
    assert_eq!(leads_to(shop(&plan), "1 read"), None);
    let site = [write("websites.md")];
    assert_eq!(leads_to(shop(&site), "! web"), name("websites.md"));
    // The last that's still there.
    let both = [write("websites.md"), write("plan.md")];
    assert_eq!(leads_to(shop(&both), "2 files"), name("plan.md"));
    let one_gone = [write("websites.md"), write("notes.md")];
    assert_eq!(leads_to(shop(&one_gone), "2 files"), name("websites.md"));

    let mut app = shop(&[write("notes.md")]);
    resize(&mut app, SMALL);
    click_on(&mut app, "notes.md");
    let shown = rows(&buffer(&app, &Theme::color(), 80, 24)).join("\n");
    assert!(shown.contains("write    notes.md"), "{shown}");
}

/// Runs in the factory's chat write the main project's files.
#[test]
fn what_was_written_from_the_factorys_chat_opens_in_the_main_project() {
    let mut app = chat(LEAD_CHAT, four(), &[write("plan.md")]);
    resize(&mut app, SMALL);
    let effects = click_on(&mut app, "plan.md");
    let read = Request::ProjectFiles(ProjectFilesCall::Read {
        project: "shop".into(),
        number: 5,
        name: "plan.md".into(),
    });
    assert!(effects.contains(&Effect::Request(read)), "{effects:?}");
    assert_eq!(app.current, "shop");
    press(&mut app, KeyCode::Esc);
    let on_its_views = (Screen::ProjectFiles, Focus::Navigating);
    assert_eq!((app.screen, app.focus()), on_its_views);
}

/// Where it doesn't all fit, what else it did is counted in fewer words
/// first, and the name goes before it's cut.
#[test]
fn a_long_name_is_whole_or_gone() {
    let mut files = four();
    files[0].name = "websites-that-could-link-to-shop1.md".into();
    let mut calls = with(&[write("7")], twelve_reads());
    let says = |calls: &[Call], width: u16| {
        let mut app = chat("shop", files.clone(), calls);
        resize(&mut app, (width, 24));
        let shown = rows(&buffer(&app, &Theme::color(), width, 24));
        let row = shown.into_iter().find(|row| row.starts_with("       · "));
        row.expect("the line").trim().to_string()
    };
    let name = "· wrote ! websites-that-could-link-to-shop1.md";
    assert_eq!(says(&calls, 80), format!("{name} · 12 reads"));
    calls.extend([("run_command", "ls", DONE), ("ask_bot", "qa", NO)]);
    let shorter = format!("{name} · 14 steps · × 1 failed");
    assert_eq!(says(&calls, 80), shorter);
    assert_eq!(says(&calls, 60), "· 15 steps · × 1 failed");
}
