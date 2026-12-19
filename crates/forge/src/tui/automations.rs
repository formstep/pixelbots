//! The automations tab of the Runs screen (spec §10.4): every automation
//! under what starts it, and the selected one's guards and what last
//! happened to it. `space` switches it on or off on this Mac, `r` starts
//! its bot now; `/automate pause-all` is the kill switch.

use crate::tui::app::{App, Effect, Request, Screen};
use crate::tui::screens::{Focus, RunsTab};
use forge_proto::{AutomationFire, AutomationInfo, AutomationList, AutomationSwitch, TriggerKind};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// What starts automations, in the order the tab shows them, as headings.
pub const KINDS: [(TriggerKind, &str); 6] = [
    (TriggerKind::Commit, "on commit"),
    (TriggerKind::PullRequest, "on pull request"),
    (TriggerKind::ErrorSource, "watching"),
    (TriggerKind::Schedule, "on schedule"),
    (TriggerKind::Card, "on board"),
    (TriggerKind::RunFinished, "on event"),
];

/// What the tab shows.
#[derive(Debug, Clone, Default)]
pub struct AutomationsTab {
    /// What forged listed, once it has.
    pub list: Option<AutomationList>,
    /// The one selected, by name.
    selected: Option<String>,
    /// What last happened to an automation, by its name.
    happened: Option<(String, Vec<AutomationFire>)>,
    /// What forged last said to what you asked here.
    said: Option<Said>,
}

/// What forged said to what you asked on the tab, shown on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Did(String),
    Failed(String),
    /// Why the automations couldn't be listed: over once they are.
    Unlisted(String),
}

/// What forged said for the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomationsMsg {
    Listed(AutomationList),
    /// What last happened to the one named.
    Happened(String, Vec<AutomationFire>),
    /// It did what you asked, as this note says.
    Did(String),
    /// What was asked wasn't done, as this says.
    Failed(AutomationCall, String),
}

/// A call to forged for the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomationCall {
    Load,
    LoadHappened(String),
    SwitchOn(String),
    SwitchOff(String),
    RunNow(String),
    PauseAll,
    ResumeAll,
}

impl AutomationsTab {
    /// The automations as the tab shows them: under what starts them.
    pub fn shown(&self) -> Vec<&AutomationInfo> {
        let all = self.list.iter().flat_map(|l| &l.automations);
        let all: Vec<&AutomationInfo> = all.collect();
        KINDS
            .iter()
            .flat_map(|(kind, _)| all.iter().copied().filter(move |a| a.on == *kind))
            .collect()
    }

    /// The one the keys act on: the one selected, or the first.
    pub fn current(&self) -> Option<&AutomationInfo> {
        self.shown().get(self.at()).copied()
    }

    fn at(&self) -> usize {
        let selected = self.selected.as_deref();
        let at = self
            .shown()
            .iter()
            .position(|a| Some(a.name.as_str()) == selected);
        at.unwrap_or(0)
    }

    /// What last happened to the one selected, once it's known.
    pub fn happened(&self) -> Option<&[AutomationFire]> {
        let (of, fires) = self.happened.as_ref()?;
        let current = self.current()?;
        (*of == current.name).then_some(fires.as_slice())
    }

    /// What forged last said to what you asked here.
    pub fn said(&self) -> Option<&Said> {
        self.said.as_ref()
    }

    /// How many are switched on here.
    pub fn on(&self) -> usize {
        let all = self.shown();
        all.iter()
            .filter(|a| a.switch == AutomationSwitch::On)
            .count()
    }

    fn select(&mut self, at: usize) -> Vec<Effect> {
        self.selected = self.shown().get(at).map(|a| a.name.clone());
        self.load_happened()
    }

    fn load_happened(&self) -> Vec<Effect> {
        let current = self.current().map(|a| a.name.clone());
        current
            .map(|name| call(AutomationCall::LoadHappened(name)))
            .into_iter()
            .collect()
    }
}

fn call(call: AutomationCall) -> Effect {
    Effect::Request(Request::Automations(call))
}

impl App {
    /// Open the Runs screen on its automations (`/automations`).
    pub fn open_automations(&mut self) -> Vec<Effect> {
        self.runs_tab = RunsTab::Automations;
        self.show(Screen::Runs, Focus::Within)
    }

    pub(super) fn load_automations() -> Effect {
        call(AutomationCall::Load)
    }

    pub(super) fn automations_msg(&mut self, msg: AutomationsMsg) -> Vec<Effect> {
        match msg {
            AutomationsMsg::Listed(list) => {
                // Why it couldn't be listed is over once it is.
                if matches!(self.automations.said, Some(Said::Unlisted(_))) {
                    self.automations.said = None;
                }
                self.automations.list = Some(list);
                return self.automations.load_happened();
            }
            // A late answer for one selected before would take the place
            // of the selected one's.
            AutomationsMsg::Happened(of, fires) => {
                if self.automations.current().is_some_and(|a| a.name == of) {
                    self.automations.happened = Some((of, fires));
                }
            }
            AutomationsMsg::Did(note) => {
                self.note(&note);
                self.automations.said = Some(Said::Did(note));
            }
            AutomationsMsg::Failed(call, why) => {
                self.note(&why);
                self.automations.said = Some(match call {
                    AutomationCall::Load | AutomationCall::LoadHappened(_) => Said::Unlisted(why),
                    _ => Said::Failed(why),
                });
            }
        }
        Vec::new()
    }

    /// `/automate`: the kill switch, or the tab.
    pub fn automate(&mut self, args: &[&str]) -> Option<Vec<Effect>> {
        match args {
            [] => Some(self.open_automations()),
            ["pause-all"] => Some(vec![call(AutomationCall::PauseAll)]),
            ["resume-all"] => Some(vec![call(AutomationCall::ResumeAll)]),
            _ => None,
        }
    }

    pub(super) fn automations_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        // What forged said stays until you do something next; why the
        // automations couldn't be listed, until they are.
        if !matches!(self.automations.said, Some(Said::Unlisted(_))) {
            self.automations.said = None;
        }
        let (at, last) = (
            self.automations.at(),
            self.automations.shown().len().saturating_sub(1),
        );
        let current = self
            .automations
            .current()
            .map(|a| (a.name.clone(), a.switch));
        match (key.code, current) {
            (KeyCode::Esc, _) => self.step_out(),
            // Up from the first one is the header again.
            (KeyCode::Char('k') | KeyCode::Up, _) if at == 0 => self.step_out(),
            (KeyCode::Char('k') | KeyCode::Up, _) => return self.automations.select(at - 1),
            (KeyCode::Char('j') | KeyCode::Down, _) => {
                return self.automations.select((at + 1).min(last));
            }
            (KeyCode::Char(' '), Some((name, AutomationSwitch::On))) => {
                return vec![call(AutomationCall::SwitchOff(name))];
            }
            (
                KeyCode::Char(' '),
                Some((name, AutomationSwitch::Off | AutomationSwitch::Tripped)),
            ) => {
                return vec![call(AutomationCall::SwitchOn(name))];
            }
            (KeyCode::Char('r'), Some((name, _))) => {
                return vec![call(AutomationCall::RunNow(name))];
            }
            _ => {}
        }
        Vec::new()
    }
}
