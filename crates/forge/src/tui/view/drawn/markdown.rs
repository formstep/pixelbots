//! Markdown on the additional surfaces of #166, not the pinned phone reader
//! examples. Each state prints at the four requested terminal sizes.

use super::sidebar::print;
use super::*;
use crate::tui::card_page::tests::{change, in_backlog};
use forge_proto::Actor;

const CARD: &str = "**Why:** shops in Norway open the CSV in Excel, see `export.rs`.\n\n## What it should do\n- [ ] Semicolons, by the shop's country\n  ```sh\n  cargo test export\n  ```\n- [ ] Say it under the button\n\n| Country | Separator |\n|---|---|\n| Norway, Germany | `;` |\n| all others | `,` |\n\nFormat: https://docs.example.com/csv";
const SHORT: &str =
    "**✓ Done**, _two words_.\n- [ ] Check `export.rs`\n> quoted\n\n```sh\ncargo test export\n```";

const READER: &str = "**✓ Done**, both of them. 2 * 3 stays, and so does *.rs\n\n- ```sh\n  cargo test export\n  ```\n\n> The log says:\n> ```\n> 2 passed\n> ```\n> > so it's in\n\n![Export button](https://docs.example.com/a.png)\n[^1]: a **note**, with its marks read";

type State = (&'static str, fn() -> App, &'static str);

fn card_by(by: Actor) -> App {
    let mut app = in_backlog();
    change(&mut app, |card| {
        card.created_by = by;
        card.description = CARD.into();
    });
    app
}

fn yours() -> App {
    let mut app = in_shop();
    app.update(posted(1, &message(1, "shop", "you", "you", SHORT)));
    app
}

fn empty_chat() -> App {
    let mut app = in_shop();
    app.update(Msg::History {
        channel: "shop".into(),
        page: crate::tui::messages::Page::new(Vec::new()),
    });
    app
}

fn note() -> App {
    let mut app = in_backlog();
    change(&mut app, |card| card.description.clear());
    app.logs.remove("#84");
    app.update(Msg::History {
        channel: "#84".into(),
        page: crate::tui::messages::Page::new(vec![message(1, "#84", "you", "you", SHORT)]),
    });
    app
}

fn about() -> App {
    let mut app = super::project::said();
    for project in &mut app.projects.list {
        project.about =
            "# Why\n**Shops** need _two separators_.\n\n- Norway: `;`\n- Others: `,`".into();
    }
    crate::tui::about::tests::open(&mut app);
    crate::tui::about::tests::listed(&mut app, crate::tui::about::tests::routines());
    crate::tui::about::tests::told(&mut app, Ok(crate::tui::about::tests::used(&[0])));
    app
}

fn memory() -> App {
    let mut app = in_shop();
    app.open_memory("developer");
    app.update(crate::tui::memory::tests::listed(vec![
        crate::tui::memory::tests::memory(
            1,
            "**Seed** [the database](https://example.com).\n- [x] checked\n~~not shipped~~",
        ),
    ]));
    app
}

fn expanded_tainted_memory() -> App {
    let mut app = in_shop();
    app.open_memory("developer");
    let mut memory = crate::tui::memory::tests::memory(1, "# One\n# Two\n# Three\n# Four\n# Five");
    memory.tainted = true;
    app.update(crate::tui::memory::tests::listed(vec![memory]));
    app
}

/// A run whose bot said `said`, picked in the list, and `open` in full
/// where the two don't fit beside each other.
fn struck_run(said: &str, open: bool) -> App {
    let mut app =
        crate::tui::view::factory::tests::on(&crate::tui::factory::Item::Run(153), (120, 40));
    let mut runs = app.runs.clone();
    let run = runs.iter_mut().find(|run| run.number == 153).unwrap();
    run.said = Some(said.into());
    app.update(Msg::Run(Box::new(forge_proto::RunDetail {
        run: run.clone(),
        steps: Vec::new(),
        config_snapshot: "a1c4e02".into(),
        workspace: None,
        said: run.said.clone(),
    })));
    app.update(Msg::Runs(runs));
    app.factory.open = open;
    app
}

/// Bold parts the struck words into several pieces.
const STRUCK_IN_PARTS: &str = "~~Ship **today.** Not tomorrow.~~ Wait for review.";

fn work() -> App {
    let mut app = crate::tui::work::tests::at_work();
    let mut run = run(8, "shop", RunStatus::Running);
    run.bot = "developer".into();
    run.card = Some(41);
    run.said = Some("**Fixed** [the race](https://example.com). ~~Not shipped~~.".into());
    app.update(Msg::Runs(vec![run]));
    app
}

