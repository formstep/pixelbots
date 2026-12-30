//! The Knowledge screen (docs/design/project-files-screens.md, part 5),
//! beside the sketch's rows. To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge the_knowledge_tab_as_drawn -- --nocapture --test-threads 1
//! ```

use super::{assert_holds, buffer, rows};
use crate::tui::app::{App, Effect, Focus, Msg, Screen};
use crate::tui::keys::asks::tests::ask;
use crate::tui::keys::tests::{press, type_text};
use crate::tui::knowledge::KnowledgeMsg;
use crate::tui::knowledge::tests::document;
use crate::tui::opening::{Copied, Opened};
use crate::tui::project::tests::{BIG, SMALL, SMALLEST, resize};
use crate::tui::project_files::tests::NOW;
use crate::tui::theme::Theme;
use crate::tui::view::tests::app;
use forge_proto::{ArtifactInfo, ArtifactKind, LEAD_CHAT};
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App);

const DAY: i64 = 24 * 60 * 60 * 1000;

/// `pgdn` is pressed once the terminal has its size, as that's how far a page
/// goes.
const READ_ON: &str = "The glossary, read on";
const NOT_OPENED: &str = "A decision with a long name that didn't open";
const COPY: &str = "A copy of it opened in your editor";

const STATES: &[State] = &[
    ("The list", glossary),
    ("From the header", || {
        let mut app = glossary();
        app.put_keys(Focus::Navigating);
        app
    }),
    (READ_ON, glossary),
    ("The product", || lit(all(), 2)),
    ("Three pinned, the decision lit", || lit(pinned(), 4)),
    ("Three pinned, the design lit", || lit(pinned(), 3)),
    ("Three pinned, the glossary lit", || lit(pinned(), 1)),
    ("By folder", || {
        let mut app = glossary();
        press(&mut app, KeyCode::Char('t'));
        app
    }),
    ("By folder, the design lit", || {
        let mut app = lit(all(), 3);
        press(&mut app, KeyCode::Char('t'));
        app
    }),
    ("Who made it is cut in the list", || {
        let mut listed = all();
        listed[3].pinned = true;
        for document in &mut listed[2..4] {
            document.by = Some("documentation-writer-of-the-web-shop".into());
        }
        lit(listed, 4)
    }),
    ("Not committed", || {
        let mut listed = all();
        listed[1].by = None;
        listed[1].at_ms = None;
        lit(listed, 2)
    }),
    ("Nothing yet", || opened(Vec::new())),
    ("The list loads", on_the_tab),
    ("A text loads", || opened(all())),
    ("A text that can't be read", || {
        let mut app = opened(all());
        let why = "it's a link, or leads out of its folder";
        shown(&mut app, 1, Err(why.into()));
        app
    }),
    (NOT_OPENED, || {
        came_of_opening(Err("it isn't there any more".into()))
    }),
    (COPY, || {
        came_of_opening(Ok(Opened::Copy(Copied::NotMarkdown)))
    }),
    ("Writing under it", || {
        let mut app = glossary();
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "Add a word for a gift card");
        app
    }),
];

/// The page as you come to it, with three asks waiting.
fn on_the_tab() -> App {
    let mut app = app();
    app.now_ms = NOW - DAY;
    let asks = (7..10).map(|id| ask(id, LEAD_CHAT, "cargo test", &["cargo test"]));
    app.update(Msg::Asks(asks.collect()));
    app.show(Screen::Knowledge, Focus::Within);
    app
}

fn opened(listed: Vec<ArtifactInfo>) -> App {
    let mut app = on_the_tab();
    app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
    app
}

fn shown(app: &mut App, id: u64, text: Result<String, String>) {
    app.update(Msg::Knowledge(KnowledgeMsg::Shown { id, text }));
}

fn glossary() -> App {
    lit(all(), 1)
}

/// `listed`, with document `id` lit and its text.
fn lit(listed: Vec<ArtifactInfo>, id: u64) -> App {
    let mut app = opened(listed);
    app.pick_document(id);
    let text = if id == 1 { GLOSSARY } else { ANOTHER };
    shown(&mut app, id, Ok(text.into()));
    app
}

/// After `⏎` on a decision whose file has a long name.
fn came_of_opening(answer: Result<Opened, String>) -> App {
    let mut listed = all();
    let decision = &mut listed[3];
    decision.title = "49. A card works in its own copy of the repository".into();
    decision.path = "knowledge/adr/0049-a-card-works-in-its-own-copy-of-the-repository.md".into();
    let mut app = lit(listed, 4);
    let opened = press(&mut app, KeyCode::Enter);
    let [Effect::Open(opening)] = opened.as_slice() else {
        panic!("{opened:?}");
    };
    let lit = opening.lit.clone();
    app.update(Msg::Opened { lit, answer });
    app
}

/// The glossary, the design and the first decision pinned.
fn pinned() -> Vec<ArtifactInfo> {
    let mut listed = all();
    for id in [1, 3, 4] {
        listed[id - 1].pinned = true;
    }
    listed
}

