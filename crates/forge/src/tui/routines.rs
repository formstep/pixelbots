//! The factory page's routines (spec §10.4): every one of them, and the
//! selected one's guards and what last happened to it. `space` switches it
//! on or off on this Mac, `r` starts its bot now; `p` and `/routines
//! pause-all` are the kill switch. The Settings screen lists the same
//! routines and switches them the same way.

use crate::tui::app::{App, Effect, Request};
use crate::tui::commands::{Ran, Refusal};
use crate::tui::screens::Part;
use forge_proto::{RoutineFire, RoutineInfo, RoutineList, RoutineSwitch, TriggerKind};
use ratatui::crossterm::event::KeyCode;

/// What starts routines, in the order the page lists them.
const KINDS: [TriggerKind; 6] = [
    TriggerKind::Commit,
    TriggerKind::PullRequest,
    TriggerKind::ErrorSource,
    TriggerKind::Schedule,
    TriggerKind::Card,
    TriggerKind::RunFinished,
];

/// What the page shows of them.
#[derive(Debug, Clone, Default)]
pub struct RoutinesTab {
    /// What forged listed, once it has.
    pub list: Option<RoutineList>,
    /// The one whose detail shows, by name.
    selected: Option<String>,
    /// What last happened to a routine, by its name, or why it can't
    /// be read.
    happened: Option<(String, Result<Vec<RoutineFire>, String>)>,
    /// Why the routines can't be listed: until they are.
    unlisted: Option<String>,
    /// What you last asked here and what forged said to that. About one
    /// routine, it stays until the next `space` or `r` or until the page
    /// opens again; about all of them, until your next key on the page.
    said: Option<(RoutineCall, Said)>,
    /// The routine last switched and what forged said to that, which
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

/// What forged said of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoutinesMsg {
    Listed(RoutineList),
    /// What last happened to the one named.
    Happened(String, Vec<RoutineFire>),
    /// It did what you asked, as this note says.
    Did(RoutineCall, String),
    /// What was asked wasn't done, as this says.
    Failed(RoutineCall, String),
}

/// A call to forged about them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoutineCall {
    Load,
    LoadHappened(String),
    SwitchOn(String),
    SwitchOff(String),
    RunNow(String),
    PauseAll,
    ResumeAll,
}

impl RoutineCall {
    /// The routine it's about; none if it's about all of them.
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

impl RoutinesTab {
    /// The routines as the page lists them: by what starts them.
    pub fn shown(&self) -> Vec<&RoutineInfo> {
        let all = self.list.iter().flat_map(|l| &l.routines);
        let all: Vec<&RoutineInfo> = all.collect();
        KINDS
            .iter()
            .flat_map(|kind| all.iter().copied().filter(move |a| a.on == *kind))
            .collect()
    }

    /// The one named `name`, if it's listed.
    pub fn named(&self, name: &str) -> Option<&RoutineInfo> {
        let mut all = self.list.iter().flat_map(|l| &l.routines);
        all.find(|a| a.name == name)
    }

    /// What last happened to the one selected, or why it can't be read,
    /// once forged has said.
    pub fn happened(&self) -> Option<Result<&[RoutineFire], &str>> {
        let (of, fires) = self.happened.as_ref()?;
        let selected = self.selected.as_ref()?;
        (of == selected).then(|| fires.as_deref().map_err(String::as_str))
    }

    /// Why the routines can't be listed, until they are.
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

    /// Whether all of them are paused, so that one that's on starts
    /// nothing.
    pub fn paused(&self) -> bool {
        let list = self.list.as_ref();
        list.is_some_and(|l| l.paused_at_ms.is_some())
    }

    /// How `a` is switched here, in a word or a few: one that's on is
    /// `paused` while they all are.
    pub fn switch_word(&self, a: &RoutineInfo) -> &'static str {
        if a.switch == RoutineSwitch::On && self.paused() {
            return "paused";
        }
        forge::routines::switch(a)
    }

