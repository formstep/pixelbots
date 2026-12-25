//! Which runs stand whole in a chat, and which as their last reply (spec
//! §17.4). A run that goes shows all it writes. One that has ended is its
//! last message with one line that counts the rest, unless it ended before
//! your eyes: that one stays whole until you leave the place, so nothing
//! you're reading goes away. A click on the line opens a run's steps, above
//! the line, and another folds it again.

use super::app::App;
use super::messages::Spot;
use super::view;
use forge::cards::ended;
use forge_proto::RunSummary;
use std::collections::HashSet;

/// The runs you opened, and those that ended as you looked, by their id;
/// and the text at the open chat's top.
#[derive(Debug, Default)]
pub struct Folds {
    opened: HashSet<String>,
    followed: HashSet<String>,
    /// Whether a click showed the text at the top whole, or folded it;
    /// none since you came or the details changed.
    about: Option<bool>,
}

/// The line that counts what a run did, by what it stands under: a run that
/// goes has one under each stretch of its messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The run's id.
    pub run: String,
    pub under: Spot,
}

impl Folds {
    /// Whether you opened run `run`: its steps show.
    pub fn is_open(&self, run: &str) -> bool {
        self.opened.contains(run)
    }

    /// Whether run `run` ended as you looked, and stands as it stood.
    pub fn is_followed(&self, run: &str) -> bool {
        self.followed.contains(run)
    }

    /// Open run `run`, or fold it to its last message if it has ended.
    pub fn switch(&mut self, run: &str) {
        if self.opened.remove(run) {
            self.followed.remove(run);
        } else {
            self.opened.insert(run.to_string());
        }
    }

    /// You left the place: what ended there needn't stand as it stood.
    pub fn left(&mut self) {
        self.followed.clear();
        self.about = None;
    }

    /// Whether your last click showed the text at the top `whole`.
    pub fn about_clicked(&self) -> Option<bool> {
        self.about
    }

    pub fn click_about(&mut self, whole: bool) {
        self.about = Some(whole);
    }

    /// The chat's details changed: they decide what's whole.
    pub fn details_switched(&mut self) {
        self.about = None;
    }
}

impl App {
    /// Open the run of the clicked `line`, or fold it again. The line, or
    /// the one that's left of the run's, takes the row it was on.
    pub(super) fn open_steps(&mut self, line: &Line) {
        let row = view::row_of_steps(self, line);
        self.folds.switch(&line.run);
        let place = row.and_then(|row| view::place_with_steps(self, line, row));
        if let Some(place) = place {
            self.go_to(place);
        }
    }

    /// The runs are listed anew as `now`: those that ended meanwhile in the
    /// place you're in stand as they stood.
    pub(super) fn follow_ends(&mut self, now: &[RunSummary]) {
        let place = self.here();
        let went = |run: &RunSummary| {
            let was = self.runs.iter().find(|was| was.id == run.id);
            was.is_some_and(|was| !ended(was.status))
        };
        let here = now.iter().filter(|run| run.channel == *place);
        let ended = here.filter(|run| ended(run.status) && went(run));
        let ended: Vec<String> = ended.map(|run| run.id.clone()).collect();
        self.folds.followed.extend(ended);
    }
}
