//! Where you are in the TUI (spec §17.2, §17.3): the screen showing, and
//! what the keys act on. The header's tabs, which the screens stand under,
//! are `tabs`'; how keys move between them is in `keys::nav`.

/// Which screen is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    /// The open chat: the lead's, a project's or another bot's.
    Chat,
    /// All projects (ADR 54).
    Projects,
    Board,
    /// What there is to read (spec §10.2).
    Files,
    /// The factory's bots, routines, runs and connections, and what the
    /// day's work used (spec §17.2).
    Factory,
    /// This Mac's display, which the TUI keeps, and the factory's settings
    /// that forged reports, the secrets among them (spec §17.2).
    Settings,
    /// Everything waiting on you, opened from the header's count or the
    /// lead's chat (spec §17.2).
    Waiting,
    /// A bot's memories: its page's Memory tab, opened from its chat.
    Memory,
}

impl Screen {
    pub fn name(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Projects => "projects",
            Self::Board => "board",
            Self::Files => "files",
            Self::Factory => "factory",
            Self::Settings => "settings",
            Self::Waiting => "waiting",
            Self::Memory => "memory",
        }
    }

    /// Whether it has a list of its own for the keys to step into.
    pub fn has_list(self) -> bool {
        match self {
            Self::Projects
            | Self::Board
            | Self::Files
            | Self::Factory
            | Self::Settings
            | Self::Waiting
            | Self::Memory => true,
            Self::Chat => false,
        }
    }

    /// Whether all it shows is a factory's: the chat asks for the first
    /// one, and Settings has the app's own look too.
    pub fn of_a_factory(self) -> bool {
        !matches!(self, Self::Chat | Self::Settings)
    }

    /// The focus this screen can have that is nearest to `wanted`: the
    /// lead's chat and a bot's have no list, Memory and Waiting are only a
    /// list, and in the list of all projects ←/→ change the screen already.
    /// A project's page is `App::nearest`'s.
    pub fn focus(self, wanted: Focus) -> Focus {
        match (self, wanted) {
            (_, Focus::Reading) => self.focus(Focus::Within),
            (Self::Chat, Focus::Within) => Focus::Navigating,
            (Self::Memory | Self::Waiting, _) | (Self::Projects, Focus::Navigating) => {
                Focus::Within
            }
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
    /// Moving around: ←/→ change the screen.
    Navigating,
    /// In a screen's own list (the board's cards, the runs): arrows move
    /// in it and letters act on what's selected. A project's page has such a
    /// list too: its cards.
    Within,
    /// On a project's page, in what stands beside its list: a card's text,
    /// or an ask.
    Reading,
}
