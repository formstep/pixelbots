//! Where you are in the TUI (spec §17.2, §17.3): the screen showing, and
//! what the keys act on. How keys move between them is in `keys::nav`.

/// Which screen is showing, in the order the header lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    Chat,
    Board,
    /// What there is to read (spec §10.2).
    Files,
    Runs,
    /// This Mac's display, which the TUI keeps, and the factory's settings
    /// that forged reports, the secrets among them (spec §17.2).
    Settings,
    /// Everything waiting on you: not in the header's order, but opened
    /// from the chat's sidebar (spec §17.2).
    Waiting,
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
        Self::Runs,
        Self::Settings,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Board => "board",
            Self::Files => "files",
            Self::Runs => "runs",
            Self::Settings => "settings",
            Self::Waiting => "waiting",
            Self::Memory => "memory",
        }
    }

    /// Its place in [`Screen::ALL`]; Waiting's and Memory's are the
    /// chat's, which they open from.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// Whether it has a list of its own for the keys to step into.
    pub fn has_list(self) -> bool {
        matches!(
            self,
            Self::Board | Self::Files | Self::Runs | Self::Settings | Self::Waiting | Self::Memory
        )
    }

    /// Whether all it shows is a factory's: the chat asks for the first
    /// one, and Settings has the app's own look too.
    pub fn of_a_factory(self) -> bool {
        !matches!(self, Self::Chat | Self::Settings)
    }

    /// The focus this screen can have that is nearest to `wanted`: only the
    /// chat has a composer to type in, only the board, files, runs and
    /// settings a list of their own, and Waiting and Memory are only lists.
    pub fn focus(self, wanted: Focus) -> Focus {
        match (self, wanted) {
            (Self::Chat, Focus::Within) => Focus::Navigating,
            (Self::Waiting | Self::Memory, _)
            | (Self::Board | Self::Files | Self::Runs | Self::Settings, Focus::Typing) => {
                Focus::Within
            }
            (_, wanted) => wanted,
        }
    }
}

/// The Runs screen's tabs (spec §10.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunsTab {
    #[default]
    Runs,
    Automations,
    Log,
}

impl RunsTab {
    /// The tabs in the order they stand on screen.
    pub const ALL: [Self; 3] = [Self::Runs, Self::Automations, Self::Log];

    pub fn name(self) -> &'static str {
        match self {
            Self::Runs => "runs",
            Self::Automations => "automations",
            Self::Log => "log",
        }
    }

    /// The tab left (`-1`) or right (`1`) of this one; none past the ends.
    pub fn beside(self, by: isize) -> Option<Self> {
        let at = Self::ALL.iter().position(|tab| *tab == self)?;
        Self::ALL.get(at.checked_add_signed(by)?).copied()
    }
}

/// What the keys act on (spec §17.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Writing in the chat's composer: letters are text.
    Typing,
    /// Moving around: ←/→ change the screen, ↑/↓ the channel or bot.
    Navigating,
    /// In a screen's own list (the board's cards, the runs): arrows move
    /// in it and letters act on what's selected.
    Within,
}
