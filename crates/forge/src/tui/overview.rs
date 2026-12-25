//! All projects (spec §17.2, ADR 54): the page the `projects` tab opens on.
//! It lists every project, the main one first and then the newest, and under
//! them how many are quiet, which `⏎` lists in their place. Here is what it
//! lists, which of that is lit and what its keys do; `view::overview` draws
//! it.
//!
//! What's lit is held by its name, so a project that comes or goes never
//! moves a key onto another one. One that gets quiet while you look at the
//! page stays where it is until you leave.

use super::app::{App, Effect, Focus, Screen};
use super::view;
use forge_proto::{ALL, ProjectInfo};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// What the page keeps.
#[derive(Debug, Clone, Default)]
pub struct Overview {
    /// What you lit last; none for the first there is.
    lit: Option<Lit>,
    /// Where that stood, for when it's gone.
    place: usize,
    quiet: Quiet,
    /// The projects that got quiet while the page was open, by name.
    kept: Vec<String>,
}

/// What can be lit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lit {
    /// A project by its name, a quiet one too.
    Project(String),
    /// The row that counts the quiet ones.
    Quiet,
}

/// Whether the quiet projects are listed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Quiet {
    #[default]
    Counted,
    Listed,
}

/// One entry of the page, from the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry<'a> {
    Project(&'a ProjectInfo),
    /// How many are quiet.
    Quiet(usize),
    QuietProject(&'a ProjectInfo),
}

impl Entry<'_> {
    pub fn lit(&self) -> Lit {
        match self {
            Self::Project(project) | Self::QuietProject(project) => {
                Lit::Project(project.name.clone())
            }
            Self::Quiet(_) => Lit::Quiet,
        }
    }
}

impl App {
    /// The entries the page lists, in their order.
    pub fn overview_entries(&self) -> Vec<Entry<'_>> {
        let is_quiet =
            |project: &&ProjectInfo| project.quiet && !self.overview.kept.contains(&project.name);
        let (mut quiet, shown): (Vec<_>, Vec<_>) = self.projects.list.iter().partition(is_quiet);
        let mut entries: Vec<Entry<'_>> = shown.into_iter().map(Entry::Project).collect();
        if !quiet.is_empty() {
            entries.push(Entry::Quiet(quiet.len()));
        }
        if self.overview.quiet == Quiet::Listed {
            quiet.sort_by_key(|project| std::cmp::Reverse(project.last_at_ms));
            entries.extend(quiet.into_iter().map(Entry::QuietProject));
        }
        entries
    }

    /// Whether the quiet projects are listed, or only counted.
    pub fn overview_quiet(&self) -> Quiet {
        self.overview.quiet
    }

    /// Which of the entries is lit, if there are any.
    pub fn overview_at(&self) -> Option<usize> {
        let entries = self.overview_entries();
        let last = entries.len().checked_sub(1)?;
        let lit = self.overview.lit.as_ref();
        let at = lit.and_then(|lit| entries.iter().position(|entry| entry.lit() == *lit));
        Some(at.unwrap_or(self.overview.place.min(last)))
    }

    fn overview_lit(&self) -> Option<Lit> {
        let at = self.overview_at()?;
        self.overview_entries().get(at).map(Entry::lit)
    }

    /// The project that's lit, if one is.
    pub(super) fn overview_lit_project(&self) -> Option<String> {
        match self.overview_lit()? {
            Lit::Project(name) => Some(name),
            Lit::Quiet => None,
        }
    }

    /// Show the page, with the project lit that you come from.
    pub(super) fn show_overview(&mut self) -> Vec<Effect> {
        let effects = self.show(Screen::Projects, Focus::Within);
        if let Some(from) = self.projects.named(self.picked()) {
            let lit = if from.quiet && self.overview.quiet == Quiet::Counted {
                Lit::Quiet
            } else {
                Lit::Project(from.name.clone())
            };
            self.light_project(&lit);
        }
        effects
    }

    /// Light `lit`, if the page lists it.
    fn light_project(&mut self, lit: &Lit) {
        let at = |app: &Self| (app.overview_entries().iter()).position(|e| e.lit() == *lit);
        if let Some(place) = at(self) {
            self.overview.lit = Some(lit.clone());
            self.overview.place = place;
        }
    }

    /// Light the entry `by` further, stopping at the ends.
    pub(super) fn step_overview(&mut self, by: isize) {
        let entries = self.overview_entries();
        let Some(last) = entries.len().checked_sub(1) else {
            return;
        };
        let at = self.overview_at().unwrap_or(0);
        let to = at.saturating_add_signed(by).min(last);
        let lit = entries[to].lit();
        self.light_project(&lit);
    }

    /// `pgup`/`pgdn` there: as many entries on as the page shows.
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
            KeyCode::Enter => return self.open_lit(),
            KeyCode::Char('b') => return self.every_card_in_columns(),
            _ => {}
        }
        Vec::new()
    }

    /// `⏎`: the lit project's chat, to write in; or list the quiet ones, or
    /// only count them again.
    pub(super) fn open_lit(&mut self) -> Vec<Effect> {
        match self.overview_lit() {
            Some(Lit::Project(name)) => self.write_in_project(&name),
            Some(Lit::Quiet) => {
                self.overview.quiet = match self.overview.quiet {
                    Quiet::Counted => Quiet::Listed,
                    Quiet::Listed => Quiet::Counted,
                };
                self.light_project(&Lit::Quiet);
                Vec::new()
            }
            None => Vec::new(),
        }
    }

    /// `b`: every project's cards in the board's columns.
    fn every_card_in_columns(&mut self) -> Vec<Effect> {
        let mut effects = self.show(Screen::Board, Focus::Within);
        effects.extend(self.show_board(ALL));
        effects
    }

    /// A click on `lit`: it's lit, and once it was, it opens.
    pub(super) fn click_overview(&mut self, lit: &Lit, was: Focus) -> Vec<Effect> {
        if was == Focus::Within && self.overview_lit().as_ref() == Some(lit) {
            return self.open_lit();
        }
        self.light_project(lit);
        Vec::new()
    }

    /// The projects are listed anew by `listed`: those the page shows stay
    /// on it as long as it's open, though they got quiet.
    pub(super) fn keep_overview(&mut self, listed: impl FnOnce(&mut Self)) {
        if self.screen != Screen::Projects {
            return listed(self);
        }
        let lit = self.overview_lit();
        let shown = self.overview_entries();
        let shown = shown.into_iter().filter_map(|entry| match entry {
            Entry::Project(project) => Some(project.name.clone()),
            Entry::Quiet(_) | Entry::QuietProject(_) => None,
        });
        self.overview.kept = shown.collect();
        listed(self);
        if let Some(lit) = lit {
            self.light_project(&lit);
        }
    }

    /// The page is left: what got quiet on it is counted with the others.
    pub(super) fn left_overview(&mut self) {
        self.overview.kept.clear();
    }
}

#[cfg(test)]
pub(crate) mod tests;
