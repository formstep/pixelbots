//! The TUI's few styles (spec §17.1, the design canvas in docs/design): one
//! text color, a muted one, one accent, green and coral for status only, on
//! the canvas's own background so it looks the same in any terminal theme.
//! Bots have a hue each, for their sparks and names only.
//! With colors off, or `NO_COLOR` set (`settings` decides which wins),
//! there is no color at all, the background included; status always has a
//! glyph and a word as well.

use forge::glyphs::StatusTone;
use ratatui::style::{Color, Modifier, Style};

const CANVAS: Color = Color::Rgb(0x10, 0x11, 0x14);
const PANEL: Color = Color::Rgb(0x1B, 0x1D, 0x22);
const RULE: Color = Color::Rgb(0x24, 0x27, 0x2D);
const TEXT: Color = Color::Rgb(0xD9, 0xDB, 0xE0);
const MUTED: Color = Color::Rgb(0x8E, 0x92, 0x9B);
const ACCENT: Color = Color::Rgb(0xD9, 0xA5, 0x5B);
const GREEN: Color = Color::Rgb(0x86, 0xC7, 0x9A);
const CORAL: Color = Color::Rgb(0xE3, 0x91, 0x87);
/// Bots' hues: sky, violet, teal, rose, lime, orchid. None is the accent,
/// the green or the coral, which keep their meanings, and none is near the
/// accent, which is yours: a bot's name never passes for "you".
const HUES: [Color; Theme::BOT_HUES] = [
    Color::Rgb(0x7F, 0xB4, 0xE0),
    Color::Rgb(0xB7, 0x9B, 0xE8),
    Color::Rgb(0x6F, 0xC7, 0xC1),
    Color::Rgb(0xE5, 0x9B, 0xC0),
    Color::Rgb(0xB5, 0xC8, 0x6A),
    Color::Rgb(0xD9, 0x7F, 0xD9),
];

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    /// What the whole screen is painted with before anything is drawn.
    pub canvas: Style,
    pub text: Style,
    pub muted: Style,
    pub accent: Style,
    pub good: Style,
    pub bad: Style,
    pub strong: Style,
    /// Words a bot set in italics.
    pub slanted: Style,
    /// Words a bot struck out.
    pub struck: Style,
    /// The thin lines between the parts of a screen.
    pub rule: Style,
    /// The background of a card or a block of output.
    pub panel: Style,
    /// A box inside a panel, back on the canvas's color.
    pub inset: Style,
    /// The two columns that start each row of that box and of a code block,
    /// so it's told apart without color too.
    pub edge: &'static str,
    /// The background of the row a list is on.
    pub selected: Style,
    /// The row picked inside a panel, lit against the panel.
    pub picked: Style,
    /// What tells bots apart: a hue each, for a bot's spark and its name.
    pub bots: [Style; Self::BOT_HUES],
}

impl Theme {
    /// How many hues bots have between them.
    pub const BOT_HUES: usize = 6;

    /// The colored theme, or the plain one when `colored` is false.
    pub fn shown(colored: bool) -> Self {
        if colored {
            Self::color()
        } else {
            Self::plain()
        }
    }

    pub(super) fn color() -> Self {
        Self {
            canvas: Style::new().fg(TEXT).bg(CANVAS),
            text: Style::new().fg(TEXT),
            muted: Style::new().fg(MUTED),
            accent: Style::new().fg(ACCENT),
            good: Style::new().fg(GREEN),
            bad: Style::new().fg(CORAL),
            strong: Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
            slanted: Style::new().fg(TEXT).add_modifier(Modifier::ITALIC),
            struck: Style::new().fg(MUTED).add_modifier(Modifier::CROSSED_OUT),
            rule: Style::new().fg(RULE),
            panel: Style::new().bg(PANEL),
            inset: Style::new().bg(CANVAS),
            edge: "  ",
            selected: Style::new().bg(PANEL),
            picked: Style::new().bg(RULE),
            bots: HUES.map(|hue| Style::new().fg(hue)),
        }
    }

    /// The style of a status's tone: green going, the accent when it asks
    /// you, coral when it failed, muted when it's over or quiet.
    pub fn tone(&self, tone: StatusTone) -> Style {
        match tone {
            StatusTone::Good => self.good,
            StatusTone::Asks => self.accent,
            StatusTone::Bad => self.bad,
            StatusTone::Done | StatusTone::Quiet => self.muted,
        }
    }

    pub(super) fn plain() -> Self {
        let none = Style::new();
        Self {
            canvas: none,
            text: none,
            muted: none,
            accent: none,
            good: none,
            bad: none,
            strong: none.add_modifier(Modifier::BOLD),
            slanted: none.add_modifier(Modifier::ITALIC),
            struck: none.add_modifier(Modifier::CROSSED_OUT),
            rule: none,
            panel: none,
            inset: none,
            edge: "│ ",
            selected: none.add_modifier(Modifier::REVERSED),
            picked: none.add_modifier(Modifier::REVERSED),
            bots: [none; Self::BOT_HUES],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far apart two colors are: the sum of their channels' distances.
    fn apart(a: Color, b: Color) -> u32 {
        let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (a, b) else {
            panic!("not RGB: {a:?} {b:?}");
        };
        [(r1, r2), (g1, g2), (b1, b2)]
            .iter()
            .map(|&(x, y)| u32::from(x.abs_diff(y)))
            .sum()
    }

    #[test]
    fn no_bots_hue_passes_for_yours_or_a_status() {
        for hue in HUES {
            assert!(apart(hue, ACCENT) >= 80, "{hue:?} is near your accent");
            for status in [GREEN, CORAL] {
                assert!(apart(hue, status) >= 60, "{hue:?} is near {status:?}");
            }
            for other in HUES.iter().filter(|&&o| o != hue) {
                assert!(apart(hue, *other) >= 60, "{hue:?} is near {other:?}");
            }
        }
    }
}
