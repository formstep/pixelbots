//! The automations tab of the Runs screen (spec §10.4): every automation
//! under what starts it, and the selected one's guards and what last
//! happened to it. `space` switches it on or off on this Mac, `r` starts
//! its bot now; `/automate pause-all` is the kill switch. The Settings
//! screen lists the same automations and switches them the same way.

use crate::tui::app::{App, Effect, Request, Screen};
use crate::tui::commands::{Ran, Refusal};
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
    /// What last happened to an automation, by its name, or why it can't
    /// be read.
    happened: Option<(String, Result<Vec<AutomationFire>, String>)>,
    /// Why the automations can't be listed: until they are.
    unlisted: Option<String>,
    /// What you last asked here and what forged said to that. About one
    /// automation, it stays until the next `space` or `r` or until the tab
    /// opens again; about all of them, until your next key on the tab.
    said: Option<(AutomationCall, Said)>,
    /// The automation last switched and what forged said to that, which
    /// Settings shows on its line: until you switch another, or until
    /// Settings opens again.
    pub switched: Option<(String, Said)>,
}

/// What forged said to what you asked, shown where you asked it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Did(String),
    Failed(String),
}

/// What forged said for the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomationsMsg {
    Listed(AutomationList),
    /// What last happened to the one named.
    Happened(String, Vec<AutomationFire>),
    /// It did what you asked, as this note says.
    Did(AutomationCall, String),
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

impl AutomationCall {
    /// The automation it's about; none if it's about all of them.
    fn about(&self) -> Option<&str> {
        match self {
            Self::LoadHappened(name)
            | Self::SwitchOn(name)
            | Self::SwitchOff(name)
            | Self::RunNow(name) => Some(name),
            Self::Load | Self::PauseAll | Self::ResumeAll => None,
        }
    }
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

    /// What last happened to the one selected, or why it can't be read,
    /// once forged has said.
    pub fn happened(&self) -> Option<Result<&[AutomationFire], &str>> {
        let (of, fires) = self.happened.as_ref()?;
        let current = self.current()?;
        (*of == current.name).then(|| fires.as_deref().map_err(String::as_str))
    }

    /// Why the automations can't be listed, until they are.
    pub fn unlisted(&self) -> Option<&str> {
        self.unlisted.as_deref()
    }

    /// What came of what you last asked about the one named `name`.
    pub fn said_of(&self, name: &str) -> Option<&Said> {
        let (call, said) = self.said.as_ref()?;
        (call.about() == Some(name)).then_some(said)
    }

    /// What came of what you last asked about all of them, or about one
    /// that isn't listed, which has no line to say it on.
    pub fn said_of_all(&self) -> Option<&Said> {
        let (call, said) = self.said.as_ref()?;
        let shown = self.shown();
        let has_line = |name| shown.iter().any(|a| a.name == name);
        (!call.about().is_some_and(has_line)).then_some(said)
    }

    /// Whether what's said now is that all of them were paused.
    pub fn says_paused(&self) -> bool {
        matches!(self.said, Some((AutomationCall::PauseAll, Said::Did(_))))
    }

    /// The tab opens: what came of a key on one automation goes. What came
    /// of pausing or resuming them all stays, as that's typed in the chat.
    pub(super) fn opened(&mut self) {
        self.said.take_if(|(call, _)| call.about().is_some());
    }

    /// How many are switched on here.
    pub fn on(&self) -> usize {
        let all = self.shown();
        all.iter()
            .filter(|a| a.switch == AutomationSwitch::On)
            .count()
    }

    /// Move `by` automations in the list, stopping at its ends.
    pub(super) fn step(&mut self, by: isize) -> Vec<Effect> {
        let last = self.shown().len().saturating_sub(1);
        self.select(self.at().saturating_add_signed(by).min(last))
    }

