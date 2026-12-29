//! What the page of what a project is about says besides the project's own
//! words (spec §17.2): its routines, and what its runs used today and this
//! week. The routines are the factory page's (`routines`); what was used is
//! asked for by project and kept here. `view::project::about` draws both.

use super::app::{App, Connection, Effect, Request, Screen};
use forge::when::date;
use forge_proto::{RoutineInfo, UsageSummary};
use std::collections::HashMap;

/// What each project's runs used, or why it can't be read, by its name.
pub type Uses = HashMap<String, Result<UsageSummary, String>>;

impl App {
    pub(super) fn is_connected(&self) -> bool {
        matches!(self.connection, Connection::Connected { .. })
    }

    /// The open project's routines, in the order the factory page has them.
    /// One that names no project works for the main one.
    pub fn routines_of_project(&self) -> Vec<&RoutineInfo> {
        let main = self.projects.main().map(|project| project.name.as_str());
        let mut routines = self.routines.shown();
        routines.retain(|routine| {
            let its = routine.project.as_deref().or(main);
            its == Some(self.current.as_str())
        });
        routines
    }

    /// What the open project's runs used, or why that can't be read, once
    /// forged said.
    pub fn use_of_project(&self) -> Option<Result<&UsageSummary, &str>> {
        let used = self.uses.get(&self.current)?;
        Some(used.as_ref().map_err(String::as_str))
    }

    /// Whether forged said all that the page shows, or why it can't: nothing
    /// more comes that would make it longer.
    pub fn about_is_here(&self) -> bool {
        self.projects.named(&self.current).is_some()
            && (self.routines.list.is_some() || self.routines.unlisted().is_some())
            && self.use_of_project().is_some()
    }

    /// What the page shows, as it is now. With Forge off the footer says so,
    /// and it's asked for once it's back.
    pub(super) fn load_about(&self) -> Vec<Effect> {
        if self.screen != Screen::About || !self.is_connected() {
            return Vec::new();
        }
        let used = Request::LoadUsageOf(self.current.clone());
        vec![Self::load_routines(), Effect::Request(used)]
    }

    /// What the page loads again for an event of `kind`: a run that ends
    /// changes what was used, and one a routine started when it's next.
    pub(super) fn about_heard(&self, kind: &str) -> Vec<Effect> {
        match kind {
            "factory.loaded" => self.load_about(),
            kind if kind.starts_with("run.") => self.load_about(),
            kind if kind.starts_with("routine.") => vec![Self::load_routines()],
            _ => Vec::new(),
        }
    }

    /// The page's `today` was another day: nothing happens at midnight that
    /// forged would tell of.
    pub(super) fn use_of_another_day(&self) -> Option<Request> {
        let Some(Ok(used)) = self
            .use_of_project()
            .filter(|_| self.screen == Screen::About)
        else {
            return None;
        };
        let last = used.week.last()?;
        let stale = date(last.from_ms) != date(self.now_ms);
        stale.then(|| Request::LoadUsageOf(self.current.clone()))
    }

    /// What the runs of `project` used, or why forged couldn't say: what was
    /// read before stays then.
    pub(super) fn use_told(
        &mut self,
        project: String,
        answer: Result<UsageSummary, String>,
    ) -> Vec<Effect> {
        let known = matches!(self.uses.get(&project), Some(Ok(_)));
        if answer.is_ok() || (!known && self.is_connected()) {
            self.uses.insert(project, answer);
        }
        Vec::new()
    }
}

#[cfg(test)]
pub(crate) mod tests;
