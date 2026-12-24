//! The wheel (spec §17.3): it scrolls the text the pointer is on, and
//! moves through the list it's on as `↑`/`↓` do, on every screen. It never
//! leaves a list and never changes what the keys act for, so turning it
//! can't make a letter you type an answer.

use super::app::{App, Effect, Part, Screen};
use super::keys::KeyMode;
use super::spots::{List, Pane};
use super::view::{self, SettingsWalk};
use ratatui::crossterm::event::{MouseEvent, MouseEventKind};
use ratatui::layout::Position;

/// Rows of text one notch scrolls.
const NOTCH: isize = 3;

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
        if pane == Some(Pane::Sidebar) {
            // The chat that's open stays open.
            let top = self.spots.last_top(List::Sidebar);
            self.sidebar_from = Some(top.saturating_add_signed(by * NOTCH));
            return Vec::new();
        }
        match self.screen {
            _ if pane == Some(Pane::Completions) => self.pick_completion(by),
            Screen::Chat => return self.scroll_chat(by * NOTCH),
            Screen::Board if self.board.open.is_some() => self.scroll_card(by * NOTCH),
            Screen::Board => match pane {
                Some(Pane::Column(column)) => self.board.step_in(column, by),
                _ => self.board.step_card(by),
            },
            Screen::Factory => return self.wheel_factory(by, pane),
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

    fn wheel_factory(&mut self, by: isize, pane: Option<Pane>) -> Vec<Effect> {
        match self.factory.part {
            // What's picked, which its keys act on, stays while you read it.
            part if part.is_list() && pane == Some(Pane::Text) => {
                self.read_picked(|reading| reading.moved(by * NOTCH));
            }
            Part::Overview | Part::Bots | Part::Routines | Part::Connections => {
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
    use forge_proto::{BotInfo, BotStatus, RunStatus};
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

    /// Over the sidebar it's the channels and the bots that move, and the
    /// chat stays: the one that's open, and where you read in it. A click on
    /// a count of those out of view goes on to them, and opening one goes
    /// back to following it.
    #[test]
    fn over_the_sidebar_it_brings_more_bots_and_leaves_the_chat() {
        use crate::tui::mouse::tests::click_on;
        let mut app = opened(100, (120, 24));
        let bots = (1..=40).map(|n| BotInfo {
            id: format!("bot-{n}"),
            name: format!("bot-{n}"),
            description: String::new(),
            status: BotStatus::Idle,
            run: None,
            notes: 0,
        });
        app.update(Msg::Bots(bots.collect()));
        let here = (app.current.clone(), app.place.clone());
        let mut app = sized(app, 120, 24);
        assert!(turn(&mut app, (5, 10), 4).is_empty());
        let shown = screen(&app, 120, 24);
        assert!(shown.contains("↑ 9 more"), "{shown}");
        // The chat's title beside it says `# all` too.
        let mut listed = shown.lines().filter_map(|row| row.split('│').next());
        assert!(listed.all(|row| !row.contains("# all")), "{shown}");
        click_on(&mut app, "↓ ");
        let on = screen(&app, 120, 24);
        assert!(!on.contains("↑ 9 more") && on.contains("↑ "), "{on}");
        turn(&mut app, (5, 10), 90);
        let shown = screen(&app, 120, 24);
        assert!(shown.contains("bot-40") && !shown.contains('↓'), "{shown}");
        turn(&mut app, (5, 10), -1);
        assert!(screen(&app, 120, 24).contains("↓ "), "back from the end");
        assert_eq!((app.current.clone(), app.place.clone()), here);

        app.open("all");
        assert!(screen(&app, 120, 24).contains("# all"));
        // So does going to one with the keys.
        turn(&mut app, (5, 10), 90);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.current, "@bot-1");
        assert!(screen(&app, 120, 24).contains("bot-1 "));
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
        // A click on the row that counts what's out of view turns it too.
        crate::tui::mouse::tests::click_on(&mut app, "more lines · pgdn");
        let down = app.files.scroll;
        assert!(down > 20, "about a page: {down}");
        crate::tui::mouse::tests::click_on(&mut app, "lines above · pgup");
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
        app.open_part(Part::Runs);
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

    /// In an open card its text moves, and a click on the row that counts
    /// the lines below does too, to its end.
    #[test]
    fn in_an_open_card_it_reads_on_and_so_does_a_click_on_whats_below() {
        let mut app = on_board();
        press(&mut app, KeyCode::Enter);
        let open = app.board.open.expect("the card");
        let board = app.board.info.as_mut().expect("the board");
        let card = board.cards.iter_mut().find(|c| c.number == open);
        card.expect("it").description = "a line\n\n".repeat(60);
        let mut app = sized(app, 80, 24);
        turn(&mut app, (20, 12), 1);
        assert_eq!(app.board.scroll, 3);
        crate::tui::mouse::tests::click_on(&mut app, "more lines · ↓");
        let down = app.board.scroll;
        assert!(down > 9, "about a page: {down}");
        assert_eq!(app.board.open, Some(open), "the card stays open");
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

    /// Over another column the wheel first takes the keys there, then moves
    /// down its cards.
    #[test]
    fn on_the_board_it_goes_down_the_column_under_it() {
        let mut app = sized(on_board(), 164, 40);
        let over = |at: u16| (164 / 5 * at + 5, 10);
        for at in 0..5 {
            turn(&mut app, over(at), 1);
            assert_eq!(app.board.column, usize::from(at));
        }
    }

    /// What you're writing keeps the wheel: the page behind stays still.
    #[test]
    fn it_leaves_the_page_alone_while_you_write_on_it() {
        let mut app = on_board();
        press(&mut app, KeyCode::Char('c'));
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

        // A click picks the one it's on, in either column, and runs none.
        let mut app = sized(app, 164, 44);
        for name in ["/quit", "/board", "/help"] {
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
        turn(&mut app, (10, 6), 1);
        assert_eq!(picked(&app), 1);
        assert_ne!(app.board.current().map(|card| card.number), card);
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
        turn(&mut app, (60, 3), 1);
        assert_ne!(
            app.waiting_selected(),
            Some(crate::tui::waiting::Item::Ask(first))
        );
        assert_eq!(app.live_card(), None);
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());
    }
}