    /// Select the one named `name`, if it's listed.
    pub(super) fn pick(&mut self, name: &str) -> Vec<Effect> {
        let at = self.shown().iter().position(|a| a.name == name);
        at.map_or_else(Vec::new, |at| self.select(at))
    }

    fn select(&mut self, at: usize) -> Vec<Effect> {
        self.selected = self.shown().get(at).map(|a| a.name.clone());
        self.load_happened()
    }

    /// `space` on the one named `name`: switch it off on this Mac if it's
    /// on, else on. What forged said before is forgotten.
    pub fn switch(&mut self, name: &str) -> Vec<Effect> {
        self.said = None;
        self.switched = None;
        let shown = self.shown();
        let Some(found) = shown.iter().find(|a| a.name == name) else {
            return Vec::new();
        };
        let name = found.name.clone();
        vec![call(match found.switch {
            AutomationSwitch::On => AutomationCall::SwitchOff(name),
            AutomationSwitch::Off | AutomationSwitch::Tripped => AutomationCall::SwitchOn(name),
        })]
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
                self.automations.unlisted = None;
                self.automations.list = Some(list);
                return self.automations.load_happened();
            }
            AutomationsMsg::Happened(of, fires) => self.happened(of, Ok(fires)),
            AutomationsMsg::Did(call, note) => {
                self.note(&note);
                self.automations_answered(call, Said::Did(note));
            }
            AutomationsMsg::Failed(call, why) => {
                self.note(&why);
                match call {
                    AutomationCall::Load => self.automations.unlisted = Some(why),
                    AutomationCall::LoadHappened(of) => self.happened(of, Err(why)),
                    call => self.automations_answered(call, Said::Failed(why)),
                }
            }
        }
        Vec::new()
    }

    /// What forged said to `call`: the tab shows it whatever you asked,
    /// Settings only what came of a switch.
    fn automations_answered(&mut self, call: AutomationCall, said: Said) {
        if let AutomationCall::SwitchOn(name) | AutomationCall::SwitchOff(name) = &call {
            let switched = Some((name.clone(), said.clone()));
            self.keep_line_shown(|app| app.automations.switched = switched);
        }
        self.automations.said = Some((call, said));
    }

    /// What happened to `of`, if it's still the one selected: a late answer
    /// for one selected before would take the place of the selected one's.
    fn happened(&mut self, of: String, fires: Result<Vec<AutomationFire>, String>) {
        if self.automations.current().is_some_and(|a| a.name == of) {
            self.automations.happened = Some((of, fires));
        }
    }

    /// `/automate`: the kill switch, or the tab.
    pub fn automate(&mut self, args: &[&str]) -> Ran {
        match args {
            [] => Ok(self.open_automations()),
            ["pause-all"] => Ok(vec![call(AutomationCall::PauseAll)]),
            ["resume-all"] => Ok(vec![call(AutomationCall::ResumeAll)]),
            _ => Err(Refusal::Words),
        }
    }

    pub(super) fn automations_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        // What came of a key on one stays while you move; what's said of
        // all of them, until any key.
        let acts = matches!(key.code, KeyCode::Char(' ' | 'r'));
        let said = &mut self.automations.said;
        said.take_if(|(call, _)| acts || call.about().is_none());
        let at = self.automations.at();
        let current = self.automations.current().map(|a| a.name.clone());
        match (key.code, current) {
            (KeyCode::Esc, _) => self.step_out(),
            // Up from the first one is the header again.
            (KeyCode::Char('k') | KeyCode::Up, _) if at == 0 => self.step_out(),
            (KeyCode::Char('k') | KeyCode::Up, _) => return self.automations.step(-1),
            (KeyCode::Char('j') | KeyCode::Down, _) => {
                return self.automations.step(1);
            }
            (KeyCode::Char(' '), Some(name)) => return self.automations.switch(&name),
            (KeyCode::Char('r'), Some(name)) => {
                return vec![call(AutomationCall::RunNow(name))];
            }
            _ => {}
        }
        Vec::new()
    }
}
