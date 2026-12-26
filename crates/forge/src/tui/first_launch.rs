//! First launch (spec §13.1, ADR 22): while the lead is the factory's only
//! bot and nothing has been said to it, Forge asks in its chat, in a form
//! where an ask's card goes, whether it may read your project's folder, then
//! what the bots should help with, and suggests others from the built-in
//! `starter` template.
//!
//! The form is the TUI's: none of it is stored, and nothing is read before
//! you say yes. In the list, `space` ticks a bot, `p` opens its `bot.toml`
//! in your editor to narrow what it may do (forged takes only a
//! narrowing, as `/install`'s `p`), and `⏎` adds the ticked bots. `esc`
//! leaves it; `/starter` brings it back. Like an ask's card, it takes no
//! keys until it has been on screen long enough to be seen.

use crate::tui::app::{App, CARD_SETTLE, Editing, Effect, Request};
use crate::tui::composer::{Edit, Writing};
use crate::tui::keys::held;
use crate::tui::messages::{Author, Entry};
use forge::text::{clean, one_line};
use forge_proto::{BotInfo, LEAD_CHAT, StarterAdded, StarterBot, StarterSuggestions};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::collections::BTreeMap;
use std::time::Instant;

/// The form's state.
#[derive(Debug, Clone)]
pub struct LaunchForm {
    pub step: Step,
    /// The lead's name, if it was the only bot when the form opened.
    pub alone: Option<String>,
    /// The folder forged would read, as it named it.
    pub folder: Option<String>,
    /// You said yes to reading it.
    pub read: bool,
    /// What forged read there, in its words; or why it read nothing.
    pub found: Option<String>,
    pub unread: Option<String>,
    /// The answer to being asked to read it that the arrows are on, which
    /// `⏎` gives: none until you pick one, so no `⏎` typed for something
    /// else answers.
    pub picked: Option<Reply>,
    /// What you're writing, then what you said, the bots should help with.
    pub answer: Writing,
    pub picks: Vec<Pick>,
    /// The pick selected.
    pub at: usize,
    /// What forged last refused, said at the form's top.
    pub refused: Option<String>,
    /// When the form, as it is now, was first drawn: it takes keys
    /// [`CARD_SETTLE`] after.
    pub drawn: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Asking forged which folder it would read.
    Opening,
    /// May Forge read it? `y` or `n`.
    Asking,
    Reading,
    /// What should the bots help with? You write it in the form.
    Answering,
    Suggesting,
    /// The bots, to tick, narrow and add.
    Picking,
    /// `⏎` was pressed: forged is writing them.
    Adding,
}

/// What you may answer when Forge asks to read your repo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Read,
    GoOn,
}

impl Reply {
    /// Both, as the form lists them.
    pub const ALL: [Self; 2] = [Self::Read, Self::GoOn];

    pub fn key(self) -> char {
        match self {
            Self::Read => 'y',
            Self::GoOn => 'n',
        }
    }

    fn of(key: KeyEvent, picked: Option<Self>) -> Option<Self> {
        match key.code {
            KeyCode::Enter => picked,
            KeyCode::Char(c) => Self::ALL.into_iter().find(|reply| reply.key() == c),
            _ => None,
        }
    }
}

/// A starter bot in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    /// As forged suggested it; its `permissions` and `refused` as forged
    /// last checked your narrowing.
    pub bot: StarterBot,
    pub ticked: bool,
    /// Its `bot.toml` as you narrowed it.
    pub narrowed: Option<String>,
    /// forged is checking your narrowing.
    pub checking: bool,
    /// The factory has a bot by its id: it's shown, never added again.
    pub here: bool,
}

impl Pick {
    /// What `p` opens: your narrowing, or the starter's.
    fn text(&self) -> &str {
        self.narrowed.as_deref().unwrap_or(&self.bot.bot_toml)
    }
}

/// A call to forged for the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StarterCall {
    /// The folder forged would read, what it read there if `yes` names it
    /// (the folder you said yes to), and the bots it suggests for `answer`.
    Suggest { yes: Option<String>, answer: String },
    /// Whether forged takes `text` as `bot`'s narrowed `bot.toml`.
    Check { bot: String, text: String },
    Add {
        bots: Vec<String>,
        narrowed: BTreeMap<String, String>,
    },
}