fn literal_file() -> App {
    use crate::tui::project_files::tests::{four, listed, open, sends};
    let mut app = super::project::said();
    open(&mut app);
    let mut file = four().remove(0);
    file.name = "run.txt".into();
    listed(&mut app, vec![file]);
    sends(
        &mut app,
        "# literal heading\n**literal stars**  `ticks`\n- written marker\n```sh\ncargo test\n```",
    );
    app
}

fn asked() -> App {
    let mut app =
        crate::tui::view::factory::tests::on(&crate::tui::factory::Item::Run(149), (120, 40));
    let mut runs = app.runs.clone();
    let run = runs.iter_mut().find(|run| run.number == 149).unwrap();
    run.card = None;
    run.routine = None;
    run.asked = Some("@developer **Why** [now](https://example.com)? ~~Not yet~~.".into());
    app.update(Msg::Runs(runs));
    app.factory.open = true;
    app
}

fn bot_preview() -> App {
    let mut app = in_shop();
    for bot in &mut app.bots {
        bot.description = "**Writes** [the code](https://example.com)".into();
    }
    crate::tui::keys::tests::type_text(&mut app, "@de");
    app
}

const STATES: &[State] = &[
    (
        "A fence before a pipe separator",
        || said("~~~sh | log\n---|---\n@qa #62\n~~~\n@lead #63"),
        "@lead #63",
    ),
    (
        "An ordinary table ends at a new quote",
        || said("| A |\n|---|\n> | `x @qa #62` | @lead #63"),
        "| `x @qa #62` | @lead #63",
    ),
    (
        "Expanded Markdown with a visible taint explanation",
        expanded_tainted_memory,
        "! Saved after its run read untrusted content",
    ),
    (
        "A struck run summary and selected detail",
        || struck_run("~~Ship today~~", true),
        "~~Ship today~~",
    ),
    (
        "A summary struck in parts, in the list",
        || struck_run(STRUCK_IN_PARTS, false),
        // At 60 columns `…` stands for its end.
        "~~Ship today. Not tomorrow.",
    ),
    (
        "A summary struck in parts, the run opened",
        || struck_run(STRUCK_IN_PARTS, true),
        "~~Ship today. Not tomorrow.~~",
    ),
    (
        "Your card text, at the start",
        || card_by(Actor::You),
        "Why:",
    ),
    (
        "Your card text, read to the end",
        || card_by(Actor::You),
        "Format:",
    ),
    (
        "A bot's card text",
        || card_by(Actor::Bot("lead".into())),
        "Why:",
    ),
    ("Reader drawing, at the start", || said(READER), "✓ Done"),
    (
        "Reader drawing, read to the end",
        || said(READER),
        "[^1]: a note",
    ),
    ("Your chat message", yours, "✓ Done"),
    ("Your note on a card", note, "✓ Done"),
    ("Full muted Project About", about, "Shops"),
    (
        "A memory's preview and Markdown detail",
        memory,
        "Seed the database.",
    ),
    (
        "A compact excerpt on Work",
        work,
        "Fixed the race. ~~Not shipped~~.",
    ),
    ("A compact run's asked", asked, "Why now? ~~Not yet~~."),
    (
        "A bot's compact description",
        bot_preview,
        "Writes the code",
    ),
    ("A literal run.txt", literal_file, "# literal heading"),
    (
        "The literal prompt",
        || {
            let mut app = in_shop();
            crate::tui::keys::tests::type_text(&mut app, "**draft** `command`");
            app
        },
        "**draft** `command`",
    ),
    (
        "Someone's card text",
        || {
            let mut app = card_by(Actor::You);
            let stale = &mut app.board.detail.as_mut().unwrap().card;
            stale.version = 1;
            stale.description = "An earlier text.".into();
            app
        },
        "someone",
    ),
    (
        "A memory that failed to load",
        || {
            let mut app = in_shop();
            app.open_memory("developer");
            app.memory.failed = Some("the database is busy".into());
            app
        },
        "can't be read: the database is busy",
    ),
    ("An empty chat", empty_chat, "Nothing here yet."),
];

#[test]
fn markdown_narrow_code_as_drawn() {
    let text = "> > 1. ~~~\n> > 日 日\t日\n> > ~~~";
    for (t, name) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
        let words = crate::tui::view::words::Words {
            text,
            links: Vec::new(),
            you: Vec::new(),
            t: &t,
            width: 10,
        };
        let rows = words.page();
        println!("\n== Twice-quoted numbered code, 10 text columns, {name}\n");
        for row in &rows {
            println!("{}", row.line);
            assert!(row.line.width() <= 10);
        }
        assert_eq!(
            rows.iter()
                .map(|row| row.line.to_string().matches('日').count())
                .sum::<usize>(),
            3
        );
    }
}

