//! The wheel (spec §17.3): it scrolls the text the pointer is on, and
//! moves through the list it's on as `↑`/`↓` do, on every screen. It never
//! leaves a list and never changes what the keys act for, so turning it
//! can't make a letter you type an answer.

use super::app::{App, Effect, RunsTab, Screen};
use super::keys::KeyMode;
use super::spots::Pane;
use super::view::{self, SettingsWalk};
use ratatui::crossterm::event::{MouseEvent, MouseEventKind};
use ratatui::layout::Position;

/// Rows of text one notch scrolls.
const NOTCH: isize = 3;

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
        let by = turn.notches;
        self.selection = None;
        match self.key_mode() {
            KeyMode::Warning | KeyMode::Form | KeyMode::NewFactory | KeyMode::Entering(_) => {
                return Vec::new();
            }
            KeyMode::Install { .. } => {
                self.scroll_install(by * NOTCH);
                return Vec::new();
            }
            _ if self.nothing_to_show() => return Vec::new(),
            _ => {}
        }
        let pane = self.spots.pane_at(turn.at).map(|(_, pane)| pane);
        match self.screen {
            Screen::Chat if pane == Some(Pane::Completions) => self.pick_completion(by),
            Screen::Chat => return self.scroll_chat(by * NOTCH),
            Screen::Board if self.board.open.is_some() => self.scroll_card(by * NOTCH),
            Screen::Board => match pane {
                Some(Pane::Column(column)) => self.board.step_in(column, by),
                _ => self.board.step_card(by),
            },
            Screen::Runs => return self.wheel_runs(by, pane),
            Screen::Files if pane == Some(Pane::Text) => self.read_on(by * NOTCH),
            Screen::Files => return self.step_file(by),
            Screen::Waiting if pane == Some(Pane::List) => return self.pick(by),
            // The item in full, which its keys act on, stays.
            Screen::Waiting => {}
            Screen::Memory => self.pick_memory(by),
            Screen::Settings => self.wheel_settings(by),
        }
        Vec::new()
    }

    fn wheel_runs(&mut self, by: isize, pane: Option<Pane>) -> Vec<Effect> {
        match self.runs_tab {
            RunsTab::Runs if pane == Some(Pane::Text) => {
                self.steps_from = view::steps_moved(self, by * NOTCH);
            }
            RunsTab::Runs => return self.step_run(by),
            RunsTab::Automations => return self.automations.step(by),
            // An event is a row of text.
            RunsTab::Log => self.log.step(by * NOTCH),
        }
        Vec::new()
    }

    /// Line by line, as the keys go, so that no row is passed unseen.
    fn wheel_settings(&mut self, by: isize) {
        for _ in 0..by.unsigned_abs() {
            match view::settings_walk(self, by > 0) {
                SettingsWalk::Out | SettingsWalk::Stay => return,
                walk => self.walk(walk, by.signum()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Request};
    use crate::tui::files::{FilesCall, FilesMsg, tests::knowledge};
    use crate::tui::keys::asks::tests::ask;
    use crate::tui::keys::board::tests::on_board;
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use crate::tui::messages::{Place, tests::opened};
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
    fn it_scrolls_the_open_channel_as_far_down_as_up() {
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

    /// The files' list moves on, the file beside it is read on.
    #[test]
    fn it_turns_what_the_pointer_is_on() {
        let mut app = with_bots();
        app.show(Screen::Files, Focus::Navigating);
        app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        let text = "a line\n\n".repeat(100);
        app.update(Msg::Files(FilesMsg::Shown {
            id: 1,
            text: Ok(text),
        }));
        let mut app = sized(app, 164, 40);
        let first = app.files.current().map(|a| a.id);

        assert!(turn(&mut app, (100, 20), 2).is_empty());
        assert_eq!(app.files.current().map(|a| a.id), first);
        assert_eq!(app.files.scroll, 6);

        // Two notches in one turn: one file is asked for, not two.
        let effects = turn(&mut app, (10, 20), 2);
        let asked = app.files.current().expect("a file").id;
        assert_ne!(Some(asked), first);
        assert_eq!(
            effects,
            [Effect::Request(Request::Files(FilesCall::Get(asked)))]
        );
        assert_eq!(app.focus, Focus::Navigating, "the keys are where they were");
    }

    #[test]
    fn in_the_runs_it_moves_the_list_and_never_leaves_it() {
        let mut app = with_bots();
        let runs = (1..=5)
            .map(|n| run(n, "all", RunStatus::Completed))
            .collect();
        app.update(Msg::Runs(runs));
        app.show(Screen::Runs, Focus::Within);
        let mut app = sized(app, 164, 40);
        assert_eq!(
            turn(&mut app, (10, 20), 3),
            [Effect::Request(Request::LoadRun(app.runs[3].number))]
        );
        turn(&mut app, (10, 20), 9);
        assert_eq!(app.run_cursor, 4);
        turn(&mut app, (10, 20), -9);
        assert_eq!((app.run_cursor, app.focus), (0, Focus::Within));
    }

    /// Over another column the wheel first takes the keys there, then moves
    /// down its cards.
    #[test]
    fn on_the_board_it_goes_down_the_column_under_it() {
        let mut app = sized(on_board(), 164, 40);
        let column = app.board.current_column();
        let over = |at: u16| (164 / 5 * at + 5, 10);
        for (at, to) in crate::tui::board::COLUMNS.iter().enumerate() {
            let at = u16::try_from(at).expect("five columns");
            turn(&mut app, over(at), 1);
            assert_eq!(app.board.current_column(), *to, "from {column:?}");
        }
    }

    /// What you're writing keeps the wheel: the page behind stays still.
    #[test]
    fn it_leaves_the_page_alone_while_you_write_on_it() {
        let mut app = on_board();
        press(&mut app, KeyCode::Char('a'));
        let mut app = sized(app, 164, 40);
        let before = (app.board.column, app.board.selected);
        turn(&mut app, (5, 10), 3);
        turn(&mut app, (100, 10), 3);
        assert_eq!(before, (app.board.column, app.board.selected));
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
    }

    /// An ask reached with the wheel waits as one reached with a key does
    /// before a letter answers it.
    #[test]
    fn an_ask_it_reaches_settles_before_a_key_answers_it() {
        let mut app = with_bots();
        app.update(Msg::Asks(vec![
            ask(1, "all", "cargo test", &[]),
            ask(2, "all", "cargo doc", &[]),
        ]));
        app.open_waiting();
        crate::tui::keys::asks::tests::settle(&mut app);
        let first = app.live_card().expect("an ask");
        let mut app = sized(app, 120, 40);
        turn(&mut app, (60, 20), 1);
        assert_eq!(app.live_card(), Some(first), "over its card it's left");
        turn(&mut app, (60, 5), 1);
        assert_ne!(
            app.waiting_selected(),
            Some(crate::tui::waiting::Item::Ask(first))
        );
        assert_eq!(app.live_card(), None);
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());
    }
}
