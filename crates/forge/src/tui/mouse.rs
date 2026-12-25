//! What the mouse's button does (spec §17.3). A click goes where the arrow
//! keys and `⏎` could: to a tab, a chat, a line of a list, a card, or
//! a place in what you're writing. Dragging the sidebar's edge resizes it;
//! dragging over text selects it (`selection`), so a click counts once you
//! let go. No click answers an ask, runs a command, changes a setting or starts a
//! bot, so a stray one never does anything you'd regret. What's where is
//! what the views noted as they drew it (`spots`).

use super::app::{App, Effect, Focus, Part, Screen};
use super::keys::KeyMode;
use super::panes::{SIDEBAR_MAX, SIDEBAR_MIN};
use super::selection::Click;
use super::spots::{Listed, Target};
use super::tabs::Tab;
use super::view;
use super::wheel::Turn;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

impl App {
    pub fn mouse(&mut self, mouse: MouseEvent) -> Vec<Effect> {
        let at = Position::new(mouse.column, mouse.row);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.selection = None;
                self.panes.dragging = self.spots.at(at) == Some(Target::Edge);
                if !self.panes.dragging {
                    self.press(at);
                }
            }
            MouseEventKind::Drag(MouseButton::Left) if self.panes.dragging => {
                // The edge follows the pointer; what the terminal has
                // room for is decided when it's drawn.
                self.panes.wanted = Some(at.x.clamp(SIDEBAR_MIN, SIDEBAR_MAX));
            }
            MouseEventKind::Drag(MouseButton::Left) => self.select_to(at),
            MouseEventKind::Up(_) => {
                self.panes.dragging = false;
                if let Some(click) = self.let_go() {
                    return self.click(click);
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn click(&mut self, Click { at, on }: Click) -> Vec<Effect> {
        let mode = self.key_mode();
        // What you're writing or confirming on a page stays before you
        // until a key ends it.
        if matches!(
            mode,
            KeyMode::Entering(_) | KeyMode::AskEdit(_) | KeyMode::Warning
        ) {
            return Vec::new();
        }
        match on {
            Target::Form(line) => self.click_form(line),
            _ if mode == KeyMode::Form => {}
            Target::Link(card) => return self.open_card(card),
            Target::Run(run) => return self.go_to_run(run),
            Target::Board(project) => return self.go_to_board(&project),
            Target::Steps(line) => self.open_steps(&line),
            Target::Newest => self.show_newest(),
            Target::Text => self.show_the_text(),
            Target::About => self.switch_about(),
            Target::More(notches) => return self.wheel(Turn { at, notches }),
            Target::Offer(insert) => self.completing.picked = Some(insert),
            Target::Chat(name) if self.sidebar_rows().contains(&name) => {
                return self.go_to_chat(&name, Focus::Typing);
            }
            // A chat may go between the press and the button up.
            Target::Edge | Target::Covered | Target::Chat(_) => {}
            // An open card is over the board you clicked.
            Target::Tab(Tab::Board) if self.screen == Screen::Board && self.close_card() => {}
            // Its name leads back to its list from the pages that opens.
            Target::Tab(Tab::Factory) if self.screen == Screen::Factory => {
                self.focus = Focus::Navigating;
                return self.back_to_overview();
            }
            Target::Tab(Tab::Projects) if self.tab() == Tab::Projects => {
                return self.all_projects(Focus::Typing);
            }
            Target::Tab(tab @ (Tab::Lead | Tab::Projects)) => {
                return self.go_to_tab(tab, Focus::Typing);
            }
            Target::Tab(tab) => return self.go_to_tab(tab, Focus::Navigating),
            Target::Waiting => return self.go_to_waiting(),
            Target::Composer { text, first } => {
                // An ask or a form over it has the keys.
                if matches!(
                    mode,
                    KeyMode::Typing(_)
                        | KeyMode::Completing(_)
                        | KeyMode::Navigating(_)
                        | KeyMode::Within(_)
                ) {
                    self.write_at(at, text, first);
                }
            }
            Target::Listed(listed) => return self.click_listed(listed, at.y),
        }
        Vec::new()
    }

    /// Select what you clicked, on row `y`, in a screen's list: the keys
    /// then act on it.
    fn click_listed(&mut self, listed: Listed, y: u16) -> Vec<Effect> {
        let was = std::mem::replace(&mut self.focus, Focus::Within);
        match listed {
            Listed::Part(Part::Overview) => return self.back_to_overview(),
            Listed::Part(part) => return self.show_part(part),
            Listed::Factory(item) => {
                // Clicked again, it opens, as `⏎` opens it.
                if was == Focus::Within && self.factory_item().as_ref() == Some(&item) {
                    return self.open_factory_item();
                }
                return self.pick_item_of_factory(item);
            }
            Listed::Item(item) => self.pick_item(item),
            Listed::Column(column) => self.board.step_in(column, 0),
            Listed::Card(card) => {
                let selected = self.board.current().map(|c| c.number);
                // Clicked again, it opens, as `⏎` opens it.
                if was == Focus::Within && selected == Some(card) {
                    return self.open_current_card();
                }
                self.board.pick(card);
            }
            Listed::File(file) => return self.pick_file(file),
            Listed::Run(run) => return self.pick_run(run),
            Listed::Event(seq) => self.log.pick(seq),
            Listed::Memory(id) => self.memory.selected = Some(id),
            Listed::Overview(lit) => return self.click_overview(&lit, was),
            Listed::Setting(line) => {
                self.settings.read = Some(view::settings_top_for(self, &line, y));
                self.settings.selected = line;
            }
        }
        Vec::new()
    }

    /// Write on from where you clicked, in the composer whose text stands
    /// at `text`, from its row `first` on.
    fn write_at(&mut self, at: Position, text: Rect, first: usize) {
        if self.focus != Focus::Typing {
            // Under a page, it's about what's picked there now.
            self.write_here();
            self.focus = Focus::Typing;
        }
        // A blank row over your text or under it is the row it's beside.
        let down = at.y.saturating_sub(text.y);
        let row = first + usize::from(down.min(text.height.saturating_sub(1)));
        let column = usize::from(at.x.saturating_sub(text.x));
        let width = view::composer_width(self);
        self.composer.go_to(width, row, column);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Msg, Request};
    use crate::tui::factory;
    use crate::tui::files::{FilesCall, FilesMsg, tests::knowledge};
    use crate::tui::keys::asks::tests::{ask, settle, show};
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use crate::tui::panes::Panes;
    use crate::tui::view::tests::screen;
    use crate::tui::waiting::Item;
    use forge_proto::RunStatus;
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};

    pub(crate) fn at(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    /// `app` with the button pressed and let go at `at`.
    pub(crate) fn click(app: &mut App, at: Position) -> Vec<Effect> {
        let button = |kind| self::at(kind, at.x, at.y);
        assert!(app.mouse(button(DOWN)).is_empty(), "it may be a drag");
        app.mouse(button(UP))
    }

    /// `app` drawn in a terminal this big.
    fn drawn(mut app: App, width: u16, height: u16) -> App {
        app.update(Msg::Resized { width, height });
        screen(&app, width, height);
        app
    }

    /// `shop`'s chat, which has the sidebar beside it, drawn this big.
    fn in_shop(width: u16, height: u16) -> App {
        let mut app = with_bots();
        app.open("shop");
        drawn(app, width, height)
    }

    /// Clicks the first cell of `spot`.
    fn click_target(app: &mut App, spot: impl Into<Target>) -> Vec<Effect> {
        let Panes { width, height, .. } = app.panes;
        screen(app, width, height);
        let spot = Some(spot.into());
        let mut cells = (0..height).flat_map(|y| (0..width).map(move |x| Position::new(x, y)));
        let found = cells.find(|at| app.spots.at(*at) == spot);
        click(app, found.unwrap_or_else(|| panic!("no {spot:?}")))
    }

    /// Clicks the last place `text` is drawn at.
    pub fn click_on(app: &mut App, text: &str) -> Vec<Effect> {
        let Panes { width, height, .. } = app.panes;
        let shot = screen(app, width, height);
        let found = shot.lines().enumerate().filter_map(|(y, row)| {
            let before = &row[..row.rfind(text)?];
            Some((before.chars().count(), y))
        });
        let (x, y) = found
            .last()
            .unwrap_or_else(|| panic!("no {text} in\n{shot}"));
        let column = |n: usize| u16::try_from(n).expect("on the screen");
        click(app, Position::new(column(x), column(y)))
    }

    const DOWN: MouseEventKind = MouseEventKind::Down(MouseButton::Left);
    const DRAG: MouseEventKind = MouseEventKind::Drag(MouseButton::Left);
    const UP: MouseEventKind = MouseEventKind::Up(MouseButton::Left);

    #[test]
    fn dragging_the_divider_resizes_the_sidebar_between_its_ends() {
        let mut app = in_shop(120, 40);
        assert_eq!(app.panes.sidebar(), 30);
        app.mouse(at(DOWN, 30, 10));
        assert!(app.panes.dragging);
        app.mouse(at(DRAG, 38, 12));
        assert_eq!(app.panes.sidebar(), 38, "it follows the pointer");
        app.mouse(at(DRAG, 2, 12));
        assert_eq!(app.panes.sidebar(), SIDEBAR_MIN, "no narrower");
        app.mouse(at(DRAG, 119, 12));
        assert_eq!(app.panes.sidebar(), SIDEBAR_MAX, "no wider");
        app.mouse(at(DRAG, 36, 12));
        app.mouse(at(UP, 36, 12));
        assert!(!app.panes.dragging);
        app.mouse(at(DRAG, 20, 12));
        assert_eq!(app.panes.sidebar(), 36, "let go, it stays");

        app.update(Msg::Resized {
            width: 70,
            height: 24,
        });
        assert_eq!(app.panes.sidebar(), 25, "a narrow terminal gets less");
        app.update(Msg::Resized {
            width: 60,
            height: 24,
        });
        assert_eq!(app.panes.sidebar(), 0);
        app.update(Msg::Resized {
            width: 120,
            height: 40,
        });
        assert_eq!(app.panes.sidebar(), 36, "and the width is remembered");
    }

    #[test]
    fn only_the_divider_starts_a_drag() {
        let mut app = in_shop(120, 40);
        for (column, row) in [(10, 10), (60, 10), (30, 0), (30, 39), (33, 10)] {
            app.mouse(at(DOWN, column, row));
            assert!(!app.panes.dragging, "{column},{row}");
            app.mouse(at(DRAG, 40, 10));
            assert_eq!(app.panes.sidebar(), 30, "{column},{row}");
        }
        app.mouse(at(DOWN, 31, 10));
        assert!(app.panes.dragging, "a column beside it is near enough");
        app.mouse(at(UP, 31, 10));

        app.show(Screen::Board, Focus::Within);
        let mut app = drawn(app, 120, 40);
        app.mouse(at(DOWN, 30, 10));
        app.mouse(at(DRAG, 40, 10));
        assert_eq!(app.panes.sidebar(), 30, "the board has no divider");

        let mut narrow = in_shop(60, 20);
        narrow.mouse(at(DOWN, 0, 10));
        assert!(!narrow.panes.dragging, "nor a terminal with no sidebar");
    }

    #[test]
    fn a_click_goes_to_a_screen_a_chat_and_back_to_writing() {
        let mut app = with_bots();
        type_text(&mut app, "half a thought");
        let mut app = drawn(app, 120, 40);
        click_target(&mut app, Target::Tab(Tab::Board));
        assert_eq!((app.screen, app.focus), (Screen::Board, Focus::Navigating));
        click_target(&mut app, Target::Tab(Tab::Lead));
        assert_eq!((app.screen, app.focus), (Screen::Chat, Focus::Typing));
        assert_eq!(app.composer.text(), "half a thought");

        click_target(&mut app, Target::Tab(Tab::Projects));
        assert_eq!((app.screen, app.current.as_str()), (Screen::Chat, "shop"));
        let effects = click_on(&mut app, "developer");
        assert_eq!(app.current, "@developer");
        assert_eq!(
            effects,
            [Effect::Request(Request::LoadHistory("@developer".into()))]
        );
    }

    /// The header's count opens the lead's tab: with what waits, or where
    /// nothing does on what's said there.
    #[test]
    fn a_click_on_the_count_opens_the_leads_tab() {
        let mut app = with_bots();
        app.open("shop");
        app.update(Msg::Runs(vec![run(7, "shop", RunStatus::Interrupted)]));
        let mut app = drawn(app, 120, 40);
        click_on(&mut app, "1 waiting");
        assert_eq!((app.screen, app.tab()), (Screen::Waiting, Tab::Lead));
        press(&mut app, KeyCode::Esc);
        assert_eq!((app.screen, app.current.as_str()), (Screen::Chat, "all"));

        app.open("shop");
        app.update(Msg::Runs(Vec::new()));
        click_on(&mut app, "0 waiting");
        assert_eq!((app.screen, app.tab()), (Screen::Chat, Tab::Lead));
    }

    #[test]
    fn a_click_in_a_list_selects_and_a_second_opens_a_card() {
        let mut app = with_bots();
        app.show(Screen::Files, Focus::Navigating);
        app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        let mut app = drawn(app, 164, 40);
        let last = knowledge().last().map(|a| (a.id, a.title.clone()));
        let (id, title) = last.expect("a file");
        assert_eq!(
            click_on(&mut app, &title),
            [Effect::Request(Request::Files(FilesCall::Get(id)))]
        );
        assert_eq!(app.focus, Focus::Within, "the keys act on it now");

        app.update(Msg::Runs(
            (1..=5)
                .map(|n| run(n, "all", RunStatus::Completed))
                .collect(),
        ));
        click_target(&mut app, Target::Tab(Tab::Factory));
        click_target(&mut app, Listed::Factory(factory::Item::Page(Part::Runs)));
        assert_eq!(app.factory.part, Part::Overview, "it's only picked");
        click_target(&mut app, Listed::Factory(factory::Item::Page(Part::Runs)));
        assert_eq!(app.factory.part, Part::Runs);
        click_on(&mut app, "run #3");
        assert_eq!(app.runs[app.run_cursor].number, 3);
        click_target(&mut app, Target::Tab(Tab::Factory));
        assert_eq!(app.factory.part, Part::Overview, "the header goes back");
        click_target(&mut app, Listed::Factory(factory::Item::Page(Part::Log)));
        click_target(&mut app, Listed::Factory(factory::Item::Page(Part::Log)));
        assert_eq!(app.factory.part, Part::Log);

        let mut app = drawn(crate::tui::keys::board::tests::on_board(), 164, 40);
        let cards = app.board.info.as_ref().expect("a board").cards.clone();
        let here = app.board.current().map(|c| c.number);
        let other = cards.iter().map(|c| c.number).find(|n| Some(*n) != here);
        let card = other.expect("another card");
        assert!(click_target(&mut app, Listed::Card(card)).is_empty());
        assert_eq!(app.board.current().map(|c| c.number), Some(card));
        assert_eq!(app.board.open, None);
        click_target(&mut app, Listed::Card(card));
        assert_eq!(app.board.open, Some(card));
    }

    /// What the card under the keys is about is a click away: the cards it
    /// names, its run, and the board again from an open card.
    #[test]
    fn a_click_goes_from_a_card_to_what_it_names_and_back_to_the_board() {
        let mut app = drawn(crate::tui::keys::board::tests::on_board(), 164, 40);
        click_target(&mut app, Listed::Card(61));
        click_on(&mut app, "#63 starts when");
        assert_eq!(app.board.open, Some(63));
        assert!(click_on(&mut app, "board  files").is_empty());
        assert_eq!(app.board.open, None);
        let at = app.board.current().map(|c| c.number);
        assert_eq!((at, app.focus), (Some(63), Focus::Within));
        click_target(&mut app, Listed::Card(61));
        click_target(&mut app, Listed::Card(61));
        assert_eq!(app.board.open, Some(61), "the one it has picked");

        app.close_card();
        // Another bot's run is said under the columns.
        let mut board = app.board.info.clone().expect("a board");
        for run in board.cards.iter_mut().filter_map(|card| card.run.as_mut()) {
            run.bot = "qa".into();
        }
        app.update(Msg::Board(crate::tui::board::BoardMsg::Loaded(board)));
        app.update(Msg::Runs(vec![run(152, "all", RunStatus::Running)]));
        let effects = click_target(&mut app, Target::Run(152));
        assert_eq!(
            (app.screen, app.factory.part),
            (Screen::Factory, Part::Runs)
        );
        let loads = [Request::LoadRuns, Request::LoadRun(152)].map(Effect::Request);
        assert_eq!(effects, loads);
    }

    #[test]
    fn a_click_on_another_projects_name_shows_its_board() {
        use crate::tui::projects::tests::{listed, project, shop};
        let mut app = crate::tui::keys::board::tests::on_board();
        let web = forge_proto::ProjectInfo {
            open: 3,
            ..project("web", &[])
        };
        app.update(listed(vec![shop(&[]), web]));
        app.focus = Focus::Navigating;
        let mut app = drawn(app, 164, 40);
        assert!(!click_on(&mut app, "web 3").is_empty(), "it loads");
        assert_eq!((app.picked(), app.current.as_str()), ("web", "web"));
        assert_eq!((app.screen, app.focus), (Screen::Board, Focus::Within));
        click_on(&mut app, "all 3");
        assert_eq!(app.board.picked, "all");
        assert_eq!((app.picked(), app.current.as_str()), ("web", "web"));
    }

    /// A click selects an ask; only a key answers it, once it has been
    /// there to be read.
    #[test]
    fn an_ask_clicked_waits_to_be_read_and_answered() {
        let mut app = with_bots();
        let asks = vec![
            ask(1, "all", "cargo test", &[]),
            ask(2, "all", "cargo doc", &[]),
        ];
        app.update(Msg::Asks(asks));
        app.open_waiting();
        settle(&mut app);
        let mut app = drawn(app, 120, 40);
        assert_eq!(app.waiting_selected(), Some(Item::Ask(1)));
        for _ in 0..3 {
            click_on(&mut app, "cargo doc");
        }
        assert_eq!(app.waiting_selected(), Some(Item::Ask(2)));
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());
        assert!(!app.asks.answering(2));
    }

    #[test]
    fn a_click_writes_on_from_there_but_not_under_an_ask() {
        let mut app = with_bots();
        type_text(&mut app, "check the exports");
        app.focus = Focus::Navigating;
        let mut app = drawn(app, 120, 40);
        click_on(&mut app, "the exports");
        assert_eq!(app.focus, Focus::Typing);
        type_text(&mut app, "all ");
        assert_eq!(app.composer.text(), "check all the exports");

        let mut app = with_bots();
        show(&mut app, vec![ask(1, "all", "cargo test", &[])]);
        let mut app = drawn(app, 120, 40);
        app.focus = Focus::Navigating;
        click_on(&mut app, "Answer developer's request");
        assert_eq!(app.focus, Focus::Navigating);
    }

    /// Dragged over, text is copied once, from the chat alone, and what's
    /// said meanwhile doesn't move it.
    #[test]
    fn text_dragged_over_is_copied_and_the_chat_stays_still() {
        use crate::tui::app::tests::{message, posted};
        use crate::tui::messages::{Place, tests::opened};
        let mut app = opened(60, (120, 40));
        let shot = screen(&app, 120, 40);
        let row = |shot: &str, text: &str| shot.lines().position(|l| l.contains(text));
        let words = "message 56";
        let y = u16::try_from(row(&shot, words).expect("on screen")).expect("a row");
        assert!(app.mouse(at(DOWN, 4, y)).is_empty());
        assert!(app.mouse(at(DRAG, 1, y + 1)).is_empty());
        assert!(app.mouse(at(DRAG, 119, y)).is_empty());
        for id in 100..110 {
            app.update(posted(id, &message(id, "all", "qa", "bot", "one more")));
        }
        let shot = screen(&app, 120, 40);
        assert_eq!(row(&shot, words), Some(usize::from(y)), "{shot}");
        assert_eq!(app.copied(), None);
        assert!(app.mouse(at(UP, 119, y)).is_empty());

        let drawn =
            crate::tui::view::tests::buffer(&app, &crate::tui::theme::Theme::color(), 120, 40);
        let copied = app.selected_text(&drawn).expect("the text");
        assert!(
            copied.ends_with(words) && !copied.contains('#'),
            "{copied:?}"
        );
        assert_eq!(app.selected_text(&drawn), None, "once");
        assert!(screen(&app, 120, 40).contains("copied 1 line"));
        assert_eq!(app.place, Place::Newest);
        app.key(KeyCode::Esc.into());
        assert_eq!((app.copied(), app.chat_place()), (None, &Place::Newest));
    }

    /// Dragged out and back, it was a click after all: the chat goes on
    /// with what comes.
    #[test]
    fn the_chat_follows_again_after_a_drag_that_came_back() {
        use crate::tui::messages::{Place, tests::opened};
        let mut app = opened(60, (120, 40));
        screen(&app, 120, 40);
        app.mouse(at(DOWN, 60, 10));
        app.mouse(at(DRAG, 70, 10));
        assert!(app.chat_is_held());
        app.mouse(at(DRAG, 60, 10));
        app.mouse(at(UP, 60, 10));
        assert_eq!(
            (app.chat_is_held(), app.chat_place()),
            (false, &Place::Newest)
        );
    }

    #[test]
    fn nothing_dragged_over_is_not_said_to_be_copied() {
        let mut app = in_shop(120, 40);
        app.mouse(at(DOWN, 60, 20));
        app.mouse(at(DRAG, 90, 22));
        app.mouse(at(UP, 90, 22));
        let theme = crate::tui::theme::Theme::color();
        let drawn = crate::tui::view::tests::buffer(&app, &theme, 120, 40);
        assert_eq!((app.selected_text(&drawn), app.copied()), (None, None));
    }

    #[test]
    fn a_press_on_the_divider_ends_a_selection_too() {
        let mut app = in_shop(120, 40);
        app.mouse(at(DOWN, 34, 2));
        app.mouse(at(DRAG, 60, 2));
        app.mouse(at(UP, 60, 2));
        assert!(app.selection.is_some());
        app.mouse(at(DOWN, 30, 10));
        assert!(app.panes.dragging && app.selection.is_none());
    }

    /// Whatever comes between the press and the button up, and moves it.
    #[test]
    fn a_click_goes_to_what_was_pressed() {
        let mut app = in_shop(120, 40);
        let bot = Some(Target::Chat("@developer".into()));
        let y = (0..40).find(|y| app.spots.at(Position::new(5, *y)) == bot);
        let y = y.expect("developer in the sidebar");
        app.mouse(at(DOWN, 5, y));
        let new = forge_proto::BotInfo {
            id: "designer".into(),
            ..app.bots[1].clone()
        };
        app.bots.insert(1, new);
        app.projects.list[0].bots.push("designer".into());
        screen(&app, 120, 40);
        assert_ne!(app.spots.at(Position::new(5, y)), bot, "another is there");
        app.mouse(at(UP, 5, y));
        assert_eq!(app.current, "@developer");
    }

    /// The line you click stays under the pointer, whatever is said of the
    /// one selected before.
    #[test]
    fn a_setting_clicked_is_selected_where_it_is_and_not_changed() {
        let app = crate::tui::settings::lines::tests::on_factory();
        let mut app = drawn(app, 80, 24);
        let kept = app.display();
        let row = |app: &App, line: &crate::tui::settings::lines::Line| {
            screen(app, 80, 24);
            let listed = Some(Listed::Setting(line.clone()).into());
            (0..24).find(|y| app.spots.at(Position::new(5, *y)) == listed)
        };
        let seen: Vec<_> = app
            .settings_lines()
            .into_iter()
            .filter_map(|line| Some((row(&app, &line)?, line)))
            .collect();
        assert!(seen.len() > 2, "{seen:?}");
        for (y, line) in seen {
            if row(&app, &line) != Some(y) {
                continue;
            }
            click(&mut app, Position::new(5, y));
            assert_eq!(app.settings_line(), line);
            assert_eq!(row(&app, &line), Some(y), "{line:?} moved");
        }
        assert_eq!(app.display(), kept);
    }

    #[test]
    fn a_click_on_nothing_does_nothing() {
        use crate::tui::messages::tests::opened;
        let mut app = opened(100, (120, 40));
        let before = (app.current.clone(), app.focus, app.screen);
        let right = MouseEventKind::Down(MouseButton::Right);
        for (kind, column, row) in [(DOWN, 60, 4), (UP, 60, 4), (right, 5, 6)] {
            assert!(app.mouse(at(kind, column, row)).is_empty());
        }
        assert_eq!(before, (app.current.clone(), app.focus, app.screen));
        assert!(app.composer.is_empty());
    }
}
