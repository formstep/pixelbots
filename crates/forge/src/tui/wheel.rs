//! The wheel (spec §17.3): it scrolls the text the pointer is on, and
//! moves through the list it's on as `↑`/`↓` do. On Waiting it reads on in
//! the open item and opens no other. It never leaves a list and never changes
//! which ask the keys answer, so turning it can't make a letter you type
//! an answer.

use super::app::{App, Effect, Part, Screen};
use super::keys::KeyMode;
use super::spots::{List, Pane};
use super::view::{self, SettingsWalk};
use ratatui::crossterm::event::{MouseEvent, MouseEventKind};
use ratatui::layout::Position;

/// Rows of text one notch scrolls.
pub(super) const NOTCH: isize = 3;

/// The notches that scroll a pane `rows` tall by a page, or less.
pub fn page(rows: usize) -> isize {
    (rows.cast_signed() / NOTCH).max(1)
}

/// The wheel turned at a place on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turn {
    pub at: Position,
    /// How far down; up is less than 0.
    pub notches: isize,
}

impl Turn {
    /// The turn `mouse` reports, if it is one.
    pub fn of(mouse: MouseEvent) -> Option<Self> {
        let notches = match mouse.kind {
            MouseEventKind::ScrollUp => -1,
            MouseEventKind::ScrollDown => 1,
            _ => return None,
        };
        let at = Position::new(mouse.column, mouse.row);
        Some(Self { at, notches })
    }

    /// This turn and the `next` as one: a trackpad reports dozens a
    /// second, and in a list each move may ask forged for something.
    #[must_use]
    pub fn and(self, next: Self) -> Self {
        Self {
            at: next.at,
            notches: self.notches + next.notches,
        }
    }
}

impl App {
    pub fn wheel(&mut self, turn: Turn) -> Vec<Effect> {
        let effects = self.turn_wheel(turn);
        self.settled(effects)
    }

    /// What the wheel does, before the page settles after it.
    pub(super) fn turn_wheel(&mut self, turn: Turn) -> Vec<Effect> {
        let by = turn.notches;
        self.selection = None;
        match self.key_mode() {
            KeyMode::Warning
            | KeyMode::Form
            | KeyMode::ModelSettings
            | KeyMode::NewFactory
            | KeyMode::Entering(_) => {
                return Vec::new();
            }
            _ if self.nothing_to_show() => return Vec::new(),
            _ => {}
        }
        let pane = self.spots.pane_at(turn.at).map(|(_, pane)| pane);
        match self.screen {
            _ if pane == Some(Pane::Completions) => self.pick_completion(by),
            // The lit place stays, also once it's out of view.
            _ if pane == Some(Pane::Places) => {
                self.moves.turned = true;
                let top = self.spots.last_top(List::Places);
                let to = top.saturating_add_signed(by * NOTCH);
                self.spots.scrolled(List::Places, to);
            }
            // They have the whole screen.
            _ if !self.page_on_screen() => {}
            _ if self.install_form().is_some() => self.scroll_install(by * NOTCH),
            _ if pane == Some(Pane::Plan) => {
                self.read_plan(|reading| reading.moved(by * NOTCH));
            }
            Screen::Chat | Screen::Card => return self.scroll_chat(by * NOTCH),
            Screen::Project => self.wheel_project(by, pane),
            Screen::ProjectFiles if pane == Some(Pane::Text) => {
                self.read_file_on(|reading| reading.moved(by * NOTCH));
            }
            Screen::ProjectFiles => return self.step_project_file(by),
            Screen::About => self.read_about(by * NOTCH),
            Screen::Factory => return self.wheel_factory(by, pane),
            Screen::Knowledge if pane == Some(Pane::Text) => {
                self.read_on(|reading| reading.moved(by * NOTCH));
            }
            Screen::Knowledge => return self.step_document(by),
            Screen::Waiting if pane == Some(Pane::List) => {
                if !self.read_plan(|reading| reading.moved(by * NOTCH)) {
                    self.read_open(|reading| reading.moved(by * NOTCH));
                }
            }
            Screen::Waiting => {}
            Screen::Work => self.step_work(by),
            Screen::Memory => self.pick_memory(by),
            Screen::Settings => self.wheel_settings(by),
        }
        Vec::new()
    }

    /// Over a column the keys are its, and move down its cards.
    fn wheel_project(&mut self, by: isize, pane: Option<Pane>) {
        match pane {
            Some(Pane::Column(column)) if self.board.column != column => {
                self.board.pick_column(column);
            }
            _ => self.board.step_card(by),
        }
    }

