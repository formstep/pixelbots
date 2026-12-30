//! Moving around the TUI (spec §17.3, "Every key" in
//! docs/design/sidebar-screens.md). There are three steps, and `⏎` goes in
//! as `esc` goes out: the places, the page, and what you opened in it. With
//! the sidebar beside the page the places and the page's views are one step:
//! ↑/↓ go to another place and ←/→ to another of its views. In a terminal too
//! narrow for it the views are a step of their own, and `esc` there shows the
//! places over the whole screen. `tab` writes in the prompt from anywhere.
//!
//! Turning to a place and loading what it shows are two things. The page
//! follows as you go through the places, with what's loaded; once you've
//! rested on one for [`REST_MS`], what it still needs is worked out and asked
//! for. Whoever goes straight to a place ([`App::go_to_view`]) does both.

use crate::tui::app::{App, Effect, Focus, Request, Screen, board};
use crate::tui::board::BoardCall;
use crate::tui::page_prompt::Said;
use crate::tui::places::{Place, Stop, View};
use crate::tui::screens::Part;
use crate::tui::view::{self, Reading};
use forge_proto::LEAD_CHAT;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::collections::HashMap;

mod hints;

pub(super) use hints::hints;

/// How long you rest on a place before what it shows is loaded.
const REST_MS: i64 = 250;

/// What going from place to place keeps.
#[derive(Debug, Default)]
pub struct Moves {
    /// Whether the wheel turned the sidebar, which then doesn't follow the
    /// place you're in until you go to another.
    pub turned: bool,
    /// Whether the arrows took you to `+ new project`, until you go to a
    /// place or into the page (`App::on_new_project`).
    pub on_new_project: bool,
    /// Each place you were in, as you left it.
    left: HashMap<Place, Left>,
    /// Since when you've been on the place you went to with the arrows, until
    /// what it shows is asked for.
    pub held: Option<i64>,
}

/// How you left a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Left {
    view: View,
    /// The card that was open on its board.
    card: Option<u64>,
}

impl App {
    /// Show `screen` of the place you're in, with the keys on `focus` or on
    /// the nearest there is; what it shows is loaded.
    #[cfg(test)]
    pub(crate) fn show(&mut self, screen: Screen, focus: Focus) -> Vec<Effect> {
        let comes = self.screen != screen;
        self.turn_to(screen, focus);
        if comes && screen == Screen::Factory {
            self.factory_opened();
        }
        self.settle_project();
        self.load_shown()
    }

    /// Turn to `screen`, with nothing loaded yet.
    pub(in crate::tui) fn turn_to(&mut self, screen: Screen, focus: Focus) {
        if let Some(view) = self.view_lit() {
            let card = self.card_page();
            self.moves
                .left
                .insert(self.place_lit(), Left { view, card });
        }
        self.left_settings();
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
        self.moves.on_new_project = false;
        self.back_to_the_answers();
        self.screen = screen;
        self.hold_the_lit();
        self.put_keys(focus);
    }

    /// Turn to `view` of `place`, with nothing loaded yet; a place without
    /// views has none.
    pub(in crate::tui) fn turn_to_view(&mut self, place: &Place, view: Option<View>, focus: Focus) {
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
        let there = (self.screen, &self.place_lit()) == (screen, place);
        if !there {
            self.pages.about_from = 0;
            self.read_files_anew();
        }
        self.turn_to(screen, focus);
        if let Place::Bot(bot) = place {
            self.turn_to_bot(bot);
        }
        // In the chat you're in already nothing starts anew.
        if let Some(chat) = chat.filter(|chat| !there || self.current != *chat) {
            self.turn_to_chat(chat);
        }
        self.settle_project();
        // One view shows how the factory does, and one what that used.
        if screen == Screen::Factory {
            self.factory_opened();
            if view == Some(View::Used) {
                self.factory.part = Part::Used;
            }
        }
    }

    /// Turn to card `number` of `project`, with nothing loaded yet.
    fn turn_to_card(&mut self, project: &str, number: u64, focus: Focus) {
        let project = Place::Project(project.into());
        self.turn_to_view(&project, Some(View::Board), focus);
        self.turn_to(Screen::Card, focus);
        self.enter_card(number);
        self.settle_draft();
    }

    /// Turn to `place` as you left it, the first time to its first view.
    fn turn_to_place(&mut self, place: &Place, focus: Focus) {
        let views = self.views_of(place);
        let left = self.moves.left.get(place).copied();
        let left = left.filter(|left| views.contains(&left.view));
        if let (Place::Project(name), Some(card)) = (place, left.and_then(|left| left.card))
            && self.board.project_of(card) == Some(name)
        {
            return self.turn_to_card(name, card, focus);
        }
        let first = views.first().copied();
        self.turn_to_view(place, left.map(|left| left.view).or(first), focus);
    }

