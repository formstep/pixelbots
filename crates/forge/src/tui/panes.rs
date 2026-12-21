//! How the chat's two panes share the terminal's width (spec §17.1): the
//! sidebar's width by the terminal's and by where you dragged the divider.
//! One function says it, for the view that draws the panes and for the
//! mouse that drags between them: given the same terminal width they
//! agree, and the runtime tells the app the width whenever it changes.
//! What the mouse does is in `mouse`.

/// The narrowest terminal that has a sidebar: under it the chat gets every
/// column, and `esc` then ↑/↓ still change the channel.
pub const SIDEBAR_FROM: u16 = 64;
/// The narrowest the sidebar gets: a spark and a short name still fit.
pub const SIDEBAR_MIN: u16 = 16;
/// The widest the sidebar gets, however wide the terminal.
pub const SIDEBAR_MAX: u16 = 48;
/// The columns the open channel always keeps, whatever you drag.
pub const MAIN_MIN: u16 = 44;

/// The terminal's size and how you divided it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panes {
    /// The terminal's width in columns, as the runtime last said.
    pub width: u16,
    /// The terminal's height in lines.
    pub height: u16,
    /// The sidebar width you dragged to, kept while the TUI is open; a
    /// terminal too narrow for it gets less, and has it back when widened.
    pub wanted: Option<u16>,
    /// Whether you hold the divider now.
    pub dragging: bool,
}

impl Default for Panes {
    /// A terminal's usual size, until the runtime says what it is.
    fn default() -> Self {
        Self {
            width: 80,
            height: 24,
            wanted: None,
            dragging: false,
        }
    }
}

impl Panes {
    /// The sidebar's width now; 0 for none.
    pub fn sidebar(self) -> u16 {
        sidebar_width(self.width, self.wanted)
    }
}

/// The sidebar's width in a terminal `terminal` columns wide when you
/// asked for `wanted`: none in a narrow terminal, else what you asked for
/// between [`SIDEBAR_MIN`] and [`SIDEBAR_MAX`] that leaves the channel
/// [`MAIN_MIN`] columns, else a width that grows with the terminal.
pub fn sidebar_width(terminal: u16, wanted: Option<u16>) -> u16 {
    if terminal < SIDEBAR_FROM {
        return 0;
    }
    let usual = match terminal {
        0..80 => 22,
        80..110 => 26,
        _ => 30,
    };
    wanted.unwrap_or(usual).clamp(SIDEBAR_MIN, widest(terminal))
}

/// The widest the sidebar gets in a terminal `terminal` columns wide: as
/// wide as leaves the channel [`MAIN_MIN`] columns and the divider one, up
/// to [`SIDEBAR_MAX`], and never under [`SIDEBAR_MIN`].
pub fn widest(terminal: u16) -> u16 {
    terminal
        .saturating_sub(MAIN_MIN + 1)
        .clamp(SIDEBAR_MIN, SIDEBAR_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sidebar_hides_narrows_and_grows_with_the_terminal() {
        let usual = |terminal| sidebar_width(terminal, None);
        assert_eq!(usual(60), 0, "no room: the chat has every column");
        assert_eq!(usual(63), 0);
        assert_eq!(usual(64), 19, "narrowed, so the channel keeps its columns");
        assert_eq!(usual(72), 22);
        assert_eq!(usual(80), 26);
        assert_eq!(usual(120), 30);
        assert_eq!(usual(250), 30, "it doesn't grow without end");
        for terminal in 64..=250 {
            let side = usual(terminal);
            assert!(side >= SIDEBAR_MIN, "{terminal}: {side}");
            assert!(terminal - side > MAIN_MIN, "{terminal}: the channel fits");
        }
    }

    #[test]
    fn a_dragged_width_stays_between_its_ends_and_leaves_the_channel_room() {
        assert_eq!(sidebar_width(120, Some(40)), 40);
        assert_eq!(sidebar_width(120, Some(3)), SIDEBAR_MIN);
        assert_eq!(sidebar_width(250, Some(200)), SIDEBAR_MAX);
        assert_eq!(sidebar_width(80, Some(40)), 35, "80 − 44 − the divider");
        assert_eq!(sidebar_width(60, Some(40)), 0, "hidden when narrow");
        let panes = Panes {
            width: 80,
            height: 24,
            wanted: Some(40),
            dragging: false,
        };
        assert_eq!(panes.sidebar(), 35);
        let wider = Panes {
            width: 120,
            ..panes
        };
        assert_eq!(wider.sidebar(), 40, "what you asked for comes back");
    }
}
