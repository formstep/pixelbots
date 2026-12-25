//! What a chat knows of the runs it shows (spec §17.4): whether one is the
//! place's own, whether it stands whole or as its last message, and which of
//! them ended without a word. How that's drawn is [`talk`](super::talk)'s
//! and [`message`](super::message)'s.

use crate::tui::app::App;
use crate::tui::messages::{Author, Entry, Older};
use crate::tui::roll_call;
use forge::cards::ended;
use forge_proto::{RunStatus, RunSummary};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// How a run stands in a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stands {
    /// It's another place's, and only wrote a message here.
    Elsewhere,
    /// All it wrote, a line under each stretch of it: it goes, or ended as
    /// you looked.
    Whole,
    /// It has ended: one line for all of it.
    AsOne,
}

/// The runs of a place.
pub(super) struct Runs<'a> {
    app: &'a App,
    place: Cow<'a, str>,
    by_id: HashMap<&'a str, &'a RunSummary>,
    /// Those with a message among the loaded ones.
    wrote: HashSet<&'a str>,
}

impl<'a> Runs<'a> {
    /// Those of the place you're in, whose loaded messages are `entries`.
    pub fn here(app: &'a App, entries: &'a [Entry]) -> Self {
        let bots = entries.iter().filter(|e| e.kind == Author::Bot);
        Self {
            app,
            place: app.here(),
            by_id: app.runs.iter().map(|run| (run.id.as_str(), run)).collect(),
            wrote: bots.filter_map(|e| e.run_id.as_deref()).collect(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&'a RunSummary> {
        self.by_id.get(id).copied()
    }

    /// How the run stands that wrote the bot's message `e`. forged lists the
    /// newest runs and all that go, so one it doesn't list has ended.
    pub fn stands(&self, e: &Entry) -> Stands {
        let Some(id) = e.run_id.as_deref() else {
            return Stands::Elsewhere;
        };
        let over = match self.get(id) {
            Some(run) if run.channel != self.place => return Stands::Elsewhere,
            Some(run) => ended(run.status),
            None if self.app.runs.is_empty() => false,
            // Only what a run writes in its own place has a number.
            None if e.reply.is_none() => return Stands::Elsewhere,
            None => true,
        };
        if over && !self.app.folds.is_followed(id) {
            Stands::AsOne
        } else {
            Stands::Whole
        }
    }

    /// Whether `run`'s end is said here: it broke off or was stopped. Those
    /// that read for your `@all` are said together, by Forge.
    pub fn end_is_said(run: &RunSummary) -> bool {
        matches!(run.status, RunStatus::Failed | RunStatus::Cancelled) && !roll_call::is_of_one(run)
    }

    /// The runs that ended without a message here and whose end is said,
    /// the oldest first. One from before the oldest loaded message, `from`,
    /// has its place among those still to load.
    pub fn silent(&self, older: &Older, from: Option<i64>) -> Vec<&'a RunSummary> {
        let from = from.filter(|_| *older != Older::None);
        let here = self.app.runs.iter().filter(|run| run.channel == self.place);
        let mut silent: Vec<&RunSummary> = here
            .filter(|run| Self::end_is_said(run) && !self.wrote.contains(run.id.as_str()))
            .filter(|run| from.is_none_or(|from| run.created_at_ms >= from))
            .collect();
        silent.sort_by_key(|run| (run.created_at_ms, run.number));
        silent
    }

    /// Whether Forge's notice `e` says what the line under its run does:
    /// that it failed. `silent` are the runs that have only that line.
    pub fn says_it(&self, e: &Entry, silent: &[&RunSummary]) -> bool {
        let run = e.run_id.as_deref().and_then(|id| self.get(id));
        run.is_some_and(|run| {
            let shown = self.wrote.contains(run.id.as_str())
                || silent.iter().any(|silent| silent.id == run.id);
            run.channel == self.place
                && shown
                && Self::end_is_said(run)
                && e.text.starts_with(&format!("run #{} failed", run.number))
        })
    }
}