    /// Whether what's said now is that all of them were paused.
    pub fn says_paused(&self) -> bool {
        matches!(self.said, Some((RoutineCall::PauseAll, Said::Did(_))))
    }

    /// The tab opens: what came of a key on one routine goes. What came
    /// of pausing or resuming them all stays, as that's typed in the chat.
    pub(super) fn opened(&mut self) {
        self.said.take_if(|(call, _)| call.about().is_some());
    }

    /// A key on the page: what came of one on a routine stays while you
    /// move; what's said of all of them, until any key.
    pub(super) fn keyed(&mut self, key: KeyCode) {
        let acts = matches!(key, KeyCode::Char(' ' | 'r'));
        self.said
            .take_if(|(call, _)| acts || call.about().is_none());
    }

    /// Select the one named `name`, and ask what last happened to it.
    pub(super) fn pick(&mut self, name: &str) -> Vec<Effect> {
        self.selected = Some(name.into());
        vec![call(RoutineCall::LoadHappened(name.into()))]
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
            RoutineSwitch::On => RoutineCall::SwitchOff(name),
            RoutineSwitch::Off | RoutineSwitch::Tripped => RoutineCall::SwitchOn(name),
        })]
    }
}

fn call(call: RoutineCall) -> Effect {
    Effect::Request(Request::Routines(call))
}

impl App {
    /// Open the factory page on its routines (`/routines`).
    pub fn open_routines(&mut self) -> Vec<Effect> {
        self.open_part(Part::Routines)
    }

    pub(super) fn load_routines() -> Effect {
        call(RoutineCall::Load)
    }

    pub(super) fn routines_msg(&mut self, msg: RoutinesMsg) -> Vec<Effect> {
        match msg {
            RoutinesMsg::Listed(list) => {
                self.routines.unlisted = None;
                self.routines.list = Some(list);
                return self.relisted();
            }
            RoutinesMsg::Happened(of, fires) => self.happened(of, Ok(fires)),
            RoutinesMsg::Did(call, note) => {
                self.note(&note);
                self.routines_answered(call, Said::Did(note));
            }
            RoutinesMsg::Failed(call, why) => {
                self.note(&why);
                match call {
                    RoutineCall::Load => self.routines.unlisted = Some(why),
                    RoutineCall::LoadHappened(of) => self.happened(of, Err(why)),
                    call => self.routines_answered(call, Said::Failed(why)),
                }
            }
        }
        Vec::new()
    }

    /// What forged said to `call`: the page shows it whatever you asked,
    /// Settings only what came of a switch.
    fn routines_answered(&mut self, call: RoutineCall, said: Said) {
        if let RoutineCall::SwitchOn(name) | RoutineCall::SwitchOff(name) = &call {
            let switched = Some((name.clone(), said.clone()));
            self.keep_line_shown(|app| app.routines.switched = switched);
        }
        self.routines.said = Some((call, said));
    }

    /// What happened to `of`, if it's still the one selected: a late answer
    /// for one selected before would take the place of the selected one's.
    fn happened(&mut self, of: String, fires: Result<Vec<RoutineFire>, String>) {
        if self.routines.selected.as_ref() == Some(&of) {
            self.routines.happened = Some((of, fires));
        }
    }

    /// `/routines`: the page, or the kill switch and the page, which says
    /// what came of it over the routines it's about.
    pub fn routines_command(&mut self, args: &[&str]) -> Ran {
        let all = match args {
            [] => return Ok(self.open_routines()),
            ["pause-all"] => RoutineCall::PauseAll,
            ["resume-all"] => RoutineCall::ResumeAll,
            _ => return Err(Refusal::Words),
        };
        let mut effects = self.open_routines();
        effects.push(call(all));
        Ok(effects)
    }

    /// `space` or `r` on the routine named `name`.
    pub(super) fn routine_key(&mut self, key: KeyCode, name: &str) -> Vec<Effect> {
        match key {
            KeyCode::Char(' ') => self.routines.switch(name),
            KeyCode::Char('r') => vec![call(RoutineCall::RunNow(name.into()))],
            _ => Vec::new(),
        }
    }
}
