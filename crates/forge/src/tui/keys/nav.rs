//! Moving around the TUI (spec §17.3, "Every key" in
//! docs/design/sidebar-screens.md). There are three steps, and `⏎` goes in
//! as `esc` goes out: the places, the page, and what you opened in it. With
//! the sidebar beside the page the places and the page's views are one step:
//! ↑/↓ go to another place and ←/→ to another of its views. In a terminal too
//! narrow for it the views are a step of their own, and `esc` there shows the
//! places over the whole screen. `tab` writes in the prompt from anywhere.
//!
//! The page follows as you go through the places, with what's loaded: the
//! rest is asked for once you've rested on one for [`REST_MS`].

use crate::tui::app::{App, Effect, Focus, Screen};
use crate::tui::page_prompt::Said;
use crate::tui::places::{Place, View};
use crate::tui::screens::Part;
use crate::tui::view::{self, Reading};
use forge_proto::LEAD_CHAT;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::collections::HashMap;

mod hints;

pub(super) use hints::hints;

/// How long you rest on a place before what it shows is loaded.
const REST_MS: i64 = 250;

/// What a place you went to with the arrows still has to load.
#[derive(Debug)]
pub struct Held {
    since_ms: i64,
    loads: Vec<Effect>,
}

impl Held {
    pub fn loads(self) -> Vec<Effect> {
        self.loads
    }
}

/// What going from place to place keeps.
#[derive(Debug, Default)]
pub struct Moves {
    /// Whether the wheel turned the sidebar, which then doesn't follow the
    /// place you're in until you go to another.
    pub turned: bool,
    /// Each place you were in, as you left it.
    left: HashMap<Place, Left>,
    /// What the place you went to with the arrows has to load.
    pub held: Option<Held>,
}

/// How you left a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Left {
    view: View,
    /// The card that was open on its board.
    card: Option<u64>,
}

impl App {
    /// Show `screen` with the keys on `focus`, or on the nearest focus that
    /// screen has; what it shows is loaded.
    pub(crate) fn show(&mut self, screen: Screen, focus: Focus) -> Vec<Effect> {
        let from = self.turn_to(screen, focus);
        self.settle_project();
        self.load_shown(from)
    }

    /// Load what the screen shows, coming `from` another.
    fn load_shown(&mut self, from: Screen) -> Vec<Effect> {
        match self.screen {
            Screen::Factory => {
                if from != Screen::Factory {
                    self.factory_opened();
                }
                self.show_part(self.factory.part)
            }
            Screen::Knowledge => vec![Self::load_knowledge()],
            Screen::ProjectFiles => self.load_files_page(),
            Screen::Settings => self.load_settings(),
            Screen::About => self.load_about(),
            Screen::Memory => vec![self.memory.load()],
            Screen::Chat | Screen::Project | Screen::Card | Screen::Waiting | Screen::Work => {
                Vec::new()
            }
        }
    }

    /// Turn to `screen`, with nothing loaded yet; the screen you were on.
    pub(in crate::tui) fn turn_to(&mut self, screen: Screen, focus: Focus) -> Screen {
        if let Some(view) = self.view_lit() {
            let card = self.card_page();
            self.moves
                .left
                .insert(self.place_lit(), Left { view, card });
        }
        // Settings shows its selected line again when you come back.
        self.settings.read = None;
        // A chat you left isn't moved behind your back.
        self.search = None;
        if self.screen != screen {
            self.left_page();
            self.folds.left();
        }
        if screen != Screen::Card {
            self.leave_card();
        }
        self.moves.turned = false;
        self.focus = screen.focus(focus);
        std::mem::replace(&mut self.screen, screen)
    }

    /// What the keys act on now. The places have the whole screen only where
    /// there's no sidebar, and a page without views isn't a step of its own
    /// there.
    pub fn keys_on(&self) -> Focus {
        let beside = view::has_sidebar(self);
        match self.screen.focus(self.focus) {
            Focus::Places if beside => Focus::Navigating,
            Focus::Navigating if !beside && self.views_of(&self.place_lit()).is_empty() => {
                Focus::Places
            }
            focus => focus,
        }
    }

    /// Whether the keys are out of the page: they go to other places and
    /// views, and nothing on the page is theirs.
    pub fn out_of_the_page(&self) -> bool {
        matches!(self.keys_on(), Focus::Navigating | Focus::Places)
    }

