//! The terminal's size, as the runtime tells the app whenever it changes:
//! the keys and the mouse work with what the views draw by it.

/// The columns from which the sidebar stands beside the page. In a narrower
/// terminal the places have the whole screen when you go to them.
const SIDEBAR_FROM: u16 = 110;

/// The terminal's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panes {
    /// The terminal's width in columns, as the runtime last said.
    pub width: u16,
    /// The terminal's height in lines.
    pub height: u16,
}

impl Default for Panes {
    /// A terminal's usual size, until the runtime says what it is.
    fn default() -> Self {
        Self {
            width: 80,
            height: 24,
        }
    }
}

impl Panes {
    /// Whether the sidebar is beside the page.
    pub fn has_sidebar(self) -> bool {
        self.width >= SIDEBAR_FROM
    }
}
