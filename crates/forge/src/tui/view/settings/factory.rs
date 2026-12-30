//! What the Settings screen doesn't show of the factory's settings (spec
//! §17.2): the default model, budgets, each bot's model and permissions,
//! with the file that holds each.

use super::Page;
use crate::tui::app::App;
use crate::tui::view::Theme;
use forge::text::clean;

/// What Settings doesn't show, and the file that holds it: forge.toml for
/// the default model and budgets, each bot's bot.toml for its model and
/// permissions. Settings can't change them.
pub(super) fn files(page: &mut Page, app: &App, t: &Theme) {
    page.heading(
        t,
        "In the factory's files",
        &[
            "The rest of the factory's settings, and the file that holds each. Edit them in the \
           factory's folder; a change to permissions waits for your yes.",
        ],
    );
    let mut row = |name: &str, holds: String| page.fixed(t, name, &[(holds, t.text)]);
    row("the factory", "forge.toml · default model, budgets".into());
    for b in &app.bots {
        let file = format!("bots/{}/bot.toml · model, permissions", clean(&b.id));
        row(&b.id, file);
    }
}
