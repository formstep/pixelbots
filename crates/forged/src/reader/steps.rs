//! Steps in a tab that stays open in your Chrome (ADR 43): `goto`,
//! `snapshot`, and clicks and text on the sites you switched on for that.
//!
//! A tab has a name: a run's id, or one that whoever steers it by hand made
//! up. It opens with its first `goto` and is closed as its run ends. A step
//! waits for its turn as a page to read does. Whether it may act is looked at
//! here before anything is sent, and by the extension again, in the page it
//! acts on: what's known here of where a tab is can be a moment old.

use super::{Page, ReadError, Reader, State, Work};
use forge_core::browser::{PageUrl, Step};
use std::collections::BTreeSet;
use tokio::time::Instant;

/// Which of your sites a step may open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// All you listed.
    Listed,
    /// The ones you switched on: for a run that has read untrusted content,
    /// and opens a page without your answer.
    SwitchedOn,
}

/// The page a step left its tab on.
#[derive(Debug, PartialEq, Eq)]
pub struct Stepped {
    /// The one it was on before.
    before: Option<PageUrl>,
    pub page: Page,
}

impl Stepped {
    /// What came of the step `what`, in words. A page's own are among them.
    pub fn said(&self, what: &Step) -> String {
        let Page {
            url, title, status, ..
        } = &self.page;
        let status = match status {
            None | Some(200) => String::new(),
            Some(status) => format!(" The site answered with status {status}."),
        };
        let moved = self.before.as_ref().is_none_or(|at| at.as_str() != url);
        match what {
            Step::Goto(_) => format!("Opened {url} ({title}).{status}"),
            Step::Act(_) if moved => {
                format!(
                    "{} The page is now {url} ({title}).{status}",
                    self.page.text
                )
            }
            Step::Act(_) | Step::Snapshot => self.page.text.clone(),
        }
    }
}

impl State {
    /// The site a step in `tab` is on, and when it may be taken.
    fn may_step(
        &self,
        tab: &str,
        what: &Step,
        reach: Reach,
        now: Instant,
    ) -> Result<(String, Instant), ReadError> {
        let chrome = self.here(now).ok_or(ReadError::NotThere)?;
        if !chrome.sites.can_act() {
            return Err(ReadError::TooOld);
        }
        if let Step::Goto(url) = what {
            let allowed = self.allowed(url, now)?;
            return if reach == Reach::Listed || chrome.sites.may_act(url) {
                Ok(allowed)
            } else {
                Err(ReadError::SwitchedOff(allowed.0))
            };
        }
        let at = self.tabs.get(tab).ok_or(ReadError::NoTab)?;
        let (site, _) = self.allowed(at, now)?;
        if matches!(what, Step::Act(_)) && !chrome.sites.may_act(at) {
            return Err(ReadError::NotSwitchedOn(site));
        }
        Ok((site, now))
    }

    /// `tab` is on that page now, or on none of your sites.
    pub(super) fn tab_is_on(&mut self, tab: String, at: Option<PageUrl>) {
        match at {
            Some(at) => self.tabs.insert(tab, at),
            None => self.tabs.remove(&tab),
        };
    }
}

impl Reader {
    /// Take a step in the tab `tab`, when it's its turn. Each host whose
    /// page the step was taken on or reached is put in `outside` as soon as
    /// it's known: whoever stops waiting has read them too.
    pub async fn step(
        &self,
        tab: &str,
        what: &Step,
        reach: Reach,
        outside: &mut BTreeSet<String>,
    ) -> Result<Stepped, ReadError> {
        let work = Work::Step {
            tab: tab.into(),
            what: what.clone(),
        };
        let may = |state: &State, now| state.may_step(tab, what, reach, now);
        let mut given = self.give(work, may).await?;
        let before = given.on.take();
        let on = match what {
            Step::Goto(url) => Some(url),
            _ => before.as_ref(),
        };
        outside.extend(on.map(|url| url.host().to_string()));
        let page = given.page().await.map_err(|e| match e {
            // Whoever is told ends the sentence.
            ReadError::Failed(why) => ReadError::NotDone(why.trim_end_matches('.').into()),
            e => e,
        })?;
        outside.extend(PageUrl::parse(&page.url).map(|at| at.host().to_string()));
        Ok(Stepped { before, page })
    }

    /// Close the tab `tab`, if there's one, once Chrome is free.
    pub fn leave(&self, tab: &str) {
        let mut state = self.state();
        // A step still under way would bring it back.
        let given = state.given.as_mut();
        let under_way = given.and_then(|given| given.tab.take_if(|given| given == tab));
        if state.tabs.remove(tab).is_none() && under_way.is_none() {
            return;
        }
        state.closing.push(tab.into());
        drop(state);
        self.changed.send_replace(());
    }
}

#[cfg(test)]
mod tests;