/// The sketch's fifteen documents, each by its place as its id.
fn all() -> Vec<ArtifactInfo> {
    let decisions = [
        "1. Orders keep the price they were sold at",
        "2. SQLite on each till",
        "3. A till works without the network",
        "4. Receipts are numbered per till",
        "5. Refunds are orders of their own",
        "6. Tax rates are kept by date",
        "7. One login for each person",
        "8. CSV files use semicolons",
        "9. Pairing needs both screens",
        "10. A shop has one currency",
    ];
    let glossary = "knowledge/GLOSSARY.md".to_string();
    let mut all = vec![
        (
            ArtifactKind::Glossary,
            "Glossary",
            glossary,
            "domain-expert",
            1,
        ),
        (
            ArtifactKind::Product,
            "Product",
            "shop/PRODUCT.md".into(),
            "Onur",
            4,
        ),
        (
            ArtifactKind::Design,
            "Design",
            "shop/DESIGN.md".into(),
            "developer",
            2,
        ),
    ];
    all.extend((1..).zip(decisions).map(|(n, title)| {
        let path = format!("knowledge/adr/{n:04}.md");
        (ArtifactKind::Decision, title, path, "Onur", 23 - n)
    }));
    for (title, name, days) in [("CSV export", "csv", 1), ("Pairing a phone", "pairing", 5)] {
        let path = format!("knowledge/briefs/{name}.md");
        all.push((ArtifactKind::Brief, title, path, "lead", days));
    }
    let made =
        |(id, (kind, title, path, by, days)): (u64, (_, &str, String, &str, i64))| ArtifactInfo {
            by: Some(by.into()),
            run: (by != "Onur").then_some(400 + id),
            at_ms: Some(NOW - DAY - days * DAY),
            ..document(id, kind, title, &path)
        };
    (1..).zip(all).map(made).collect()
}

const GLOSSARY: &str = "\
The words of the shop, and what each one means.

| Term | Meaning |
|---|---|
| Order | What one customer buys at once, paid or not. |
| Refund | Money given back for an order, whole or in part. An order of its own. |
| Till | A device that takes orders in a shop. It has a name and one shop. |
| Pairing | Making a phone or a printer known to a till, once. |
| Shift | The time between opening a till and counting its cash. |
| Customer | Somebody whose name is on an order. An order needs none. |
";

const ANOTHER: &str = "\
A shop sells with it on its first day, without a manual.

- One thing on each screen.
- What costs money says so before it does.
";

#[test]
fn the_knowledge_tab_as_drawn() {
    for (name, state) in STATES {
        for size in [SMALLEST, SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                resize(&mut app, size);
                if *name == READ_ON {
                    press(&mut app, KeyCode::PageDown);
                }
                let shown = rows(&buffer(&app, &t, size.0, size.1));
                println!("\n== {name}, {}×{}, {colors}\n", size.0, size.1);
                println!("{}", shown.join("\n"));
                let of_this = SKETCHES.iter().filter(|sketch| sketch.0 == *name);
                for (_, _, sketch) in of_this.filter(|sketch| sketch.1 == size.0) {
                    assert_holds(&shown, sketch, name);
                }
            }
        }
    }
    for (sketched, ..) in SKETCHES {
        assert!(
            STATES.iter().any(|(name, _)| name == sketched),
            "{sketched}"
        );
    }
}

/// The sketch's rows of a state, in a terminal this wide.
const SKETCHES: &[(&str, u16, &str)] = &[
    (
        "The list",
        60,
        "   chat   activity   used › knowledge   settings   ◆ 3 ^o
────────────────────────────────────────────────────────────
   factory
   Documents
 › Glossary                     domain-expert · yesterday
   Product                                  Onur · dec 21
   Design                              developer · dec 23",
    ),
    (
        "The list",
        60,
        " ❯ Write to lead · @ another bot
────────────────────────────────────────────────────────────
   ↑/↓ document   ⏎ open   tab ask   esc back        ● on",
    ),
    (
        "The list",
        80,
        "   factory   chat   activity   used › knowledge   settings     ◆ 3 waiting ^o
────────────────────────────────────────────────────────────────────────────────
   Documents
 › Glossary                                         domain-expert · yesterday
   Product                                                      Onur · dec 21
   Design                                                  developer · dec 23

   Decisions
   1. Orders keep the price they were sold at                    Onur · dec 3
   2. SQLite on each till                                        Onur · dec 4
   ↓ 10 more
────────────────────────────────────────────────────────────────────────────────
   Glossary
   knowledge/GLOSSARY.md

   The words of the shop, and what each one means.

   Term      Meaning
   ────────  ────────────────────────────────────────────────────────────────",
    ),
    (
        "The list",
        80,
        "   ↑/↓ document   ⏎ open   tab ask   space pin   esc back                ● on",
    ),
    (
        NOT_OPENED,
        60,
        "── × not opened: it isn't there any more ───────────────────",
    ),
    (
        NOT_OPENED,
        80,
        "── × not opened: it isn't there any more ───────────────────────────────────────",
    ),
    (
        COPY,
        60,
        "── opened a copy to read · the file isn't plain Markdown ───",
    ),
    (
        "The list",
        164,
        "    ◆  waiting             3 │   chat    activity    used  › knowledge    settings",
    ),
    (
        "The list",
        164,
        "                             │   Documents                                                    │   Glossary",
    ),
];
