//! Where you are in the TUI (spec §17.2, §17.3): the screen showing, and
//! what the keys act on. How keys move between them is in `keys::nav`.

/// Which screen is showing, in the order the header lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    Chat,
    Board,
    /// What there is to read (spec §10.2).
    Files,
    /// The factory's bots, routines, runs and connections, and what the
    /// day's work used (spec §17.2).
    Factory,
    /// This Mac's display, which the TUI keeps, and the factory's settings
    /// that forged reports, the secrets among them (spec §17.2).
    Settings,
    /// Everything waiting on you: not in the header's order, but opened
    /// from the chat's sidebar (spec §17.2).
    Waiting,
    /// The quiet projects, opened from the sidebar as Waiting is.
    Quiet,
    /// A bot's memories: its page's Memory tab, opened from its chat.
    Memory,
}

impl Screen {
    /// Every screen, as the header lists them and ←/→ walk them. Git's
    /// tab shows once Git is built (spec §17.2).
    pub const ALL: [Self; 5] = [
        Self::Chat,
        Self::Board,
        Self::Files,
        Self::Factory,
        Self::Settings,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Board => "board",
            Self::Files => "files",
            Self::Factory => "factory",
            Self::Settings => "settings",
            Self::Waiting => "waiting",
            Self::Quiet => "quiet projects",
            Self::Memory => "memory",
        }
    }

    /// Its place in [`Screen::ALL`]; that of the ones that aren't there is
    /// the chat's, which they open from.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// Whether it has a list of its own for the keys to step into.
    pub fn has_list(self) -> bool {
        matches!(
            self,
            Self::Board
                | Self::Files
                | Self::Factory
                | Self::Settings
                | Self::Waiting
                | Self::Quiet
                | Self::Memory
        )
    }

    /// Whether all it shows is a factory's: the chat asks for the first
    /// one, and Settings has the app's own look too.
    pub fn of_a_factory(self) -> bool {
        !matches!(self, Self::Chat | Self::Settings)
    }

    /// The focus this screen can have that is nearest to `wanted`: the
    /// chat has no list of its own, Memory is only a list, and nothing is
    /// written under Waiting or the quiet projects.
    pub fn focus(self, wanted: Focus) -> Focus {
        match (self, wanted) {
            (Self::Chat, Focus::Within) => Focus::Navigating,
            (Self::Memory, _) | (Self::Waiting | Self::Quiet, Focus::Typing) => Focus::Within,
            (_, wanted) => wanted,
        }
    }
}

/// What the factory page shows: what goes on in the factory, or one of the
/// lists that opens (spec §10.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Part {
    #[default]
    Overview,
    Bots,
    Routines,
    Connections,
    Runs,
    Log,
}

impl Part {
    /// Whether it's a list with what's picked in full beside it, whose lines
    /// are the factory page's.
    pub fn is_list(self) -> bool {
        match self {
            Self::Overview | Self::Bots | Self::Routines | Self::Connections => true,
            Self::Runs | Self::Log => false,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Overview => "factory",
            Self::Bots => "bots",
            Self::Routines => "routines",
            Self::Connections => "connections",
            Self::Runs => "runs",
            Self::Log => "log",
        }
    }
}

/// What the keys act on (spec §17.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Writing in the composer, the chat's or under a page: letters are
    /// text.
    Typing,
    /// Moving around: ←/→ change the screen, ↑/↓ the project or bot.
    Navigating,
    /// In a screen's own list (the board's cards, the runs): arrows move
    /// in it and letters act on what's selected.
    Within,
}
