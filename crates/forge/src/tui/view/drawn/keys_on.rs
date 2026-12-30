//! Every page with the keys in each place they can be: among the places, in
//! the page, and in the prompt under it. A person looks at them (`pages`),
//! and `one_cursor` holds each to one lit row.

use super::sidebar::acme::{acme, board};
use super::states::{day_of_runs, logged};
use super::*;
use crate::tui::board::tests::arrives;
use crate::tui::keys::mode::fixtures::FIXTURES;
use crate::tui::knowledge::tests::knowledge;
use crate::tui::places::View;
use crate::tui::settings::lines::tests::on_factory;
use crate::tui::view::factory::tests::acme as at_work;
use forge_proto::ALL;

/// A page, by the name its pictures have, with the keys in it.
pub(super) type Page = (&'static str, fn() -> App);

/// Where the keys can be, by the name a picture has for it.
pub(super) const PLACES: [(&str, Focus); 3] = [
    ("places", Focus::Navigating),
    ("page", Focus::Within),
    ("prompt", Focus::Typing),
];

/// Every page there is, with more in its list than what's lit.
pub(super) const PAGES: &[Page] = &[
    ("board", || {
        let mut app = acme();
        app.show(Screen::Project, Focus::Within);
        app
    }),
    ("project-chat", || {
        let mut app = acme();
        app.go_to_chat("shop", Focus::Typing);
        app
    }),
    ("files", || {
        let mut app = acme();
        app.show(Screen::ProjectFiles, Focus::Within);
        crate::tui::project_files::tests::sends(&mut app, &"- a line\n".repeat(60));
        app
    }),
    ("about", || {
        let mut app = acme();
        app.show(Screen::About, Focus::Within);
        app
    }),
    ("card", || {
        let mut app = acme();
        app.open_card(83);
        app
    }),
    ("work", || {
        let mut app = acme();
        app.go_to_bot("developer", View::Work);
        arrives(&mut app, board(ALL));
        app
    }),
    ("memory", states::remembered),
    ("waiting", || {
        let mut app = acme();
        app.open_waiting();
        arrives(&mut app, board(ALL));
        settle(&mut app);
        app
    }),
    ("knowledge", many_documents),
    ("factory-chat", || {
        let mut app = acme();
        app.go_to_chat(forge_proto::LEAD_CHAT, Focus::Typing);
        app
    }),
    ("activity", at_work),
    ("routines", || {
        let mut app = at_work();
        app.show_part(Part::Routines);
        app
    }),
    ("used", || {
        let mut app = at_work();
        app.show_part(Part::Used);
        app
    }),
    ("runs", day_of_runs),
    ("log", logged),
    ("settings", on_factory),
];

/// A factory's documents with the decisions of a few weeks, on one of them.
fn many_documents() -> App {
    let mut app = acme();
    app.show(Screen::Knowledge, Focus::Within);
    let mut documents = knowledge();
    let decisions = (10..40).map(|n| {
        let title = format!(
            "{}. Bots search and edit files with Forge's own tools",
            n - 9
        );
        let path = format!("knowledge/adr/{n:04}-tools.md");
        document(n, ArtifactKind::Decision, &title, &path)
    });
    documents.extend(decisions);
    app.update(Msg::Knowledge(KnowledgeMsg::Listed(documents)));
    for _ in 0..12 {
        press(&mut app, KeyCode::Down);
    }
    let lit = app.knowledge.current().expect("the lit one").id;
    let text = "Bots search with `rg` and edit with the tools Claude Code has.\n".repeat(60);
    app.update(Msg::Knowledge(KnowledgeMsg::Shown {
        id: lit,
        text: Ok(text),
    }));
    app
}

/// `page` with the keys put on `focus`: into the prompt with `tab`, as you
/// do, so what you write is about the row the page is on.
pub(super) fn with_keys(page: fn() -> App, focus: Focus) -> App {
    let mut app = page();
    if focus == Focus::Typing {
        app.put_keys(Focus::Within);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.focus(), focus, "tab goes to the prompt");
    } else {
        app.put_keys(focus);
    }
    app
}

/// What takes the keys on a page of its own, by its picture's name and what
/// `FIXTURES` calls it.
const ON_A_PAGE: [(&str, &str); 3] = [
    ("models", "choosing factory models"),
    ("log-search", "searching the log"),
    ("secret-value", "typing a secret's value"),
];

/// Each page with the keys in each place, by the name of its pictures.
pub(super) fn screens() -> Vec<(String, App)> {
    let mut all = Vec::new();
    for (name, page) in PAGES {
        for (place, focus) in PLACES {
            let app = with_keys(*page, focus);
            all.push((format!("keys-{name}-{place}"), app));
        }
    }
    let modes = FIXTURES.iter().filter_map(|(mode, app)| {
        let (name, _) = ON_A_PAGE.iter().find(|(_, called)| called == mode)?;
        Some((format!("keys-{name}"), app()))
    });
    all.extend(modes);
    all
}
