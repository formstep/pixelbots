//! The TUI's few styles (spec §17.1): one text color, a muted one, one accent,
//! green and coral for status only. `NO_COLOR` turns color off; status always
//! has a glyph and a word as well.

use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub text: Style,
    pub muted: Style,
    pub accent: Style,
    pub good: Style,
    pub bad: Style,
    pub strong: Style,
    pub selected: Style,
}

impl Theme {
    pub fn from_env() -> Self {
        if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
            Self::plain()
        } else {
            Self::color()
        }
    }

    fn color() -> Self {
        let text = Color::Rgb(0xD9, 0xDB, 0xE0);
        Self {
            text: Style::new().fg(text),
            muted: Style::new().fg(Color::Rgb(0x8E, 0x92, 0x9B)),
            accent: Style::new().fg(Color::Rgb(0xD9, 0xA5, 0x5B)),
            good: Style::new().fg(Color::Rgb(0x86, 0xC7, 0x9A)),
            bad: Style::new().fg(Color::Rgb(0xE3, 0x91, 0x87)),
            strong: Style::new().fg(text).add_modifier(Modifier::BOLD),
            selected: Style::new()
                .fg(Color::Rgb(0x10, 0x11, 0x14))
                .bg(Color::Rgb(0xD9, 0xA5, 0x5B)),
        }
    }

    fn plain() -> Self {
        let none = Style::new();
        Self {
            text: none,
            muted: none,
            accent: none,
            good: none,
            bad: none,
            strong: none.add_modifier(Modifier::BOLD),
            selected: none.add_modifier(Modifier::REVERSED),
        }
    }
}
