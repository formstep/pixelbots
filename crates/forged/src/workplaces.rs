//! Where the factory's work is done (spec §4.4, §7.1): its projects and, for
//! each, the folder on this Mac that its bots work in. Which folder a
//! project names is the store's, and where that is, `local.toml`'s.

use crate::local::Folder;
use forge_core::Slug;
use forge_core::board::columns::Columns;
use forge_core::chat::Place;
use forge_core::run::WorkspaceKind;
use forge_store::projects::{NewProject, Project, Projects};
use forge_store::{Connection, StoreError, cards};
use std::sync::Arc;

/// The projects and this Mac's folders as they were at one moment: taken
/// before a transaction and moved into it.
#[derive(Debug, Clone)]
pub struct Workplaces {
    projects: Arc<Projects>,
    folders: Vec<Folder>,
}

/// A project, and the folder its bots work in; without one they work
/// without files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workplace {
    pub project: Slug,
    pub folder: Option<Folder>,
}

impl Workplace {
    /// Where a run that works in the folder itself is.
    pub fn checkout(&self) -> WorkspaceKind {
        match self.folder {
            Some(_) => WorkspaceKind::Checkout,
            None => WorkspaceKind::None,
        }
    }

    pub fn path(&self) -> Option<&str> {
        self.folder.as_ref()?.path.to_str()
    }
}

impl Workplaces {
    pub fn new(projects: Arc<Projects>, folders: Vec<Folder>) -> Self {
        Self { projects, folders }
    }

    /// These with `new` among the projects, as they'd be once it's made.
    #[must_use]
    pub fn with(&self, new: &NewProject) -> Self {
        Self {
            projects: Arc::new(self.projects.with(new)),
            folders: self.folders.clone(),
        }
    }

    pub fn projects(&self) -> &Projects {
        &self.projects
    }

    pub fn columns(&self, project: &str) -> &Columns {
        self.projects.columns(project)
    }

    /// The project that what's asked in `place` is for: a card's own, a
    /// project's chat its, and the lead's chat the main one's.
    pub fn asked_in(&self, conn: &Connection, place: &str) -> Result<String, StoreError> {
        let named = match Place::read(place) {
            Some(Place::Card(number)) => cards::get(conn, number)?.map(|card| card.project),
            Some(Place::Project(name)) => self.projects.get(name).map(|p| p.name.to_string()),
            Some(Place::Lead | Place::Bot(_)) | None => None,
        };
        Ok(named.unwrap_or_else(|| self.projects.main().name.to_string()))
    }

    /// Where a run that nobody asked for in a chat writes, a routine's or a
    /// workflow's: on the card it's about, else in the chat of the project
    /// it names, else in the main one's (ADR 50).
    pub fn told_in(
        &self,
        conn: &Connection,
        card: Option<i64>,
        project: Option<&str>,
    ) -> Result<String, StoreError> {
        if let Some(number) = card
            && cards::get(conn, number)?.is_some()
        {
            return Ok(Place::Card(number).to_string());
        }
        let project = project.and_then(|name| self.projects.get(name));
        let project = project.unwrap_or_else(|| self.projects.main());
        Ok(Place::Project(project.name.as_str()).to_string())
    }

    /// The folder `name`, if it's linked on this Mac.
    pub fn linked(&self, name: &Slug) -> Option<&Folder> {
        self.folders.iter().find(|f| f.name == *name)
    }

    /// Where `project`'s work is done, or why it can't be done here.
    pub fn find(&self, project: &str) -> Result<Workplace, String> {
        let Some(Project { name, folder, .. }) = self.projects.get(project) else {
            return Err(format!("there's no project `{project}`"));
        };
        let Some(named) = folder else {
            return Ok(Workplace {
                project: name.clone(),
                folder: None,
            });
        };
        let Some(linked) = self.linked(named) else {
            return Err(format!(
                "the project `{name}` works in the folder `{named}`, which isn't linked on this \
                 Mac; link it with `pixelbots folder link {named} <path>`"
            ));
        };
        Ok(Workplace {
            project: name.clone(),
            folder: Some(linked.clone()),
        })
    }

    /// The linked folders that a project works in, each with its projects,
    /// the oldest first.
    pub fn in_use(&self) -> impl Iterator<Item = (&Folder, Vec<Slug>)> {
        let with_projects = |folder| (folder, self.in_folder(folder));
        let all = self.folders.iter().map(with_projects);
        all.filter(|(_, projects)| !projects.is_empty())
    }

    fn in_folder(&self, folder: &Folder) -> Vec<Slug> {
        let projects = self.projects.in_folder(&folder.name);
        projects.map(|p| p.name.clone()).collect()
    }
}