/// Whether `e` is what you or a bot said, and not Forge.
fn is_talk(e: &Entry) -> bool {
    match e.kind {
        Author::You | Author::Shell | Author::Bot => true,
        Author::Forge | Author::Local | Author::Unread => false,
    }
}

/// What forged said.
#[derive(Debug, Clone)]
pub enum StarterMsg {
    Suggested(StarterCall, Box<StarterSuggestions>),
    Added(StarterAdded),
    Failed(StarterCall, String),
}

impl LaunchForm {
    fn new(alone: Option<String>) -> Self {
        Self {
            step: Step::Opening,
            alone,
            folder: None,
            read: false,
            found: None,
            unread: None,
            picked: None,
            answer: Writing::default(),
            picks: Vec::new(),
            at: 0,
            refused: None,
            drawn: None,
        }
    }

    /// On to `step`, to be seen again before it takes keys.
    fn to(&mut self, step: Step) {
        self.step = step;
        self.drawn = None;
    }

    /// The bots ticked, by id.
    pub fn ticked(&self) -> impl Iterator<Item = &Pick> {
        self.picks.iter().filter(|p| p.ticked)
    }

    /// Why `⏎` doesn't add them now, if it doesn't.
    pub fn held(&self) -> Option<String> {
        if self.ticked().next().is_none() {
            return Some("tick a bot to add".into());
        }
        if let Some(p) = self.ticked().find(|p| p.checking) {
            return Some(format!("checking {}'s permissions", one_line(&p.bot.id)));
        }
        let refused = self.ticked().find(|p| !p.bot.refused.is_empty());
        refused.map(|p| format!("{}'s permissions aren't taken: p", one_line(&p.bot.id)))
    }
}

impl App {
    /// Open the form, unless it's open: forged names the folder it would
    /// read before anything is.
    pub(crate) fn open_launch(&mut self) -> Vec<Effect> {
        if self.launch.is_some() {
            return Vec::new();
        }
        self.launch = Some(LaunchForm::new(self.lead_alone()));
        let call = StarterCall::Suggest {
            yes: None,
            answer: String::new(),
        };
        vec![Effect::Request(Request::Starter(call))]
    }

    /// The form, if it's on screen: in the chat.
    /// Like `/install`'s, it gives way while you write a command or a
    /// message, and its keys with it.
    pub fn launch_form(&self) -> Option<&LaunchForm> {
        self.launch.as_ref().filter(|_| self.card_room())
    }

    /// Whether the form takes keys: on screen for [`CARD_SETTLE`], or
    /// taking your answer, which is yours to type at once.
    pub fn launch_settled(&self) -> bool {
        self.launch_form().is_some_and(|f| {
            f.step == Step::Answering || f.drawn.is_some_and(|at| at.elapsed() >= CARD_SETTLE)
        })
    }

    /// Text pasted while you write your answer: it's the answer's, on one
    /// line. False if the form isn't taking your answer.
    pub(super) fn launch_pasted(&mut self, line: &str) -> bool {
        if !self.launch_writing() {
            return false;
        }
        if let Some(form) = self.launch.as_mut() {
            line.chars().for_each(|c| form.answer.insert(c));
        }
        true
    }

    /// The factory's bots, loaded.
    pub(crate) fn bots_loaded(&mut self, bots: Vec<BotInfo>) -> Vec<Effect> {
        let places = self.places();
        self.bots = bots;
        let mut effects = self.leave_place_gone(&places);
        effects.extend(self.lead_known());
        effects.extend(self.offer_launch());
        effects
    }

    /// The lead's name, if it's the factory's only bot.
    fn lead_alone(&self) -> Option<String> {
        let lead = self.lead().filter(|_| self.bots.len() == 1)?;
        Some(clean(lead))
    }

    /// Open the form, once, if the lead is the only bot and nothing has been
    /// said in its chat (spec §13.1). It's decided when the bots, the
    /// projects and the chat are all here, whichever comes last. With
    /// another bot (you installed a template, or added it elsewhere), a form
    /// opened for the lead alone has nothing left to ask.
    pub(super) fn offer_launch(&mut self) -> Vec<Effect> {
        if self.lead().is_none() {
            return Vec::new();
        }
        if self.lead_alone().is_none() {
            let open = self.launch.as_ref();
            if open.is_some_and(|f| f.alone.is_some() && f.step != Step::Adding) {
                self.launch = None;
                self.note("The factory has more bots now. /starter suggests others.");
            }
            return Vec::new();
        }
        let chat = self.logs.get(LEAD_CHAT).filter(|log| log.is_loaded());
        let untouched = chat.is_some_and(|log| !log.entries.iter().any(is_talk));
        if !untouched || self.launch_offered || self.making_factory() {
            return Vec::new();
        }
        self.launch_offered = true;
        self.open_launch()
    }

