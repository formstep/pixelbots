//! Steps in a tab that stays open in your Chrome (ADR 43): `goto`,
//! `snapshot`, and clicks and text on the sites you switched on for that.
//!
//! A tab has a name: a run's id, or one that whoever steers it by hand made
//! up. It opens with its first `goto` and is closed as its run ends. A step
//! waits for its turn as a page to read does. Whether it may act, and which
//! of your sites it may lead to, is looked at here before anything is sent,
//! and by the extension again, in the page it acts on: what's known here of
//! your sites and of where a tab is can be a moment old.

use super::{Page, ReadError, Reader, State, Work};
use forge_core::browser::{PageUrl, Step};
use std::collections::BTreeSet;
use tokio::time::Instant;

/// Which of your sites a step may lead to, by itself or by where a page
/// sends it on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// All you listed.
    Listed,
    /// The ones you switched on: for a run that has read untrusted content,
    /// and takes a step without your answer.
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
        let moved = self.before.as_ref() != Some(url);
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
    pub(super) fn may_step(
        &self,
        tab: &str,
        what: &Step,
        reach: Reach,
        now: Instant,
    ) -> Result<(String, Instant), ReadError> {
        let chrome = self.here(now).ok_or(ReadError::NotThere)?;
        if !chrome.steers {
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
        let at = self.tabs.get(tab).and_then(Option::as_ref);
        let at = at.ok_or(ReadError::NoTab)?;
        let (site, _) = self.allowed(at, now)?;
        if matches!(what, Step::Act(_)) && !chrome.sites.may_act(at) {
            return Err(ReadError::NotSwitchedOn(site));
        }
        Ok((site, now))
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
            reach,
        };
        let mut given = self.give(work).await?;
        let before = given.on.take();
        let on = match what {
            Step::Goto(url) => Some(url),
            _ => before.as_ref(),
        };
        outside.extend(on.map(|url| url.host().to_string()));
        let page = given.page().await?;
        outside.insert(page.url.host().into());
        // The extension keeps the tab from there: this is what a bot is told.
        let read_only = !self.sites().unwrap_or_default().may_act(&page.url);
        if read_only && reach == Reach::SwitchedOn && *what != Step::Snapshot {
            return Err(ReadError::AsksFirst(page.url.host().into()));
        }
        Ok(Stepped { before, page })
    }

    /// Close the tab `tab`, if there's one, once Chrome is free.
    pub fn leave(&self, tab: &str) {
        let mut state = self.state();
        if state.tabs.remove(tab).is_none() {
            return;
        }
        // A step still under way doesn't bring it back.
        if let Some(given) = &mut state.given {
            given.tab.take_if(|given| given == tab);
        }
        state.closing.push(tab.into());
        drop(state);
        self.changed.send_replace(());
    }
}

#[cfg(test)]
mod tests;
