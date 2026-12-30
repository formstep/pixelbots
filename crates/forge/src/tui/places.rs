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

/// A row of the sidebar that `↑` and `↓` go to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    Place(Place),
    /// `+ new project`, which asks the lead for one (`new_project`). It's no
    /// place: beside it the page of the place you came from stays.
    NewProject,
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
            Self::Activity => "activity",
            Self::Used => "used",
        }
    }
}

impl App {
    /// Every row of the sidebar the arrows go to, from its top. Without a
    /// factory there's only the place that asks for it, and the settings.
    pub fn stops(&self) -> Vec<Stop> {
        if self.connection == Connection::NoFactory {
            return [Place::Factory, Place::Settings].map(Stop::Place).into();
        }
        let projects = self.projects_in_order().into_iter();
        let projects = projects.map(|project| Place::Project(project.name.clone()));
        let new_project = self.may_ask_for_project().then_some(Stop::NewProject);
        let bots = self.team().into_iter();
        let bots = bots.map(|bot| Place::Bot(bot.to_string()));
        let last = [Place::Knowledge, Place::Factory, Place::Settings];
        std::iter::once(Place::Waiting)
            .chain(projects)
            .map(Stop::Place)
            .chain(new_project)
            .chain(bots.chain(last).map(Stop::Place))
            .collect()
    }

    /// Every place there is, from the top of the sidebar.
    pub fn places(&self) -> Vec<Place> {
        let places = self.stops().into_iter().filter_map(|stop| match stop {
            Stop::Place(place) => Some(place),
            Stop::NewProject => None,
        });
        places.collect()
    }

    /// The row of the sidebar you're on: the place you're in, unless you
    /// went on to one that's no place.
    pub fn stop_lit(&self) -> Stop {
        if self.on_new_project() {
            Stop::NewProject
        } else {
            Stop::Place(self.place_lit())
        }
    }

    /// Whether the keys are on `+ new project`, and it's there.
    pub fn on_new_project(&self) -> bool {
        self.moves.on_new_project && self.may_ask_for_project()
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
            Place::Bot(_) => vec![View::Work, View::Memory],
            // What there is to see comes with the factory.
            Place::Factory if self.connection == Connection::NoFactory => Vec::new(),
            Place::Factory => vec![View::Chat, View::Activity, View::Used],
            Place::Waiting | Place::Knowledge | Place::Settings => Vec::new(),
        }
    }

    /// The place you're in, whose page shows.
    pub fn place_lit(&self) -> Place {
        match self.screen {
            Screen::Waiting => Place::Waiting,
            Screen::Knowledge => Place::Knowledge,
            Screen::Settings => Place::Settings,
            Screen::Factory => Place::Factory,
            Screen::Work | Screen::Memory => Place::Bot(self.work.bot.clone()),
            Screen::Chat if self.current == LEAD_CHAT => Place::Factory,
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
            Screen::Chat => View::Chat,
            Screen::Waiting | Screen::Knowledge | Screen::Settings => return None,
        };
        Some(view)
    }
}

#[cfg(test)]
pub(crate) mod tests;