    /// Whether the form takes what you type as your answer.
    pub(super) fn launch_writing(&self) -> bool {
        let form = self.launch_form().filter(|_| !self.out_of_the_page());
        form.is_some_and(|form| form.step == Step::Answering)
    }

    pub(crate) fn starter_msg(&mut self, msg: StarterMsg) -> Vec<Effect> {
        match msg {
            StarterMsg::Suggested(call, s) => self.suggested(&call, *s),
            StarterMsg::Added(done) => {
                if self.launch.as_ref().is_some_and(|f| f.step == Step::Adding) {
                    self.launch = None;
                }
                let n = done.bots.len();
                self.note(&format!(
                    "Added {}. {} in the factory's bots/ folder, yours to change.{}",
                    done.bots.join(", "),
                    if n == 1 {
                        "Its files are"
                    } else {
                        "Their files are"
                    },
                    forge::setups::waiting(&done.setups, "/setup")
                ));
                vec![
                    Effect::Request(Request::LoadBots),
                    Effect::Request(Request::LoadProjects),
                ]
            }
            StarterMsg::Failed(call, why) => {
                self.starter_failed(&call, why);
                Vec::new()
            }
        }
    }

    fn suggested(&mut self, call: &StarterCall, s: StarterSuggestions) -> Vec<Effect> {
        let Some(form) = self.launch.as_mut() else {
            return Vec::new();
        };
        if let StarterCall::Check { bot, text } = call {
            // Only the bot you narrowed, and only as you last narrowed it.
            let pick = form.picks.iter_mut().find(|p| &p.bot.id == bot);
            let now = s.bots.into_iter().find(|b| &b.id == bot);
            if let (Some(pick), Some(now)) = (pick, now)
                && pick.narrowed.as_ref() == Some(text)
            {
                pick.bot.permissions = now.permissions;
                pick.bot.refused = now.refused;
                pick.checking = false;
            }
            return Vec::new();
        }
        match form.step {
            // Forge asks only about a folder it would read: else it says
            // why not, and goes on.
            Step::Opening => {
                form.folder = s.folder;
                if form.folder.is_some() && s.unread.is_none() {
                    form.to(Step::Asking);
                } else {
                    form.unread = s.unread;
                    form.to(Step::Answering);
                }
            }
            Step::Reading => {
                form.found = s.found;
                form.unread = s.unread;
                form.to(Step::Answering);
            }
            Step::Suggesting => {
                let here: Vec<&str> = self.bots.iter().map(|b| b.id.as_str()).collect();
                let first = form.alone.is_some();
                form.picks = s
                    .bots
                    .into_iter()
                    .map(|mut bot| {
                        let here = here.contains(&bot.id.as_str());
                        if here {
                            bot.why = Some("in the factory already".into());
                        }
                        Pick {
                            ticked: bot.ticked && !here,
                            bot,
                            narrowed: None,
                            checking: false,
                            here,
                        }
                    })
                    // At first launch that's the lead, which the welcome names.
                    .filter(|pick| !(first && pick.here))
                    .collect();
                form.at = 0;
                form.to(Step::Picking);
            }
            _ => {}
        }
        Vec::new()
    }

    fn starter_failed(&mut self, call: &StarterCall, why: String) {
        let Some(form) = self.launch.as_mut() else {
            self.note(&why);
            return;
        };
        match call {
            StarterCall::Check { bot, text } => {
                if let Some(pick) = form.picks.iter_mut().find(|p| &p.bot.id == bot)
                    && pick.narrowed.as_ref() == Some(text)
                {
                    pick.checking = false;
                    pick.bot.refused = vec![why];
                }
            }
            StarterCall::Suggest { .. } => match form.step {
                Step::Opening => {
                    self.launch = None;
                    self.note(&why);
                }
                Step::Reading => {
                    form.unread = Some(why);
                    form.to(Step::Answering);
                }
                Step::Suggesting => {
                    form.refused = Some(why);
                    form.to(Step::Answering);
                }
                _ => {}
            },
            StarterCall::Add { .. } => {
                if form.step == Step::Adding {
                    form.refused = Some(why);
                    form.to(Step::Picking);
                }
            }
        }
    }

