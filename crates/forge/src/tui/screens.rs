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
    /// A project's page: its rows, and its cards in columns.
    Project,
    /// A card of it, over the whole width.
    Card,
    /// The files the project's bots write (ADR 55), over the whole width.
    ProjectFiles,
    /// What the project is about, over the whole width.
    About,
    /// The documents all projects share (spec §10.2).
    Knowledge,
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
            Self::Project => "project",
            Self::Card => "card",
            Self::ProjectFiles => "project files",
            Self::About => "about",
            Self::Knowledge => "knowledge",
            Self::Factory => "factory",
            Self::Settings => "settings",
            Self::Waiting => "waiting",
            Self::Memory => "memory",
        }
    }

    /// Whether it has a list of its own for the keys to step into.
    pub fn has_list(self) -> bool {
        self != Self::Chat
    }

    /// Whether all it shows is a factory's: the chat asks for the first
    /// one, and Settings has the app's own look too.
    pub fn of_a_factory(self) -> bool {
        !matches!(self, Self::Chat | Self::Settings)
    }

    /// The focus this screen can have that is nearest to `wanted`: a chat
    /// has no list, Memory and Waiting are only a list, and from the
    /// projects' pages ←/→ change the screen already.
    pub fn focus(self, wanted: Focus) -> Focus {
        match (self, wanted) {
            (Self::Chat, Focus::Within) => Focus::Navigating,
            (Self::Memory | Self::Waiting, _)
            | (
                Self::Projects | Self::Project | Self::Card | Self::ProjectFiles | Self::About,
                Focus::Navigating,
            ) => Focus::Within,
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
    /// In a screen's own list or text (a project's cards, the runs, what's
    /// said on a card): arrows move in it and letters act on what's
    /// selected.
    Within,
}
