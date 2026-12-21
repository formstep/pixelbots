//! The TUI's few styles (spec §17.1, the design canvas in docs/design): one
//! text color, a muted one, one accent, green and coral for status only, on
//! the canvas's own background so it looks the same in any terminal theme.
//! Bots have a hue each, for their sparks and names only, and what a bot
//! marks up in its words has colors of its own ([`Marks`], [`Code`]): none
//! is yours or a status's.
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

/// What a bot marks up: cool, so it's never taken for the accent, the green
/// or the coral.
const HEADING: Color = Color::Rgb(0xA4, 0xB4, 0xF4);
const CODE: Color = Color::Rgb(0x8C, 0xCB, 0xDA);
const LINK: Color = Color::Rgb(0x7F, 0xB4, 0xE0);
/// The parts of a code block that aren't plain.
const KEYWORD: Color = Color::Rgb(0xBE, 0x9C, 0xEC);
const NAME: Color = Color::Rgb(0x8F, 0xB8, 0xF0);
const QUOTED: Color = Color::Rgb(0xC6, 0xCF, 0x92);
const NUMBER: Color = Color::Rgb(0xDF, 0xA8, 0xCC);

/// How what a bot marks up in its words is drawn. Each has as many columns
/// with color as without: where things are never depends on it.
#[derive(Debug, Clone, Copy)]
pub struct Marks {
    pub heading: Style,
    /// Words between backticks.
    pub code: Style,
    /// What's drawn for each of their backticks.
    pub tick: &'static str,
    /// A list item's marker.
    pub marker: Style,
    /// Words that point somewhere.
    pub link: Style,
}

/// How the parts of a code block are drawn; plain ones are the text's.
#[derive(Debug, Clone, Copy)]
pub struct Code {
    pub keyword: Style,
    pub kind: Style,
    pub name: Style,
    pub text: Style,
    pub number: Style,
    pub comment: Style,
}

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
    pub marks: Marks,
    pub code: Code,
    /// The thin lines between the parts of a screen.
    pub rule: Style,
    /// The bar before a bot's words, and before what it quotes. Drawn
    /// [`solid`](Self::solid), as every bar is.
    pub theirs: Style,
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
            marks: Marks {
                heading: Style::new().fg(HEADING).add_modifier(Modifier::BOLD),
                code: Style::new().fg(CODE).bg(PANEL),
                tick: " ",
                marker: Style::new().fg(HEADING),
                link: Style::new().fg(LINK),
            },
            code: Code {
                keyword: Style::new().fg(KEYWORD),
                kind: Style::new().fg(CODE),
                name: Style::new().fg(NAME),
                text: Style::new().fg(QUOTED),
                number: Style::new().fg(NUMBER),
                comment: Style::new().fg(MUTED).add_modifier(Modifier::ITALIC),
            },
            rule: Style::new().fg(RULE),
            theirs: Style::new().fg(RULE),
            panel: Style::new().bg(PANEL),
            inset: Style::new().bg(CANVAS),
            edge: "  ",
            selected: Style::new().bg(PANEL),
            picked: Style::new().bg(RULE),
            bots: HUES.map(|hue| Style::new().fg(hue)),
        }
    }

    /// This theme for what's drawn on a panel: what's lit there has to
    /// stand out against the panel.
    pub fn on_panel(&self) -> Self {
        Self {
            selected: self.picked,
            ..*self
        }
    }

    /// `style` for a line that runs down over rows. A character for one
    /// leaves a gap between rows wherever the terminal spaces its lines, so
    /// the line looks dashed; its background fills the whole row. Without
    /// color the character is all there is.
    pub fn solid(style: Style) -> Style {
        match style.fg {
            Some(color) => style.bg(color),
            None => style,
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
            marks: Marks {
                heading: none.add_modifier(Modifier::BOLD),
                code: none,
                tick: "`",
                marker: none,
                link: none,
            },
            code: Code {
                keyword: none,
                kind: none,
                name: none,
                text: none,
                number: none,
                comment: none,
            },
            rule: none,
            theirs: none,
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
    #[test]
    fn nothing_a_bot_marks_up_passes_for_yours_or_a_status() {
        for color in [HEADING, CODE, LINK, KEYWORD, NAME, QUOTED, NUMBER] {
            assert!(apart(color, ACCENT) >= 80, "{color:?} is near your accent");
            for status in [GREEN, CORAL] {
                assert!(apart(color, status) >= 60, "{color:?} is near {status:?}");
            }
        }
    }

    #[test]
    fn a_tick_takes_as_many_columns_with_color_as_without() {
        let ticks = [Theme::color(), Theme::plain()].map(|t| forge::columns::wide(t.marks.tick));
        assert_eq!(ticks, [1, 1]);
    }
}
