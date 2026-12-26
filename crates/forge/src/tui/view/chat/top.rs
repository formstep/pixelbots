//! What stands at the top of a chat and doesn't scroll (spec §17.2): whose
//! it is, and under a bot's name what it does, on two rows at most. The
//! lead's has nothing there: it's its tab.

use super::Theme;
use crate::tui::app::App;
use crate::tui::view::project::about;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{first_lines, tail_cut, wrap};
use forge::text::clean;

/// The most rows of what a bot does.
const DOES: usize = 2;

/// The rows at the top of the open chat, `width` columns wide.
pub(super) fn top(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    if app.in_project().is_some() {
        return vec![about::title(app, t, "chat", width)];
    }
    let Some(id) = app.chat_bot() else {
        return Vec::new();
    };
    let bot = app.bots.iter().find(|bot| bot.id == id);
    let does = clean(bot.map_or("", |bot| bot.description.trim()));
    let mut rows = vec![Row::text(0, tail_cut(&clean(id), width), t.strong)];
    if !does.is_empty() {
        let width = width.max(1);
        let lines = first_lines(wrap(&does, width), DOES, width).into_iter();
        rows.extend(lines.map(|line| Row::text(0, line, t.muted)));
    }
    rows
}

#[cfg(test)]
mod tests {
    use crate::tui::keys::tests::with_bots;
    use crate::tui::projects::tests::{listed, shop};
    use crate::tui::view::tests::screen;

    #[test]
    fn a_chat_says_whose_it_is_unless_its_the_leads() {
        let mut app = with_bots();
        app.update(listed(vec![shop(&["developer"])]));
        let top = |app: &crate::tui::app::App| -> Vec<String> {
            let text = screen(app, 80, 24);
            text.lines().skip(2).take(3).map(str::to_string).collect()
        };
        assert_eq!(top(&app)[0], "     loading what was said…");
        app.open("shop");
        assert_eq!(top(&app)[..2], ["   shop · chat", ""]);
        app.open("@developer");
        let long = "Writes the code, and what it writes it tests. ".repeat(4);
        for bot in &mut app.bots {
            bot.description = long.clone();
        }
        let [name, first, last] = &*top(&app) else {
            panic!("three rows");
        };
        assert_eq!(name, "   developer");
        assert!(first.starts_with("   Writes the code"), "{first}");
        assert!(last.ends_with('…'), "{last}");
    }
}
