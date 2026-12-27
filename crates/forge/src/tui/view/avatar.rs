//! Bots' avatars (spec §17.4): each bot's face, in its hue, as forged picked
//! them. `forge::faces` says which characters it's made of.
//!
//! A face says who, never what the bot does: that's in words beside it. It
//! looks left and right while its bot works or while what loads in its place
//! is that bot's, and is still otherwise.

use super::Theme;
use crate::tui::app::App;
use forge::faces::{Eyes, Shape};
use forge_proto::Face;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// The eyes of a face that looks left and right, now. While Forge isn't
/// reached nobody knows whether anything goes on, so it's still.
pub(super) fn looking(app: &App) -> Eyes {
    if app.is_connected() {
        Eyes::looking(app.frame)
    } else {
        Eyes::Open
    }
}

/// A bot's face in three cells, still. A bot the factory no longer has is a
/// grey dot.
pub(super) fn still(app: &App, t: &Theme, id: &str) -> Span<'static> {
    small(app, t, id, Eyes::Open)
}

/// A bot's face in three cells, with these `eyes`.
pub(super) fn small(app: &App, t: &Theme, id: &str, eyes: Eyes) -> Span<'static> {
    let shown = match face(app, id) {
        Some(face) => Shape::numbered(face.shape).small(app.settings.characters, eyes),
        None => " · ".into(),
    };
    Span::styled(shown, style(app, t, id))
}

/// A bot's face in six cells on two rows, with these `eyes`.
pub(super) fn big(app: &App, t: &Theme, id: &str, eyes: Eyes) -> [Span<'static>; 2] {
    let shown = match face(app, id) {
        Some(face) => Shape::numbered(face.shape).big(eyes),
        None => ["  ·   ".into(), String::new()],
    };
    shown.map(|row| Span::styled(row, style(app, t, id)))
}

/// The hue of a bot's face, for its name.
pub(super) fn hue(app: &App, t: &Theme, id: &str) -> Style {
    // As with a shape, one from a newer forged is one of these all the same.
    face(app, id).map_or(t.muted, |face| t.bots[usize::from(face.hue) % t.bots.len()])
}

fn face(app: &App, id: &str) -> Option<Face> {
    app.bots.iter().find(|bot| bot.id == id).map(|bot| bot.face)
}

/// A face's own style. It isn't reversed in a row that is, where its gaps
/// would be its pixels, nor bold, which may take another font.
fn style(app: &App, t: &Theme, id: &str) -> Style {
    hue(app, t, id).remove_modifier(Modifier::REVERSED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::view::tests::{app, bot};
    use forge::faces::Characters;
    use forge_proto::BotStatus;
    use unicode_width::UnicodeWidthStr;

    #[test]
    fn a_bot_has_the_face_and_the_hue_that_forged_sent() {
        let mut app = app();
        let t = Theme::color();
        let mut bots = vec![bot("developer", BotStatus::Idle, None)];
        // The last is from a newer forged, which has more of both.
        for (shape, hue, shown, like) in [(3, 4, "▚▄▞", 4), (9, 11, "▟█▙", 11), (12, 13, "█▀█", 1)]
        {
            bots[0].face = Face { shape, hue };
            app.update(Msg::Bots(bots.clone()));
            let face = still(&app, &t, "developer");
            assert_eq!(face.content, shown);
            assert_eq!(face.style.fg, t.bots[like].fg);
            assert!(!face.style.add_modifier.contains(Modifier::BOLD));
        }
    }

    #[test]
    fn a_bot_that_is_gone_is_a_grey_dot_as_wide_as_a_face() {
        let app = app();
        let t = Theme::color();
        let gone = still(&app, &t, "ghost");
        assert_eq!((gone.content.as_ref(), gone.style.fg), (" · ", t.muted.fg));
        let [upper, lower] = big(&app, &t, "ghost", Eyes::Open);
        assert_eq!((upper.width(), lower.content.width()), (6, 0));
    }

    #[test]
    fn a_face_looks_around_only_while_forge_is_reached() {
        let mut app = app();
        app.settings.characters = Characters::Sextants;
        let t = Theme::color();
        let looks = |app: &mut App| {
            let shown = (0..8).map(|frame| {
                app.frame = frame;
                let face = small(app, &t, "developer", looking(app));
                let [upper, _] = big(app, &t, "developer", looking(app));
                (face.content, upper.content)
            });
            let mut shown: Vec<_> = shown.collect();
            shown.sort_unstable();
            shown.dedup();
            shown.len()
        };
        assert_eq!(looks(&mut app), 3, "open, left and right");
        app.update(Msg::Disconnected);
        assert_eq!(looks(&mut app), 1, "still");
    }
}