    fn wheel_factory(&mut self, by: isize, pane: Option<Pane>) -> Vec<Effect> {
        match self.factory.part {
            // What's picked, which its keys act on, stays while you read it.
            part if part.is_list() && pane == Some(Pane::Text) => {
                self.read_picked(|reading| reading.moved(by * NOTCH));
            }
            Part::Used => self.read_picked(|reading| reading.moved(by * NOTCH)),
            Part::Overview | Part::Routines | Part::Connections => {
                return self.step_factory(by);
            }
            Part::Runs if pane == Some(Pane::Text) => {
                self.steps_from = view::steps_moved(self, by * NOTCH);
            }
            Part::Runs => return self.step_run(by),
            // An event is a row of text.
            Part::Log => self.log.step(by * NOTCH),
        }
        Vec::new()
    }

    /// Line by line, as the keys go, so that no row is passed unseen.
    fn wheel_settings(&mut self, by: isize) {
        for _ in 0..by.unsigned_abs() {
            match view::settings_walk(self, by > 0) {
                SettingsWalk::Stay => return,
                walk => self.walk(walk, by.signum()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Request};
    use crate::tui::keys::asks::tests::ask;
    use crate::tui::keys::project::tests::on_board;
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use crate::tui::knowledge::{KnowledgeCall, KnowledgeMsg, tests::knowledge};
    use crate::tui::messages::Place;
    use crate::tui::messages::tests::opened;
    use crate::tui::view::tests::screen;
    use forge_proto::RunStatus;
    use ratatui::crossterm::event::KeyCode;

    /// `app` on a screen this big, drawn.
    fn sized(mut app: App, width: u16, height: u16) -> App {
        app.update(Msg::Resized { width, height });
        screen(&app, width, height);
        app
    }

    fn turn(app: &mut App, (column, row): (u16, u16), notches: isize) -> Vec<Effect> {
        let at = Position::new(column, row);
        app.wheel(Turn { at, notches })
    }

    #[test]
    fn it_scrolls_the_open_chat_as_far_down_as_up() {
        let mut app = opened(100, (120, 40));
        turn(&mut app, (60, 10), -1);
        let up = app.place.clone();
        assert_ne!(up, Place::Newest);
        turn(&mut app, (60, 10), -1);
        turn(&mut app, (60, 10), 1);
        assert_eq!(app.place, up);
        turn(&mut app, (60, 10), 2);
        assert_eq!(app.place, Place::Newest);
    }

    /// The documents' list moves on, the one beside it is read on.
    #[test]
    fn it_turns_what_the_pointer_is_on() {
        let mut app = with_bots();
        app.show(Screen::Knowledge, Focus::Navigating);
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        let text = "a line\n\n".repeat(100);
        app.update(Msg::Knowledge(KnowledgeMsg::Shown {
            id: 1,
            text: Ok(text),
        }));
        let mut app = sized(app, 164, 40);
        let first = app.knowledge.current().map(|a| a.id);
        let focus = app.focus();

        assert!(turn(&mut app, (100, 20), 2).is_empty());
        assert_eq!(app.knowledge.current().map(|a| a.id), first);
        assert_eq!(app.knowledge.scroll, 6);
        // A click on the row that counts what's out of view turns it too.
        crate::tui::mouse::tests::click_on(&mut app, "more lines · pgdn");
        let down = app.knowledge.scroll;
        assert!(down > 20, "about a page: {down}");
        crate::tui::mouse::tests::click_on(&mut app, "lines above · pgup");
        assert_eq!(app.knowledge.scroll, 6);

        // Two notches in one turn: one document is asked for, not two.
        let effects = turn(&mut app, (40, 20), 2);
        let asked = app.knowledge.current().expect("a document").id;
        assert_ne!(Some(asked), first);
        assert_eq!(
            effects,
            [Effect::Request(Request::Knowledge(KnowledgeCall::Get(
                asked
            )))]
        );
        assert_eq!(app.focus(), focus, "the keys are where they were");
    }

    #[test]
    fn in_the_runs_it_moves_the_list_and_never_leaves_it() {
        let mut app = with_bots();
        let runs = (1..=5)
            .map(|n| run(n, "all", RunStatus::Completed))
            .collect();
        app.update(Msg::Runs(runs));
        app.open_part(Part::Runs);
        let mut app = sized(app, 164, 40);
        assert_eq!(
            turn(&mut app, (40, 20), 3),
            [Effect::Request(Request::LoadRun(app.runs[3].number))]
        );
        turn(&mut app, (40, 20), 9);
        assert_eq!(app.run_cursor, 4);
        turn(&mut app, (40, 20), -9);
        assert_eq!((app.run_cursor, app.focus()), (0, Focus::Within));
    }

    /// On a card's page its text moves, and what's said over it and under
    /// it goes to its ends with a click.
    #[test]
    fn in_an_open_card_it_reads_on_and_so_do_clicks_on_what_is_above_and_below() {
        use crate::tui::mouse::tests::click_on;
        let mut app = on_board();
        let board = app.board.info.as_mut().expect("the board");
        let card = board.cards.iter_mut().find(|c| c.number == 64);
        card.expect("it").description = "a line\n\n".repeat(60);
        let mut app = sized(app, 80, 24);
        press(&mut app, KeyCode::Enter);
        crate::tui::board::tests::written_on(&mut app, 64, &[]);
        let top = app.board.place.clone();
        turn(&mut app, (20, 12), 1);
        assert_ne!(app.board.place, top);
        click_on(&mut app, "↓ newer messages pgdn");
        assert_eq!(app.board.place, Some(Place::Newest));
        click_on(&mut app, "… what it asks for is above · home");
        assert_eq!(app.board.place, top);
        assert_eq!(app.board.open, Some(64), "the card stays open");
    }

    /// Older messages load as the wheel comes to the oldest one here, and
    /// with a click on the row that says there are some.
    #[test]
    fn a_click_on_what_is_said_of_older_messages_loads_them() {
        let mut app = opened(201, (120, 40));
        app.place = view::first_place(&app);
        let shown = screen(&app, 120, 40);
        assert!(shown.contains("⋯ older messages · pgup"), "{shown}");
        let effects = crate::tui::mouse::tests::click_on(&mut app, "⋯ older messages");
        assert_eq!(effects.len(), 1, "{effects:?}");
        assert!(
            screen(&app, 120, 40).contains("⋯ loading older messages…"),
            "it's on its way"
        );
    }

    /// Over another column the wheel first takes the keys there, as low as
    /// they were, then moves down its cards; over the sidebar it moves none.
    #[test]
    fn on_a_projects_page_it_goes_down_whats_under_it() {
        use crate::tui::project::tests::forty;
        let mut app = sized(forty(), 164, 40);
        for (column, first, next) in [(0, 97, 98), (2, 84, 85), (4, 77, 75)] {
            for card in [first, next] {
                turn(&mut app, (30 + 26 * column + 5, 14), 1);
                assert_eq!(app.card_at(), Some(card));
            }
        }
        turn(&mut app, (5, 5), 1);
        assert_eq!(app.card_at(), Some(75));
    }

    /// Beside the list of commands it scrolls the chat; a trackpad still
    /// rolling as you type `/` picks nothing for `⏎` to run.
    #[test]
    fn it_picks_a_command_only_over_their_list() {
        let mut app = with_bots();
        type_text(&mut app, "/");
        let mut app = sized(app, 120, 40);
        let first = app.completion().expect("the commands").selected;
        turn(&mut app, (60, 1), 2);
        assert_eq!(app.completion().expect("the commands").selected, first);
        turn(&mut app, (60, 30), 2);
        assert_eq!(app.completion().expect("the commands").selected, first + 2);

        // A click picks the one it's on, in either column, and runs none.
        let mut app = sized(app, 164, 44);
        for name in ["/quit", "/projects", "/help"] {
            let effects = crate::tui::mouse::tests::click_on(&mut app, name);
            assert_eq!(effects, [], "{name}");
            let list = app.completion().expect("the commands");
            assert_eq!(list.items[list.selected].insert, name[1..]);
            assert_eq!(app.composer.text(), "/");
        }

        // One on a count of those out of view picks further that way.
        let mut app = sized(app, 80, 24);
        let picked = |app: &App| app.completion().expect("the commands").selected;
        let last = picked(&app);
        crate::tui::mouse::tests::click_on(&mut app, "more lines");
        let up = picked(&app);
        assert!(up < last, "{up}");
        crate::tui::mouse::tests::click_on(&mut app, "more lines");
        assert!(picked(&app) > up);
    }

    /// Under a page the list lies over it, and the page under it stays.
    #[test]
    fn it_picks_in_the_list_over_a_page_and_moves_the_page_elsewhere() {
        let app = crate::tui::page_prompt::tests::written(on_board(), "@");
        let mut app = sized(app, 80, 24);
        let picked = |app: &App| app.completion().expect("the bots").selected;
        let card = app.board.current().map(|card| card.number);
        turn(&mut app, (20, 18), 1);
        assert_eq!(picked(&app), 1);
        assert_eq!(app.board.current().map(|card| card.number), card);
        turn(&mut app, (10, 9), 1);
        assert_eq!(picked(&app), 1);
        assert_ne!(app.board.current().map(|card| card.number), card);
    }

    /// Over the sidebar and over Waiting's page the lit ask stays lit; what
    /// its keys do then is told in `waiting::opened`.
    #[test]
    fn it_lights_no_other_ask() {
        let mut app = with_bots();
        let asks = (1..=4).map(|id| ask(id, "all", "cargo test", &[]));
        app.update(Msg::Asks(asks.collect()));
        app.open_waiting();
        crate::tui::keys::asks::tests::settle(&mut app);
        let first = app.live_card().expect("an ask");
        let mut app = sized(app, 120, 30);
        turn(&mut app, (5, 5), 1);
        assert_eq!(app.live_card(), Some(first), "over the sidebar it's left");
        turn(&mut app, (60, 15), 3);
        let lit = app.waiting_selected();
        assert_eq!(lit, Some(crate::tui::waiting::Item::Ask(first)));
        assert_eq!(app.live_card(), Some(first), "it's whole in view");
    }
}
