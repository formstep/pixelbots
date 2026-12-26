//! All projects (spec §17.2, ADR 54): the page the `projects` tab opens on.
//! It lists every project, the main one first and then the newest, and last
//! those nobody has used for a while, which forged calls quiet. Here is which
//! of them is lit and what the page's keys do; `view::overview` draws it.
//!
//! What's lit is held by its name, so a project that comes or goes never
//! moves a key onto another one.

use super::app::{App, Effect, Focus, Screen};
use super::view;
use forge_proto::ProjectInfo;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::cmp::Reverse;

/// What the page keeps.
#[derive(Debug, Clone, Default)]
pub struct Overview {
    /// The project you lit last; none for the first there is.
    lit: Option<String>,
    /// Where that stood, for when it's gone.
    place: usize,
}

impl App {
    /// The projects, as the page lists them.
    pub fn overview_projects(&self) -> Vec<&ProjectInfo> {
        let mut projects: Vec<_> = self.projects.list.iter().collect();
        projects.sort_by_key(|project| {
            let last_used = project.quiet.then_some(Reverse(project.last_at_ms));
            (project.quiet, last_used)
        });
        projects
    }

    /// Which of them is lit, if there are any.
    pub fn overview_at(&self) -> Option<usize> {
        let last = self.projects.list.len().checked_sub(1)?;
        let lit = self.overview.lit.as_ref();
        let at = lit.and_then(|lit| self.overview_place(lit));
        Some(at.unwrap_or(self.overview.place.min(last)))
    }

    fn overview_place(&self, name: &str) -> Option<usize> {
        let projects = self.overview_projects();
        projects.iter().position(|project| project.name == name)
    }

    fn overview_lit(&self) -> Option<String> {
        let at = self.overview_at()?;
        let projects = self.overview_projects();
        projects.get(at).map(|project| project.name.clone())
    }

    /// Show the page, with the project lit that you come from.
    pub(super) fn show_overview(&mut self) -> Vec<Effect> {
        let effects = self.show(Screen::Projects, Focus::Within);
        let from = self.picked().to_string();
        self.light_project(&from);
        effects
    }

    /// Light project `name`, if there is one.
    fn light_project(&mut self, name: &str) {
        if let Some(place) = self.overview_place(name) {
            self.overview.lit = Some(name.into());
            self.overview.place = place;
        }
    }

    /// Light the project `by` further, stopping at the ends.
    pub(super) fn step_overview(&mut self, by: isize) {
        let at = self.overview_at().unwrap_or(0).saturating_add_signed(by);
        let projects = self.overview_projects();
        let to = projects.get(at).or(projects.last());
        if let Some(name) = to.map(|project| project.name.clone()) {
            self.light_project(&name);
        }
    }

    /// `pgup`/`pgdn` there: as many projects on as the page shows.
    pub(super) fn page_overview(&mut self, by: isize) {
        let shown = view::overview_shown(self).max(1).cast_signed();
        self.step_overview(by.signum() * shown);
    }

    /// A key on the page's list.
    pub(super) fn overview_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.step_overview(-1),
            KeyCode::Down | KeyCode::Char('j') => self.step_overview(1),
            KeyCode::Home => self.step_overview(isize::MIN),
            KeyCode::End => self.step_overview(isize::MAX),
            KeyCode::Left => return self.step_tab(-1),
            KeyCode::Right => return self.step_tab(1),
            KeyCode::Enter => return self.open_lit_project(),
            _ => {}
        }
        Vec::new()
    }

    fn open_lit_project(&mut self) -> Vec<Effect> {
        let lit = self.overview_lit();
        lit.map_or_else(Vec::new, |name| self.go_to_project(&name))
    }

    /// A click on project `name`: it's lit, and once it was, it opens.
    pub(super) fn click_overview(&mut self, name: &str, was: Focus) -> Vec<Effect> {
        if was == Focus::Within && self.overview_lit().as_deref() == Some(name) {
            return self.open_lit_project();
        }
        self.light_project(name);
        Vec::new()
    }
}

#[cfg(test)]
pub(crate) mod tests;