    /// `esc`, or a message to the lead: leave the form; nothing is added. Not
    /// while forged writes.
    pub(super) fn drop_launch(&mut self) -> Vec<Effect> {
        if self.launch.as_ref().is_some_and(|f| f.step == Step::Adding) {
            return Vec::new();
        }
        if self.launch.take().is_some() {
            self.note(
                "No bots were added. /starter suggests them again; /install adds a template's.",
            );
        }
        Vec::new()
    }

    /// A key for the form once it has settled.
    pub(super) fn launch_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let Some(form) = self.launch.as_mut() else {
            return Vec::new();
        };
        // `^y` and `alt+⏎` are for writing: they agree to nothing.
        if held(key) && (form.step != Step::Answering || key.code == KeyCode::Enter) {
            return Vec::new();
        }
        match (form.step, key.code) {
            (Step::Asking, KeyCode::Up | KeyCode::Down | KeyCode::Tab | KeyCode::BackTab) => {
                let forth = matches!(key.code, KeyCode::Down | KeyCode::Tab);
                form.picked = Some(match (form.picked, forth) {
                    (None, true) | (Some(_), false) => Reply::Read,
                    (None, false) | (Some(_), true) => Reply::GoOn,
                });
                Vec::new()
            }
            (Step::Asking, _) => match Reply::of(key, form.picked) {
                Some(Reply::Read) => {
                    form.read = true;
                    form.to(Step::Reading);
                    let call = StarterCall::Suggest {
                        yes: form.folder.clone(),
                        answer: String::new(),
                    };
                    vec![Effect::Request(Request::Starter(call))]
                }
                Some(Reply::GoOn) => {
                    form.to(Step::Answering);
                    Vec::new()
                }
                None => Vec::new(),
            },
            (Step::Answering, KeyCode::Enter) => {
                form.refused = None;
                form.to(Step::Suggesting);
                let call = StarterCall::Suggest {
                    yes: form.folder.clone().filter(|_| form.read),
                    answer: form.answer.text().trim().to_string(),
                };
                vec![Effect::Request(Request::Starter(call))]
            }
            (Step::Answering, _) => {
                if let Some(edit) = Edit::of(key) {
                    form.answer.edit(edit);
                }
                Vec::new()
            }
            (Step::Picking, KeyCode::Up) => {
                form.at = form.at.saturating_sub(1);
                Vec::new()
            }
            (Step::Picking, KeyCode::Down) => {
                form.at = (form.at + 1).min(form.picks.len().saturating_sub(1));
                Vec::new()
            }
            (Step::Picking, KeyCode::Char(' ')) => {
                if let Some(pick) = form.picks.get_mut(form.at)
                    && !pick.here
                {
                    pick.ticked = !pick.ticked;
                }
                Vec::new()
            }
            (Step::Picking, KeyCode::Char('p')) => match form.picks.get(form.at) {
                Some(pick) if !pick.here => vec![Effect::Edit(Editing::Starter {
                    bot: pick.bot.id.clone(),
                    text: pick.text().to_string(),
                })],
                _ => Vec::new(),
            },
            (Step::Picking, KeyCode::Enter) if form.held().is_none() => {
                let bots: Vec<String> = form.ticked().map(|p| p.bot.id.clone()).collect();
                let narrowed = form
                    .ticked()
                    .filter_map(|p| Some((p.bot.id.clone(), p.narrowed.clone()?)))
                    .collect();
                form.refused = None;
                form.to(Step::Adding);
                vec![Effect::Request(Request::Starter(StarterCall::Add {
                    bots,
                    narrowed,
                }))]
            }
            _ => Vec::new(),
        }
    }

    /// What you saved for `bot`'s `bot.toml` with `p`: forged checks it, and
    /// the list says what it came to. `None` if the form is gone.
    pub(crate) fn starter_narrowed(&mut self, bot: &str, text: String) -> Option<Request> {
        let form = self.launch.as_mut()?;
        let pick = form.picks.iter_mut().find(|p| p.bot.id == bot && !p.here)?;
        pick.ticked = true;
        pick.checking = true;
        pick.narrowed = Some(text.clone());
        let call = StarterCall::Check {
            bot: bot.to_string(),
            text,
        };
        Some(Request::Starter(call))
    }
}

#[cfg(test)]
pub(crate) mod tests;