    /// Go to `place` as you left it, the first time to its first view.
    pub(in crate::tui) fn go_to_place(&mut self, place: &Place, focus: Focus) -> Vec<Effect> {
        let views = self.views_of(place);
        let left = self.moves.left.get(place).copied();
        let left = left.filter(|left| views.contains(&left.view));
        if let (
            Place::Project(name),
            Some(Left {
                card: Some(card), ..
            }),
        ) = (place, left)
            && self.board.project_of(card) == Some(name)
        {
            let effects = self.show_card(name, card);
            self.focus = focus;
            return effects;
        }
        let first = views.first().copied();
        self.go_to_view(place, left.map(|left| left.view).or(first), focus)
    }

    /// Go to `view` of `place`; a place without views has none.
    pub(in crate::tui) fn go_to_view(
        &mut self,
        place: &Place,
        view: Option<View>,
        focus: Focus,
    ) -> Vec<Effect> {
        let setup;
        let (screen, chat) = match (place, view) {
            (Place::Waiting, _) => (Screen::Waiting, Some(LEAD_CHAT)),
            (Place::Knowledge, _) => (Screen::Knowledge, None),
            (Place::Settings, _) => (Screen::Settings, None),
            (Place::Factory, Some(View::Activity | View::Used)) => {
                (Screen::Factory, Some(LEAD_CHAT))
            }
            (Place::Factory, _) => (Screen::Chat, Some(LEAD_CHAT)),
            // What it works on is in every project, and what you write to it
            // stands in the factory's chat.
            (Place::Bot(_), Some(View::Memory)) => (Screen::Memory, Some(LEAD_CHAT)),
            // Its setup asks and reads the answers in its own chat.
            (Place::Bot(bot), Some(View::Setup)) => {
                setup = format!("@{bot}");
                (Screen::Chat, Some(setup.as_str()))
            }
            (Place::Bot(_), _) => (Screen::Work, Some(LEAD_CHAT)),
            (Place::Project(name), view) => {
                let screen = match view {
                    Some(View::Chat) => Screen::Chat,
                    Some(View::Files) => Screen::ProjectFiles,
                    Some(View::About) => Screen::About,
                    _ => Screen::Project,
                };
                (screen, Some(name.as_str()))
            }
        };
        if (self.screen, &self.place_lit()) != (screen, place) {
            self.pages.about_from = 0;
            self.read_files_anew();
        }
        let from = self.turn_to(screen, focus);
        if let Place::Bot(bot) = place {
            self.turn_to_bot(bot);
        }
        let mut effects = chat.map_or_else(Vec::new, |chat| self.open(chat));
        self.settle_project();
        // One view shows how the factory does, and one what that used.
        if screen == Screen::Factory {
            self.factory_opened();
            let used = view == Some(View::Used);
            let part = if used { Part::Used } else { Part::Overview };
            effects.extend(self.show_part(part));
        } else {
            // What the chat needs too is asked for once.
            for load in self.load_shown(from) {
                if !effects.contains(&load) {
                    effects.push(load);
                }
            }
        }
        effects
    }

    /// The place `by` further down the sidebar, or up; none past its ends.
    /// What it has to load waits until you rest there.
    pub(in crate::tui) fn step_place(&mut self, by: isize) {
        let places = self.places();
        let lit = self.place_lit();
        let at = places.iter().position(|place| *place == lit);
        let to = match at {
            Some(at) => at.saturating_add_signed(by),
            None => 0,
        };
        let to = to.min(places.len().saturating_sub(1));
        if Some(to) == at {
            return;
        }
        let loads = self.go_to_place(&places[to], self.focus);
        self.moves.held = Some(Held {
            since_ms: self.now_ms,
            loads,
        });
    }

    /// If the place you were in isn't there any more, now that there are
    /// others than those `before`: the next one, or the last. The prompt's
    /// rule says which went.
    pub(in crate::tui) fn leave_place_gone(&mut self, before: &[Place]) -> Vec<Effect> {
        let lit = self.place_lit();
        let places = self.places();
        let was = before.iter().position(|place| *place == lit);
        let Some(at) = was.filter(|_| !places.contains(&lit)) else {
            return Vec::new();
        };
        let (Place::Project(name) | Place::Bot(name)) = lit else {
            return Vec::new();
        };
        let next = &places[at.min(places.len() - 1)];
        let effects = self.go_to_place(next, Focus::Navigating);
        self.say_on_page(Said::PlaceGone(name));
        effects
    }

    /// Another view of the place you're in, to the left (`-1`) or the right.
    pub(in crate::tui) fn step_view(&mut self, by: isize) -> Vec<Effect> {
        let place = self.place_lit();
        let views = self.views_of(&place);
        let at = views.iter().position(|view| Some(*view) == self.view_lit());
        let to = at.unwrap_or(0).saturating_add_signed(by);
        match views.get(to) {
            Some(view) if at != Some(to) => self.go_to_view(&place, Some(*view), self.focus),
            _ => Vec::new(),
        }
    }

