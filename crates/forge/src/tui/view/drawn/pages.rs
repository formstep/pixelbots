//! Every screen as a page of HTML in the colors it's painted in, for a
//! person to look at: a test can say what a screen reads, not whether it
//! looks right. `scripts/tui_pages.sh <folder>` writes them, and a picture
//! of each; `scripts/tui_shots.sh` drives the real thing, more slowly.

use super::*;
use crate::tui::first_launch::tests as launch;
use crate::tui::new_factory::tests as new_factory;
use crate::tui::new_factory::{Field, Made};
use crate::tui::settings::lines::tests::on_factory;
use ratatui::style::Color;
use std::fmt::Write as _;
use std::path::Path;

/// The design canvas's size, a middling terminal, the smallest every screen
/// works in, and the smallest at all.
const SIZES: [(u16, u16); 4] = [(164, 44), (108, 40), (80, 24), (60, 20)];

/// A reply with everything a bot marks up.
const REPORT: &str = "# The retry fix\n\
    The race was in `checkout::retry`: the timer and the test read the clock **twice**. \
    See #61 and [the run](https://ci.example.com/runs/88).\n\n\
    ## What changed\n\
    - `retry` takes the clock as an argument\n\
    - the test uses a *fixed* clock, so it never waits\n  \
      - one helper less in `tests/common.rs`\n\
    1. Run the suite\n\
    2. Merge it\n\n\
    ```rust\n\
    /// Tries again once the timer fires.\n\
    pub fn retry(clock: &dyn Clock, times: u32) -> Result<(), Error> {\n    \
        let wait = Duration::from_millis(250); // was read twice\n    \
        clock.sleep(wait).context(\"the timer\")?;\n    \
        if times > 0 { Ok(()) } else { Err(Error::Late) }\n\
    }\n\
    ```\n\n\
    | Test | Before | After |\n\
    |---|---:|---:|\n\
    | `retry_once` | 1 in 5 failed | passes |\n\
    | `retry_late` | passes | passes |\n\n\
    > The timer fires once per try.\n\n\
    - [x] tests pass\n\
    - [ ] the changelog\n\n\
    ~~Two~~ One thing left: `cargo test --workspace` takes 40 s.";

/// A chat where you asked for something and a bot worked on it in several
/// messages, with a second bot in between.
fn talked() -> App {
    let mut app = chat(
        "I'll run the tests first to see what fails.",
        &[
            ("run_command", "cargo test --workspace"),
            ("read_file", "src/checkout/retry.rs"),
        ],
    );
    let mut say = |id: i64, who: &str, kind: &str, run: Option<&str>, text: &str| {
        let mut said = message(id, "all", who, kind, text);
        said.run_id = run.map(Into::into);
        app.update(posted(id, &said));
    };
    let r1 = Some("r1");
    say(
        50,
        "developer",
        "bot",
        r1,
        "The retry reads the clock twice. Fixing `retry` and its test.",
    );
    say(60, "developer", "bot", r1, REPORT);
    say(
        70,
        "you",
        "you",
        None,
        "Nice. @qa can you check it on the slow machine too?\nIt fails there most.",
    );
    say(
        80,
        "qa",
        "bot",
        None,
        "On it. I'll run `retry_late` a hundred times there.",
    );
    app
}

