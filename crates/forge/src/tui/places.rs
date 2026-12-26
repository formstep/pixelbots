//! The places of the sidebar and the views of each (ADR 58,
//! docs/design/sidebar-screens.md): what waits on you, the projects, the
//! bots, and what all of them share. Here is which places there are and in
//! which order, which views the header names for one, and which place and
//! view the screen you're on is. Going from one to another is `keys::nav`'s,
//! and `view::sidebar` and `view::chrome` draw them.

use super::app::{App, Connection, Part, Screen};
use forge_proto::{LEAD_CHAT, ProjectInfo};
use std::cmp::Reverse;

/// A place of the sidebar. A project is held by its name and a bot by its
/// id, so one that comes or goes never moves `›` onto another.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Place {
    /// Everything that waits on you.
    Waiting,
    Project(String),
    Bot(String),
    Knowledge,
    /// The factory itself; its chat is the lead's.
    Factory,
    Settings,
}

/// One view of a place, as the header names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// A project's cards in columns.
    Board,
    /// What's said in a project, or to the lead in the factory.
    Chat,
    Files,
    About,
    /// What a bot works on, in every project.
    Work,
    Memory,
    /// The chat a bot's open setup asks you in, there only as long as that
    /// is open.
    Setup,
    /// What goes on in the factory.
    Activity,
    /// What the factory's work used.
    Used,
}

impl View {
    pub fn name(self) -> &'static str {
        match self {
            Self::Board => "board",
            Self::Chat => "chat",
            Self::Files => "files",
            Self::About => "about",
            Self::Work => "work",
            Self::Memory => "memory",
            Self::Setup => "setup",
            Self::Activity => "activity",
            Self::Used => "used",
        }
    }
}

impl App {
    /// Every place there is, from the top of the sidebar. Without a factory
    /// there's only the one that asks for it, and the settings.
    pub fn places(&self) -> Vec<Place> {
        if self.connection == Connection::NoFactory {
            return vec![Place::Factory, Place::Settings];
        }
        let projects = self.projects_in_order().into_iter();
        let projects = projects.map(|project| Place::Project(project.name.clone()));
        let bots = self.team().into_iter();
        let bots = bots.map(|bot| Place::Bot(bot.to_string()));
        std::iter::once(Place::Waiting)
            .chain(projects)
            .chain(bots)
            .chain([Place::Knowledge, Place::Factory, Place::Settings])
            .collect()
    }

    /// The projects as the sidebar lists them: the main one, then the
    /// newest, and last those nobody has used for a while, which forged calls
    /// quiet.
    pub fn projects_in_order(&self) -> Vec<&ProjectInfo> {
        let mut projects: Vec<_> = self.projects.list.iter().collect();
        projects.sort_by_key(|project| {
            let last_used = project.quiet.then_some(Reverse(project.last_at_ms));
            (project.quiet, last_used)
        });
        projects
    }

    /// The whole team by id, the lead first.
    fn team(&self) -> Vec<&str> {
        let mut team: Vec<&str> = self.bots.iter().map(|bot| bot.id.as_str()).collect();
        team.sort_by_key(|bot| Some(*bot) != self.lead());
        team
    }

    /// The views the header names for `place`, from the left. One that isn't
    /// built isn't named, and a project's files only once it has some.
    pub fn views_of(&self, place: &Place) -> Vec<View> {
        match place {
            Place::Project(name) => {
                let files = self.has_files(name).then_some(View::Files);
                let first = [View::Board, View::Chat].into_iter();
                first.chain(files).chain([View::About]).collect()
            }
            Place::Bot(bot) => {
                let setup = self.shows_setup_of(bot).then_some(View::Setup);
                let first = [View::Work, View::Memory].into_iter();
                first.chain(setup).collect()
            }
            // What there is to see comes with the factory.
            Place::Factory if self.connection == Connection::NoFactory => Vec::new(),
            Place::Factory => vec![View::Chat, View::Activity, View::Used],
            Place::Waiting | Place::Knowledge | Place::Settings => Vec::new(),
        }
    }

    /// The place you're in, which the sidebar lights.
    pub fn place_lit(&self) -> Place {
        match self.screen {
            Screen::Waiting => Place::Waiting,
            Screen::Knowledge => Place::Knowledge,
            Screen::Settings => Place::Settings,
            Screen::Factory => Place::Factory,
            Screen::Work | Screen::Memory => Place::Bot(self.work.bot.clone()),
            Screen::Chat if self.current == LEAD_CHAT => Place::Factory,
            Screen::Chat if self.setup_shown().is_some() => Place::Bot(self.work.bot.clone()),
            Screen::Chat
            | Screen::Project
            | Screen::Card
            | Screen::ProjectFiles
            | Screen::About => Place::Project(self.current.clone()),
        }
    }

    /// The view of it you're on, if it has any. An opened card is on its
    /// project's board.
    pub fn view_lit(&self) -> Option<View> {
        let view = match self.screen {
            Screen::Project | Screen::Card => View::Board,
            Screen::ProjectFiles => View::Files,
            Screen::About => View::About,
            Screen::Work => View::Work,
            Screen::Memory => View::Memory,
            Screen::Factory if self.factory.part == Part::Used => View::Used,
            Screen::Factory => View::Activity,
            Screen::Chat if self.setup_shown().is_some() => View::Setup,
            Screen::Chat => View::Chat,
            Screen::Waiting | Screen::Knowledge | Screen::Settings => return None,
        };
        Some(view)
    }
}

#[cfg(test)]
pub(crate) mod tests;