    /// What the place you rest on has to load, once you've rested there.
    pub(in crate::tui) fn rested(&mut self) -> Vec<Effect> {
        let rests = |held: &mut Held| self.now_ms - held.since_ms >= REST_MS;
        let held = self.moves.held.take_if(rests);
        held.map_or_else(Vec::new, Held::loads)
    }

    /// A key out of the page.
    pub(super) fn navigating(&mut self, key: KeyEvent) -> Vec<Effect> {
        let over_the_screen = self.keys_on() == Focus::Places;
        let beside = view::has_sidebar(self);
        match key.code {
            KeyCode::Up if beside || over_the_screen => self.step_place(-1),
            KeyCode::Down if beside || over_the_screen => self.step_place(1),
            KeyCode::Left if !over_the_screen => return self.step_view(-1),
            KeyCode::Right if !over_the_screen => return self.step_view(1),
            // A page's views are the step between.
            KeyCode::Enter if over_the_screen && !self.views_of(&self.place_lit()).is_empty() => {
                self.focus = Focus::Navigating;
            }
            KeyCode::Enter => self.go_in(),
            KeyCode::Esc if !beside && !over_the_screen => self.focus = Focus::Places,
            _ => {}
        }
        Vec::new()
    }

    /// `⏎` into the page: a chat is written in, any other has its keys.
    fn go_in(&mut self) {
        self.asks.unpick();
        self.focus = match self.screen {
            Screen::Chat => Focus::Typing,
            _ if self.nothing_to_show() => return,
            _ => Focus::Within,
        };
    }

    /// `esc` out of the page.
    pub(in crate::tui) fn go_out(&mut self) {
        self.asks.unpick();
        self.focus = Focus::Navigating;
    }

    /// `pgup`/`pgdn` from anywhere: the text the screen shows, `by` lines
    /// on (down) or back (up): a page of the document on the Knowledge
    /// screen or of a project's file; what a project is about; on the factory
    /// page a page of what's picked, or of the selected run's steps; else
    /// what was said on the open card or in the chat.
    pub(super) fn page(&mut self, by: isize) -> Vec<Effect> {
        if self.install_settled() {
            self.page_install(by.signum());
            return Vec::new();
        }
        let page = if by > 0 {
            Reading::next_page
        } else {
            Reading::page_back
        };
        match self.screen {
            Screen::Knowledge => self.read_on(page),
            Screen::Project | Screen::Work | Screen::Waiting | Screen::Memory => {}
            Screen::ProjectFiles => self.read_file_on(page),
            Screen::About => self.read_about(by),
            Screen::Factory if self.factory.part.is_list() => self.read_picked(page),
            Screen::Factory if view::steps_scroll(self) => {
                self.steps_from = view::steps_paged(self, by > 0);
            }
            _ => return self.scroll_chat(by),
        }
        Vec::new()
    }

    /// The chat a command is written in, where what comes of it is said: from
    /// a project's pages that project's, and from anywhere else the factory's.
    pub(super) fn go_to_commands(&mut self) -> Vec<Effect> {
        let chat = match self.in_project() {
            Some(project) => project.to_string(),
            None => LEAD_CHAT.to_string(),
        };
        self.go_to_chat(&chat, Focus::Typing)
    }

    /// `/` anywhere but in a draft: a chat's composer with the command
    /// palette open (spec §6.4).
    pub(in crate::tui) fn start_command(&mut self) -> Vec<Effect> {
        let effects = self.go_to_commands();
        if self.composer.is_empty() {
            self.composer.push('/');
        } else {
            self.note("the composer holds a draft; ^u clears it");
        }
        effects
    }

    /// `/projects`: the places, on the project you're in, or else on the
    /// first one.
    pub(in crate::tui) fn go_to_projects(&mut self) -> Vec<Effect> {
        let is_project = |place: &Place| matches!(place, Place::Project(_));
        self.focus = self.places_focus();
        match self.places().into_iter().find(is_project) {
            Some(_) if is_project(&self.place_lit()) => Vec::new(),
            Some(first) => self.go_to_place(&first, self.focus),
            None => {
                self.note("there's no project yet: tell the lead what you want to build");
                Vec::new()
            }
        }
    }

    /// The keys among the places, where those stand now.
    fn places_focus(&self) -> Focus {
        if view::has_sidebar(self) {
            Focus::Navigating
        } else {
            Focus::Places
        }
    }

    /// `part` of the factory, from wherever you are, over its chat.
    pub(in crate::tui) fn go_to_factory(&mut self, part: Part) -> Vec<Effect> {
        let mut effects = self.open(LEAD_CHAT);
        effects.extend(self.open_part(part));
        effects
    }
}

#[cfg(test)]
mod tests;