#[test]
fn page_recipient_blocks_as_drawn() {
    use crate::tui::composer::Outgoing;
    use forge_text::markup::{Block, Reply, read};

    for (name, text, table, fence) in [
        (
            "Page recipient before an ordinary table",
            "| A |\n|---|\n| ` @developer #62` |",
            1,
            0,
        ),
        (
            "Page recipient before an outerless table",
            "A | B\n-- | --\n` @developer #62` | x",
            1,
            0,
        ),
        (
            "Page recipient before a quoted table",
            "> A | B\n> -- | --\n> ` @developer #62` | x",
            1,
            0,
        ),
        (
            "Page recipient before a numbered quoted fence",
            "1. item\n    > ~~~\n    > @developer #62\n    > ~~~",
            0,
            1,
        ),
        (
            "Page recipient before a literal pipe row",
            "| ` #62` |",
            0,
            0,
        ),
        (
            "Page recipient beside ordinary prose",
            "ordinary words\nabout ` #62` and #63",
            0,
            0,
        ),
    ] {
        let whole = Outgoing {
            bot: Some("qa".into()),
            ..Outgoing::in_chat("shop", text)
        }
        .whole();
        let blocks = read(&whole, Reply::Whole);
        assert_eq!(
            blocks
                .iter()
                .filter(|b| matches!(b, Block::Table(_)))
                .count(),
            table,
            "{whole:?}"
        );
        assert_eq!(
            blocks
                .iter()
                .filter(|b| matches!(b, Block::Fence(_)))
                .count(),
            fence,
            "{whole:?}"
        );
        for size in [(60, 20), (80, 24), (120, 40), (164, 44)] {
            let mut app = in_shop();
            app.update(posted(1, &message(1, "shop", "you", "you", &whole)));
            app.update(Msg::Resized {
                width: size.0,
                height: size.1,
            });
            for rows in print(name, &mut app, size) {
                let shown = rows.join("\n");
                assert!(shown.contains("@qa"), "{name}, {size:?}: {shown}");
                if table > 0 || fence > 0 {
                    assert!(
                        shown.contains("@developer #62"),
                        "{name}, {size:?}: {shown}"
                    );
                }
            }
        }
    }
}

#[test]
fn markdown_surfaces_as_drawn() {
    for (name, state, expected) in STATES {
        for size in [(60, 20), (80, 24), (120, 40), (164, 40)] {
            let mut app = state();
            app.update(Msg::Resized {
                width: size.0,
                height: size.1,
            });
            if name.starts_with("Your card") || name.ends_with("card text") {
                press(
                    &mut app,
                    if name.contains("end") {
                        KeyCode::End
                    } else {
                        KeyCode::Home
                    },
                );
            }
            if name.starts_with("Reader drawing") {
                app.put_keys(Focus::Within);
                if !name.contains("end") {
                    // This fixture has no earlier history to fetch.
                    let _ = app.scroll_chat(isize::MIN);
                }
            }
            if *name == "Full muted Project About" {
                press(&mut app, KeyCode::End);
            }
            for rows in print(name, &mut app, size) {
                let shown = rows.join("\n");
                if *name == "An empty chat" {
                    assert!(!shown.contains("loading…"), "{name}, {size:?}: {shown}");
                }
                assert!(shown.contains(expected), "{name}, {size:?}: {shown}");
                if !name.contains("literal") {
                    assert!(!shown.contains("**"), "{name}, {size:?}: {shown}");
                }
                if name.starts_with("Reader drawing") {
                    let row = rows.iter().find(|row| row.contains(expected)).unwrap();
                    assert!(
                        row.split_once(expected)
                            .unwrap()
                            .0
                            .trim_end()
                            .ends_with('│'),
                        "{row}"
                    );
                }
                if name.starts_with("Your ") {
                    let row = rows.iter().find(|row| row.contains(expected)).unwrap();
                    if name.starts_with("Your card") {
                        let starts = beside(row).starts_with(&format!("   {expected}"));
                        assert!(starts, "{name}, {size:?}: {row}");
                        continue;
                    }
                    let before = row.split_once(expected).unwrap().0.trim_end();
                    assert!(before.ends_with('▌'), "{name}, {size:?}: {row}");
                }
            }
        }
    }
}
