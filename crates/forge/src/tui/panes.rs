//! How a project's page shares the terminal's width (spec §17.1): its list's
//! width by the terminal's and by where you dragged the list's edge. One
//! function says it, for the view that draws the two sides and for the mouse
//! that drags between them: given the same terminal width they agree, and
//! the runtime tells the app the width whenever it changes. What the mouse
//! does is in `mouse`.

/// The narrowest terminal that shows both sides: under it the list or what
/// stands beside it has every column, whichever has the keys.
pub const LIST_FROM: u16 = 64;
/// The narrowest the list gets: a number and a short word still fit.
pub const LIST_MIN: u16 = 16;
/// The widest the list gets, however wide the terminal.
pub const LIST_MAX: u16 = 48;
/// The columns the right side always keeps, whatever you drag.
pub const MAIN_MIN: u16 = 44;

/// The terminal's size and how you divided it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panes {
    /// The terminal's width in columns, as the runtime last said.
    pub width: u16,
    /// The terminal's height in lines.
    pub height: u16,
    /// The list's width you dragged to, kept while the TUI is open; a
    /// terminal too narrow for it gets less, and has it back when widened.
    pub wanted: Option<u16>,
    /// Whether you hold the list's edge now.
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
    /// The list's width now; 0 where the terminal has room for one side.
    pub fn list(self) -> u16 {
        list_width(self.width, self.wanted)
    }
}

/// The list's width in a terminal `terminal` columns wide when you asked for
/// `wanted`: none in a narrow terminal, else what you asked for between
/// [`LIST_MIN`] and [`LIST_MAX`] that leaves the right side [`MAIN_MIN`]
/// columns, else a width that grows with the terminal.
pub fn list_width(terminal: u16, wanted: Option<u16>) -> u16 {
    if terminal < LIST_FROM {
        return 0;
    }
    let usual = match terminal {
        0..80 => 22,
        80..120 => 26,
        _ => 46,
    };
    wanted.unwrap_or(usual).clamp(LIST_MIN, widest(terminal))
}

/// The widest the list gets in a terminal `terminal` columns wide: as wide
/// as leaves the right side [`MAIN_MIN`] columns and the edge one, up to
/// [`LIST_MAX`], and never under [`LIST_MIN`].
pub fn widest(terminal: u16) -> u16 {
    terminal
        .saturating_sub(MAIN_MIN + 1)
        .clamp(LIST_MIN, LIST_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_hides_narrows_and_grows_with_the_terminal() {
        let usual = |terminal| list_width(terminal, None);
        assert_eq!(usual(60), 0, "no room: one side has every column");
        assert_eq!(usual(63), 0);
        assert_eq!(usual(64), 19, "narrowed, so the chat keeps its columns");
        assert_eq!(usual(72), 22);
        assert_eq!(usual(80), 26);
        assert_eq!(usual(119), 26);
        assert_eq!(usual(120), 46, "a card has a second row there");
        assert_eq!(usual(250), 46, "it doesn't grow without end");
        for terminal in 64..=250 {
            let side = usual(terminal);
            assert!(side >= LIST_MIN, "{terminal}: {side}");
            assert!(terminal - side > MAIN_MIN, "{terminal}: the chat fits");
        }
    }

    #[test]
    fn a_dragged_width_stays_between_its_ends_and_leaves_the_chat_room() {
        assert_eq!(list_width(120, Some(40)), 40);
        assert_eq!(list_width(120, Some(3)), LIST_MIN);
        assert_eq!(list_width(250, Some(200)), LIST_MAX);
        assert_eq!(list_width(80, Some(40)), 35, "80 − 44 − the edge");
        assert_eq!(list_width(60, Some(40)), 0, "hidden when narrow");
        let panes = Panes {
            width: 80,
            height: 24,
            wanted: Some(40),
            dragging: false,
        };
        assert_eq!(panes.list(), 35);
        let wider = Panes {
            width: 120,
            ..panes
        };
        assert_eq!(wider.list(), 40, "what you asked for comes back");
    }
}
