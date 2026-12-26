//! What came last of the review (card #179,
//! docs/design/terminal-after-review-screens.md): a project's name alone in
//! the prompt. To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge after_the_review_as_drawn -- --nocapture --test-threads 1
//! ```

use super::{buffer, rows};
use crate::tui::app::{App, Msg};
use crate::tui::keys::tests::{type_text, with_bots};
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::theme::Theme;

const SIZES: [(u16, u16); 3] = [(60, 20), (80, 24), (164, 44)];

/// Prints `app` at each size, in color and without: what each footer says.
fn footers(name: &str, app: &mut App) -> Vec<((u16, u16), String)> {
    let mut said = Vec::new();
    for (width, height) in SIZES {
        app.update(Msg::Resized { width, height });
        for (theme, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let drawn = rows(&buffer(app, &theme, width, height));
            println!("\n== {name}, {width}×{height}, {colors}\n");
            println!("{}", drawn.join("\n"));
            said.push(((width, height), drawn.last().expect("a footer").clone()));
        }
    }
    said
}

fn connected() -> App {
    let mut app = with_bots();
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    app.update(listed(vec![project("csv-export", &[]), shop(&[])]));
    app
}

mod after_the_review_as_drawn {
    use super::*;

    #[test]
    fn a_projects_name_alone_in_the_prompt() {
        for open in ["all", "shop"] {
            let mut app = connected();
            app.open(open);
            type_text(&mut app, "#csv-export");
            let name = format!("#csv-export alone, in {open}");
            for ((width, _), footer) in footers(&name, &mut app) {
                let keys = "   ↑/↓ select   tab fill in   ⏎ open the project";
                let says = match width {
                    60 => format!("{keys}     ● on"),
                    80 => format!("{keys}   esc close    ● Forge is on"),
                    _ => format!("{keys}   esc close"),
                };
                assert!(footer.starts_with(&says), "{width}: {footer}");
                let full = footer.ends_with("● Forge is on · no bot working");
                assert_eq!(full, width == 164, "{footer}");
            }
        }
    }
}