/// Each screen by its name.
pub(super) fn screens() -> Vec<(&'static str, App)> {
    let mut empty = app();
    empty.update(Msg::Runs(Vec::new()));
    let mut navigating = talked();
    navigating.focus = Focus::Navigating;
    let mut typing = talked();
    crate::tui::keys::tests::type_text(
        &mut typing,
        "@developer please also look at the export endpoint: it times out for shops with more \
         than ten thousand orders, and the log says nothing about why",
    );
    let mut commands = app();
    crate::tui::keys::tests::type_text(&mut commands, "/");
    let on = |screen: Screen| {
        let mut app = talked();
        app.show(screen, Focus::Within);
        app
    };
    let mut files = on(Screen::Files);
    files.update(Msg::Files(FilesMsg::Listed(
        crate::tui::files::tests::knowledge(),
    )));
    files.update(Msg::Files(FilesMsg::Shown {
        id: 1,
        text: Ok(REPORT.into()),
    }));
    let mut on_board = on(Screen::Board);
    on_board.board.column = 2;
    let mut card = on(Screen::Board);
    card.board.column = 2;
    crate::tui::view::board::tests::open_with(&mut card, REPORT);
    let mut picked = launch::asking();
    crate::tui::keys::tests::press(&mut picked, KeyCode::Down);
    let mut answer = launch::answering();
    crate::tui::keys::tests::type_text(&mut answer, "reviews, and keeping CI green");
    let mut refused = new_factory::naming();
    refused.update(Msg::FactoryMade(Made::Refused(
        Field::Factory,
        "There's a factory in ~/factories/shop already. To open it, run `forge factory \
         register ~/factories/shop` in a terminal; for a new one, name another folder."
            .into(),
    )));
    vec![
        ("chat", talked()),
        ("chat-details", detailed(talked())),
        ("chat-empty", empty),
        ("chat-navigating", navigating),
        ("chat-typing", typing),
        ("commands", commands),
        ("ask-command", asking()),
        ("ask-file", file_asking()),
        ("waiting", waiting()),
        ("board", on_board),
        ("card", card),
        ("files", files),
        ("runs", on(Screen::Runs)),
        ("settings", on_factory()),
        ("warning", crate::tui::dialog::tests::removing()),
        ("warning-run", crate::tui::dialog::tests::discarding()),
        ("warning-memory", crate::tui::dialog::tests::forgetting()),
        ("warning-secret", crate::tui::dialog::tests::unsetting()),
        ("warning-server", crate::tui::dialog::tests::disconnecting()),
        ("form", crate::tui::dialog::form::tests::writing()),
        ("form-ticking", crate::tui::dialog::form::tests::ticking()),
        ("form-picking", crate::tui::dialog::form::tests::picking()),
        ("form-filled", crate::tui::dialog::form::tests::filled_in()),
        ("form-refused", crate::tui::dialog::form::tests::refused()),
        ("form-sent", crate::tui::dialog::form::tests::sent()),
        (
            "form-long",
            crate::tui::dialog::form::tests::with_nine_bots(),
        ),
        ("form-missing", crate::tui::dialog::form::tests::missing()),
        ("form-new", crate::tui::board::form_tests::adding()),
        ("form-assign", crate::tui::board::form_tests::assigning()),
        ("form-edit", crate::tui::board::form_tests::editing()),
        (
            "form-cards",
            crate::tui::dialog::form::tests::with_forty_cards(),
        ),
        ("new-factory", new_factory::asked()),
        ("new-factory-refused", refused),
        ("first-launch", picked),
        ("first-launch-answer", answer),
        ("first-launch-bots", launch::picking()),
    ]
}

/// A color as CSS, or `or` where the terminal's own shows.
fn css(color: Color, or: &str) -> String {
    match color {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => or.to_string(),
    }
}

fn page(drawn: &Buffer) -> String {
    let mut html = String::from(
        "<!DOCTYPE html><meta charset=\"utf-8\"><style>body{margin:0;background:#101114}\
         pre{margin:0;font:13px/20px 'JetBrains Mono',Menlo,monospace;font-variant-ligatures:none}\
         div{height:20px;white-space:pre}span{display:inline-block;height:20px;vertical-align:top;\
         width:7.8px;overflow:visible}</style><pre>",
    );
    for row in drawn.content().chunks(usize::from(drawn.area.width)) {
        html.push_str("<div>");
        for cell in row {
            let (mut fg, mut bg) = (css(cell.fg, "#d7dae0"), css(cell.bg, "#101114"));
            if cell.modifier.contains(Modifier::REVERSED) {
                std::mem::swap(&mut fg, &mut bg);
            }
            let mut style = format!("color:{fg};background:{bg}");
            for (modifier, says) in [
                (Modifier::BOLD, ";font-weight:700"),
                (Modifier::ITALIC, ";font-style:italic"),
                (Modifier::UNDERLINED, ";text-decoration:underline"),
                (Modifier::CROSSED_OUT, ";text-decoration:line-through"),
            ] {
                if cell.modifier.contains(modifier) {
                    style.push_str(says);
                }
            }
            let shown = cell.symbol().replace('&', "&amp;").replace('<', "&lt;");
            write!(html, "<span style=\"{style}\">{shown}</span>").expect("a string takes it");
        }
        html.push_str("</div>");
    }
    html
}

#[test]
#[ignore = "writes pages to look at: scripts/tui_pages.sh runs it"]
fn write_every_screen() {
    let folder = std::env::var("FORGE_TUI_PAGES").expect("FORGE_TUI_PAGES names a folder");
    for (name, mut app) in screens() {
        for (width, height) in SIZES {
            app.update(Msg::Resized { width, height });
            for (theme, colors) in [(Theme::color(), ""), (Theme::plain(), "-plain")] {
                let mut drawn = buffer(&app, &theme, width, height);
                crate::tui::view::solid(&mut drawn);
                let file = format!("{name}-{width}x{height}{colors}.html");
                std::fs::write(Path::new(&folder).join(file), page(&drawn)).expect("written");
            }
        }
    }
}
