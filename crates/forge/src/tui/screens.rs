//! Where you are in the TUI (spec §17.2, §17.3): the screen showing, and
//! what the keys act on. How keys move between them is in `keys::nav`.

/// Which screen is showing, in the order the header lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Chat,
    Board,
    /// What there is to read (spec §10.2).
    Files,
    /// Arrives with its milestone; until then it says so.
    Git,
    Runs,
    /// Everything waiting on you: not in the header's order, but opened
    /// from the chat's sidebar (spec §17.2).
    Waiting,
    /// A bot's memories: its page's Memory tab, opened from its chat.
    Memory,
    /// The secrets bots' commands are given (`/secrets`, spec §16.2).
    Secrets,
}

impl Screen {
    /// Every screen, as the header lists them and ←/→ walk them.
    pub const ALL: [Self; 5] = [Self::Chat, Self::Board, Self::Files, Self::Git, Self::Runs];

    pub fn name(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Board => "board",
            Self::Files => "files",
            Self::Git => "git",
            Self::Runs => "runs",
            Self::Waiting => "waiting",
            Self::Memory => "memory",
            Self::Secrets => "secrets",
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
            Self::Board | Self::Files | Self::Runs | Self::Waiting | Self::Memory | Self::Secrets
        )
    }

    /// The focus this screen can have that is nearest to `wanted`: only the
    /// chat has a composer to type in, only the board, files and runs a
    /// list of their own, and Waiting and Memory are only lists.
    pub fn focus(self, wanted: Focus) -> Focus {
        match (self, wanted) {
            (Self::Chat, Focus::Within) | (Self::Git, _) => Focus::Navigating,
            (Self::Waiting | Self::Memory | Self::Secrets, _)
            | (Self::Board | Self::Files | Self::Runs, Focus::Typing) => Focus::Within,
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
    /// The tabs as they stand on screen, with their names.
    pub const ALL: [(Self, &str); 3] = [
        (Self::Runs, "runs"),
        (Self::Automations, "automations"),
        (Self::Log, "log"),
    ];

    /// The tab `by` places on, around the end.
    #[must_use]
    pub fn step(self, by: usize) -> Self {
        Self::ALL[(self.at() + by) % Self::ALL.len()].0
    }

    pub fn at(self) -> usize {
        let at = Self::ALL.iter().position(|(tab, _)| *tab == self);
        at.unwrap_or_default()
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
