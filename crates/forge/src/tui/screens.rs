//! Where you are in the TUI (spec §17.2): the screen showing. The places and
//! the views the screens are of are `places`', what the keys act on there is
//! `focus`'; how keys move between them is in `keys::nav`.

/// Which screen is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    /// The open chat: the factory's, which is the lead's, or a project's.
    Chat,
    /// A project's board: its cards in columns.
    Project,
    /// A card of it, over the whole page.
    Card,
    /// The files the project's bots write (ADR 55).
    ProjectFiles,
    /// What the project is about.
    About,
    /// The documents all projects share (spec §10.2).
    Knowledge,
    /// What goes on in the factory, and what the day's work used (spec
    /// §17.2).
    Factory,
    /// This Mac's display, which the TUI keeps, and the factory's settings
    /// that forged reports, the secrets among them (spec §17.2).
    Settings,
    /// Everything waiting on you.
    Waiting,
    /// What a bot works on, in every project.
    Work,
    /// A bot's memories.
    Memory,
}

impl Screen {
    /// Whether all it shows is a factory's: the chat asks for the first
    /// one, and Settings has the app's own look too.
    pub fn of_a_factory(self) -> bool {
        !matches!(self, Self::Chat | Self::Settings)
    }
}

/// What the factory page shows: what goes on in the factory, one of the
/// lists that opens (spec §10.4), or what its work used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Part {
    #[default]
    Overview,
    /// Your limits and what the work used, a view of its own.
    Used,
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
            Self::Overview | Self::Used | Self::Routines | Self::Connections => true,
            Self::Runs | Self::Log => false,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Overview => "activity",
            Self::Used => "used",
            Self::Routines => "routines",
            Self::Connections => "connections",
            Self::Runs => "runs",
            Self::Log => "log",
        }
    }
}