    /// Ask for what the place you're in shows and hasn't been asked for since
    /// you turned to it, however you came here.
    fn load_here(&mut self) -> Vec<Effect> {
        self.moves.held = None;
        let mut effects = match self.place_lit() {
            // They're of no project and no chat.
            Place::Knowledge | Place::Settings => board(self.board.load()),
            Place::Waiting | Place::Project(_) | Place::Bot(_) | Place::Factory => self.load_chat(),
        };
        // What the chat needs too is asked for once.
        for load in self.load_shown() {
            if !effects.contains(&load) {
                effects.push(load);
            }
        }
        effects
    }

    /// Ask for what the screen itself shows.
    fn load_shown(&mut self) -> Vec<Effect> {
        match self.screen {
            Screen::Factory => self.show_part(self.factory.part),
            Screen::Knowledge => vec![Self::load_knowledge()],
            Screen::ProjectFiles => self.load_files_page(),
            Screen::Settings => self.load_settings(),
            Screen::About => self.load_about(),
            Screen::Memory => vec![self.memory.load()],
            Screen::Card => self.card_page().map_or_else(Vec::new, |card| {
                let details = Effect::Request(Request::Board(BoardCall::Open(card)));
                vec![details, Self::read_card(card)]
            }),
            Screen::Chat | Screen::Project | Screen::Waiting | Screen::Work => Vec::new(),
        }
    }

    /// Go to `view` of `place`; a place without views has none.
    pub(in crate::tui) fn go_to_view(
        &mut self,
        place: &Place,
        view: Option<View>,
        focus: Focus,
    ) -> Vec<Effect> {
        self.go(|app| app.turn_to_view(place, view, focus))
    }

    /// Go to `place` as you left it, the first time to its first view.
    pub(in crate::tui) fn go_to_place(&mut self, place: &Place, focus: Focus) -> Vec<Effect> {
        self.go(|app| app.turn_to_place(place, focus))
    }

    /// Show card `number` of `project`, and ask for all of it.
    pub(in crate::tui) fn show_card(&mut self, project: &str, number: u64) -> Vec<Effect> {
        self.go(|app| app.turn_to_card(project, number, Focus::Within))
    }

    /// Do `turn` and ask for what shows then. Of where you were already the
    /// chat isn't asked for anew.
    fn go(&mut self, turn: impl FnOnce(&mut Self)) -> Vec<Effect> {
        let at = |app: &Self| (app.screen, app.place_lit(), app.current.clone());
        let before = at(self);
        turn(self);
        if self.moves.held.is_none() && at(self) == before {
            return self.load_shown();
        }
        self.load_here()
    }

    /// A click on `place`: its page is on screen, with the keys among its
    /// views, or in it where a narrow terminal has no step between.
    pub(in crate::tui) fn open_place(&mut self, place: &Place) -> Vec<Effect> {
        let effects = self.go_to_place(place, Focus::Navigating);
        if !self.page_on_screen() {
            self.go_in();
        }
        effects
    }

    /// The row `by` further down the sidebar, or up; none past its ends.
    /// What its place shows is loaded once you rest there. `+ new project`
    /// has no page, so the one you see stays.
    pub(in crate::tui) fn step_place(&mut self, by: isize) {
        let stops = self.stops();
        let lit = self.stop_lit();
        let at = stops.iter().position(|stop| *stop == lit);
        let to = match at {
            Some(at) => at.saturating_add_signed(by),
            None => 0,
        };
        let to = to.min(stops.len().saturating_sub(1));
        if Some(to) == at {
            return;
        }
        self.moves.turned = false;
        self.moves.on_new_project = stops[to] == Stop::NewProject;
        match &stops[to] {
            // Back on the place whose page stayed, it's as you left it.
            Stop::Place(place) if *place != self.place_lit() => {
                self.turn_to_place(place, self.focus());
            }
            Stop::Place(_) | Stop::NewProject => {}
        }
        self.moves.held = Some(self.now_ms);
    }

