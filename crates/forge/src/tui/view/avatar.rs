//! Bots' avatars (spec §17.4): each bot's face, in its hue, as forged picked
//! them. `forge::faces` says which characters it's made of.
//!
//! A face says who, never what the bot does: that's in words beside it. It
//! looks left and right while its bot works or while what loads in its place
//! is that bot's, and is still otherwise.

use super::Theme;
use crate::tui::app::App;
use forge::faces::{Characters, Eyes, Shape};
use forge::text::clean;
use forge_proto::Face;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// What a face does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Look {
    Still,
    /// It looks left and right: its bot works, or what loads is that bot's.
    Around,
}

impl Look {
    pub fn around_if(goes_on: bool) -> Self {
        if goes_on { Self::Around } else { Self::Still }
    }

    /// The eyes of a face that can move, now. One that does is noted, so that
    /// the screen is drawn again for it. While Forge isn't reached nobody
    /// knows whether anything goes on, so it's still.
    fn eyes(self, app: &App) -> Eyes {
        if self == Self::Still || !app.is_connected() {
            return Eyes::Open;
        }
        app.spots.note_moving_face();
        Eyes::looking(app.frame)
    }
}

/// A bot's face in three cells, still. A bot the factory no longer has is a
/// grey dot.
pub(super) fn still(app: &App, t: &Theme, id: &str) -> Span<'static> {
    small(app, t, id, Look::Still)
}

/// A bot's face in three cells. It never moves in quadrants.
pub(super) fn small(app: &App, t: &Theme, id: &str, look: Look) -> Span<'static> {
    let characters = app.settings.characters;
    let shown = match face(app, id) {
        Some(face) => {
            let eyes = match characters {
                Characters::Sextants => look.eyes(app),
                Characters::Quadrants => Eyes::Open,
            };
            Shape::numbered(face.shape).small(characters, eyes)
        }
        None => " · ".into(),
    };
    Span::styled(shown, style(app, t, id))
}

/// A bot's face in six cells on two rows.
pub(super) fn big(app: &App, t: &Theme, id: &str, look: Look) -> [Span<'static>; 2] {
    let shown = match face(app, id) {
        Some(face) => Shape::numbered(face.shape).big(look.eyes(app)),
        None => ["  ·   ".into(), String::new()],
    };
    shown.map(|row| Span::styled(row, style(app, t, id)))
}

/// A bot's small face and its name, in its hue.
pub(super) fn named(app: &App, t: &Theme, id: &str, look: Look) -> [Span<'static>; 2] {
    let bold = hue(app, t, id).add_modifier(Modifier::BOLD);
    [
        small(app, t, id, look),
        Span::styled(format!(" {}", clean(id)), bold),
    ]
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
        let [upper, lower] = big(&app, &t, "ghost", Look::Around);
        assert_eq!((upper.width(), lower.content.width()), (6, 0));
        assert!(!app.spots.has_moving_face(), "a dot doesn't move");
    }

    #[test]
    fn a_face_looks_around_only_while_forge_is_reached() {
        let mut app = app();
        app.settings.characters = Characters::Sextants;
        let t = Theme::color();
        let looks = |app: &mut App| {
            let shown = (0..8).map(|frame| {
                app.frame = frame;
                let face = small(app, &t, "developer", Look::Around);
                let [upper, _] = big(app, &t, "developer", Look::Around);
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