    /// If the place you were in isn't there any more, now that there are
    /// others than those `before`: the next one, or the last. The prompt's
    /// rule says which went, so unless you were among the places its page is
    /// on screen, also where only they are a step out of it.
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
        // Among the places the keys stay there.
        let focus = match self.focus() {
            Focus::Places => Focus::Places,
            _ => Focus::Navigating,
        };
        self.unsay();
        let effects = self.go_to_place(next, focus);
        if focus != Focus::Places && !self.page_on_screen() {
            self.put_keys(Focus::Within);
        }
        // What you began to write there or elsewhere may have moved with it.
        let says = match self.page_said() {
            Some(Said::DraftKept(of)) if of.as_ref() == Some(&name) => return effects,
            Some(Said::DraftKept(_)) => Said::DraftKept(None),
            _ => Said::PlaceGone(name),
        };
        self.say_on_page(says);
        effects
    }

    /// Another view of the place you're in, to the left (`-1`) or the right.
    pub(in crate::tui) fn step_view(&mut self, by: isize) -> Vec<Effect> {
        let place = self.place_lit();
        let views = self.views_of(&place);
        let at = views.iter().position(|view| Some(*view) == self.view_lit());
        let to = at.unwrap_or(0).saturating_add_signed(by);
        match views.get(to) {
            Some(view) if at != Some(to) => self.go_to_view(&place, Some(*view), self.focus()),
            _ => Vec::new(),
        }
    }

    /// What the place you rest on shows is asked for, once you've rested
    /// there.
    pub(in crate::tui) fn rested(&mut self) -> Vec<Effect> {
        let rests = |since: i64| self.now_ms - since >= REST_MS;
        if self.moves.held.is_some_and(rests) {
            self.load_here()
        } else {
            Vec::new()
        }
    }

    /// `key` was handled, and you were on a place you hadn't rested on yet:
    /// unless it took you on to the next one, what's here now doesn't wait
    /// any longer.
    pub(super) fn went_in(&mut self) -> Vec<Effect> {
        if self.moves.held.is_some() {
            return Vec::new();
        }
        self.load_here()
    }

    /// A key out of the page.
    pub(super) fn navigating(&mut self, key: KeyEvent) -> Vec<Effect> {
        let over_the_screen = !self.page_on_screen();
        let beside = self.panes.has_sidebar();
        match key.code {
            KeyCode::Up if beside || over_the_screen => self.step_place(-1),
            KeyCode::Down if beside || over_the_screen => self.step_place(1),
            KeyCode::Enter if self.on_new_project() => return self.open_new_project(),
            // The views are of the page beside it.
            KeyCode::Left | KeyCode::Right if self.on_new_project() => {}
            KeyCode::Left if !over_the_screen => return self.step_view(-1),
            KeyCode::Right if !over_the_screen => return self.step_view(1),
            // A page's views are the step between.
            KeyCode::Enter if over_the_screen && !self.views_of(&self.place_lit()).is_empty() => {
                self.put_keys(Focus::Navigating);
            }
            // There's nothing to do in the page, and the footer names no `⏎`.
            KeyCode::Enter if !over_the_screen && hints::into(self).is_none() => {}
            KeyCode::Enter => self.go_in(),
            KeyCode::Esc => self.put_keys(Focus::Places),
            _ => {}
        }
        Vec::new()
    }

    /// `⏎` into the page: a chat is written in, any other has its keys.
    fn go_in(&mut self) {
        self.asks.unpick();
        match self.screen {
            Screen::Chat => self.put_keys(Focus::Typing),
            _ if self.nothing_to_show() => {}
            _ => self.put_keys(Focus::Within),
        }
    }

    /// `esc` out of the page.
    pub(in crate::tui) fn go_out(&mut self) {
        self.asks.unpick();
        self.put_keys(Focus::Navigating);
    }

    /// `pgup`/`pgdn` from anywhere: the text the screen shows, `by` lines
    /// on (down) or back (up): a page of the document on the Knowledge
    /// screen or of a project's file; what a project is about; on the factory
    /// page a page of what's picked, or of the selected run's steps; on
    /// Waiting a page of the open item; a page of the plan that has the keys
    /// (`plan`); else what was said on the open card or in the chat. None where the places
    /// stand in the page's stead.
    pub(super) fn page(&mut self, by: isize) -> Vec<Effect> {
        if !self.page_on_screen() {
            return Vec::new();
        }
        if self.install_settled() {
            self.page_install(by.signum());
            return Vec::new();
        }
        let page = if by > 0 {
            Reading::next_page
        } else {
            Reading::page_back
        };
        // While you write under it, they scroll the chat over it.
        let plan = self.screen == Screen::Waiting || self.ask_has_keys();
        if plan && self.read_plan(page) {
            return Vec::new();
        }
        match self.screen {
            Screen::Knowledge => self.read_on(page),
            Screen::Project | Screen::Work | Screen::Memory => {}
            Screen::Waiting => self.read_open(page),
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
        self.put_keys(Focus::Places);
        match self.places().into_iter().find(is_project) {
            Some(_) if is_project(&self.place_lit()) => Vec::new(),
            Some(first) => self.go_to_place(&first, Focus::Places),
            None => {
                self.note("there's no project yet: tell the lead what you want to build");
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests;
