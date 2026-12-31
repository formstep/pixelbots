//! What the mouse's button does (spec §17.3). A click goes where the arrow
//! keys and `⏎` could: to a place, a view, a line of a list, a card, or
//! a place in what you're writing. Dragging over text selects it
//! (`selection`), so a click counts once you let go. No click answers an ask, runs a command, changes a setting or starts a
//! bot, so a stray one never does anything you'd regret. What's where is
//! what the views noted as they drew it (`spots`).

use super::app::{App, Effect, Focus, Part, Screen};
use super::keys::KeyMode;
use super::places::Place;
use super::selection::Click;
use super::spots::{Listed, Target};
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
                self.press(at);
            }
            MouseEventKind::Drag(MouseButton::Left) => self.select_to(at),
            MouseEventKind::Up(_) => {
                if let Some(click) = self.let_go() {
                    let effects = self.click(click);
                    return self.settled(effects);
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn click(&mut self, Click { at, on }: Click) -> Vec<Effect> {
        self.asks.went_on();
        // A number in Settings is a key to type again.
        self.at_once.drop_typed();
        let mode = self.key_mode();
        // What you're writing or confirming on a page stays before you
        // until a key ends it.
        if matches!(
            mode,
            KeyMode::Entering(_) | KeyMode::AskEdit(_) | KeyMode::Warning | KeyMode::ModelSettings
        ) {
            return Vec::new();
        }
        match on {
            Target::Form(line) => self.click_form(line),
            _ if mode == KeyMode::Form => {}
            Target::Link(card) => return self.open_card(card),
            Target::WrittenFile(file) => return self.open_file(file),
            Target::Run(run) => return self.go_to_run(run),
            Target::Steps(line) => self.open_steps(&line),
            Target::Newest => self.show_newest(),
            Target::Text => self.show_the_text(),
            Target::More(notches) => return self.turn_wheel(Turn { at, notches }),
            Target::Offer(insert) => self.completing.picked = Some(insert),
            Target::Covered => {}
            Target::Place(place) => return self.open_place(&place),
            Target::New(wanted) => return self.open_wanted(wanted),
            Target::View(view) => {
                let place = self.place_lit();
                return self.go_to_view(&place, Some(view), Focus::Navigating);
            }
            Target::Waiting => return self.open_place(&Place::Waiting),
            Target::Composer { text, first } => {
                // An ask or a form over it has the keys.
                let asks = self.screen == Screen::Chat && self.card().is_some();
                let writes = matches!(
                    mode,
                    KeyMode::Typing(_)
                        | KeyMode::Completing(_)
                        | KeyMode::Navigating(_)
                        | KeyMode::Within(_)
                );
                if (writes && !asks) || matches!(mode, KeyMode::SayingNo(_)) {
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
        let was = self.focus();
        self.put_keys(Focus::Within);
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
            Listed::Column(column) => self.board.pick_column(column),
            Listed::Card(card) => return self.click_card(card, was),
            Listed::Document(id) => return self.pick_document(id),
            Listed::ProjectFile(file) => return self.light_file(file),
            Listed::Run(run) => return self.pick_run(run),
            Listed::Event(seq) => self.log.pick(seq),
            Listed::Memory(id) => self.memory.selected = Some(id),
            Listed::Work(item) => return self.click_work(item, was),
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
        if self.focus() != Focus::Typing {
            // Under a page, it's about what's picked there now.
            self.write_here();
            self.put_keys(Focus::Typing);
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
    use crate::tui::keys::asks::tests::{ask, settle, show};
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use crate::tui::knowledge::{KnowledgeCall, KnowledgeMsg, tests::knowledge};
    use crate::tui::panes::Panes;
    use crate::tui::places::View;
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

    /// `shop`'s chat, drawn this big.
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
    fn a_click_goes_to_a_place_and_to_a_view_of_it() {
        let mut app = with_bots();
        type_text(&mut app, "half a thought");
        let mut app = drawn(app, 120, 40);
        click_target(&mut app, Target::Place(Place::Waiting));
        let there = (Screen::Waiting, Focus::Navigating);
        assert_eq!((app.screen, app.focus()), there);
        click_target(&mut app, Target::Place(Place::Factory));
        assert_eq!((app.screen, app.focus()), (Screen::Chat, Focus::Navigating));
        for (view, screen) in [
            (View::Knowledge, Screen::Knowledge),
            (View::Settings, Screen::Settings),
        ] {
            click_target(&mut app, Target::View(view));
            assert_eq!((app.screen, app.focus()), (screen, Focus::Navigating));
        }
        assert_eq!(app.composer.text(), "half a thought");

        click_target(&mut app, Target::Place(Place::Project("shop".into())));
        let on_its_board = (Screen::Project, "shop", Focus::Navigating);
        assert_eq!(
            (app.screen, app.current.as_str(), app.focus()),
            on_its_board
        );
        click_target(&mut app, Target::View(View::Chat));
        assert_eq!((app.screen, app.focus()), (Screen::Chat, Focus::Navigating));
        assert!(app.composer.is_empty(), "that draft is in the factory's");
    }

    /// From 30 rows up a blank one stands over the places and the views: a
    /// click is on what's drawn under it, and on nothing in that row.
    #[test]
    fn a_click_is_on_what_is_drawn_there_under_a_blank_row_too() {
        for (width, height, blank) in [
            (80, 29, false),
            (80, 30, true),
            (120, 29, false),
            (120, 30, true),
            (164, 44, true),
        ] {
            let mut app = in_shop(width, height);
            screen(&app, width, height);
            let none = (0..width).all(|x| app.spots.at(Position::new(x, 0)).is_none());
            assert_eq!(none, blank, "{width}×{height}");
            click_on(&mut app, "about");
            let there = (Screen::About, Focus::Navigating);
            assert_eq!((app.screen, app.focus()), there, "{width}×{height}");
            if app.panes.has_sidebar() {
                click_on(&mut app, "factory");
                assert_eq!(app.place_lit(), Place::Factory, "{width}×{height}");
            }
        }
    }

    /// Where the sidebar is hidden the header counts what waits. There the
    /// keys go into the page: it has no views to be on.
    #[test]
    fn a_click_on_the_count_opens_what_waits() {
        for (width, says, focus) in [
            (80, "3 waiting", Focus::Within),
            (120, "◆  waiting", Focus::Navigating),
        ] {
            let mut app = with_bots();
            app.open("shop");
            let runs = [7, 8, 9].map(|n| run(n, "shop", RunStatus::Interrupted));
            app.update(Msg::Runs(runs.into()));
            let mut app = drawn(app, width, 40);
            click_on(&mut app, says);
            assert_eq!((app.screen, app.focus()), (Screen::Waiting, focus));
            assert!(app.page_on_screen(), "{width}");
            let shown = screen(&app, width, 40);
            assert!(shown.contains("Run #7 stopped"), "{width}:\n{shown}");
        }
    }

    #[test]
    fn a_click_in_a_list_selects_and_a_second_opens() {
        let mut app = with_bots();
        app.show(Screen::Knowledge, Focus::Navigating);
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        let mut app = drawn(app, 164, 40);
        let last = knowledge().last().map(|a| (a.id, a.title.clone()));
        let (id, title) = last.expect("a document");
        assert_eq!(
            click_on(&mut app, &title),
            [Effect::Request(Request::Knowledge(KnowledgeCall::Get(id)))]
        );
        assert_eq!(app.focus(), Focus::Within, "the keys act on it now");

        app.update(Msg::Runs(
            (1..=5)
                .map(|n| run(n, "all", RunStatus::Completed))
                .collect(),
        ));
        click_target(&mut app, Target::Place(Place::Factory));
        click_target(&mut app, Target::View(View::Activity));
        click_target(&mut app, Listed::Factory(factory::Item::Page(Part::Runs)));
        assert_eq!(app.factory.part, Part::Overview, "it's only picked");
        click_target(&mut app, Listed::Factory(factory::Item::Page(Part::Runs)));
        assert_eq!(app.factory.part, Part::Runs);
        click_on(&mut app, "run #3");
        assert_eq!(app.runs[app.run_cursor].number, 3);
        click_target(&mut app, Target::View(View::Activity));
        assert_eq!(app.factory.part, Part::Overview, "the header goes back");
        click_target(&mut app, Listed::Factory(factory::Item::Page(Part::Log)));
        click_target(&mut app, Listed::Factory(factory::Item::Page(Part::Log)));
        assert_eq!(app.factory.part, Part::Log);
    }

    #[test]
    fn a_click_goes_from_a_card_to_one_it_names_and_to_a_run() {
        let mut app = drawn(crate::tui::keys::project::tests::on_board(), 164, 40);
        app.open_card(61);
        click_on(&mut app, "#63 starts");
        assert_eq!(app.card_page(), Some(63));

        // A routine's detail names the run it started.
        let review = factory::Item::Routine("review-on-commit".into());
        let mut app = crate::tui::view::factory::tests::on(&review, (164, 40));
        let effects = click_target(&mut app, Target::Run(149));
        assert_eq!(
            (app.screen, app.factory.part),
            (Screen::Factory, Part::Runs)
        );
        assert!(effects.contains(&Effect::Request(Request::LoadRun(149))));
    }

    /// A click selects an ask; only a key answers it, once it has been
    /// there to be read.
    #[test]
    fn an_ask_clicked_waits_to_be_read_and_answered() {
        let mut app = with_bots();
        let asks = vec![
            ask(1, "all", "cargo test", &[]),
            ask(2, "shop", "cargo doc", &[]),
        ];
        app.update(Msg::Asks(asks));
        app.open_waiting();
        settle(&mut app);
        let mut app = drawn(app, 120, 40);
        assert_eq!(app.waiting_selected(), Some(Item::Ask(1)));
        for _ in 0..3 {
            click_on(&mut app, "developer · shop");
        }
        assert_eq!(app.waiting_selected(), Some(Item::Ask(2)));
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());
        assert!(!app.asks.answering(2));
    }

    #[test]
    fn a_click_writes_on_from_there_but_not_under_an_ask() {
        let mut app = with_bots();
        type_text(&mut app, "check the exports");
        app.put_keys(Focus::Navigating);
        let mut app = drawn(app, 120, 40);
        click_on(&mut app, "the exports");
        assert_eq!(app.focus(), Focus::Typing);
        type_text(&mut app, "all ");
        assert_eq!(app.composer.text(), "check all the exports");

        let mut app = with_bots();
        app.open("shop");
        show(&mut app, vec![ask(1, "shop", "cargo test", &[])]);
        let mut app = drawn(app, 120, 40);
        app.put_keys(Focus::Navigating);
        click_on(&mut app, "Answer developer's request");
        assert_eq!(app.focus(), Focus::Navigating);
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
        assert!(app.mouse(at(DOWN, 34, y)).is_empty());
        assert!(app.mouse(at(DRAG, 31, y + 1)).is_empty());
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

    /// Whatever comes between the press and the button up, and moves it.
    #[test]
    fn a_click_goes_to_what_was_pressed() {
        use crate::tui::board::BoardMsg;
        use crate::tui::board::tests::{card, shop_board};
        let mut app = drawn(crate::tui::keys::project::tests::on_board(), 120, 40);
        let row = Some(Target::from(Listed::Card(65)));
        // In the board's first column, right of the sidebar.
        let x = 35;
        let y = (0..40).find(|y| app.spots.at(Position::new(x, *y)) == row);
        let y = y.expect("#65 on the page");
        app.mouse(at(DOWN, x, y));
        let mut board = shop_board();
        let new = card(70, forge_proto::CardColumn::Backlog, "Another");
        board.cards.insert(0, new);
        app.update(Msg::Board(BoardMsg::Loaded(board)));
        screen(&app, 120, 40);
        assert_ne!(app.spots.at(Position::new(x, y)), row, "another is there");
        app.mouse(at(UP, x, y));
        assert_eq!(app.card_at(), Some(65));
    }

    /// The line you click stays under the pointer, whatever is said of the
    /// one selected before. One near the page's foot goes up as far as shows
    /// what's said of it.
    #[test]
    fn a_setting_clicked_is_selected_where_it_is_and_not_changed() {
        use crate::tui::settings::lines::Part;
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
            let now = row(&app, &line).expect("it's on screen");
            // What was said of a line in the part over it goes, and what's
            // said of it may need the rows.
            let may_rise = line.part() != Part::Mac && now < y;
            assert!(now == y || may_rise, "{line:?} moved: {now}");
        }
        assert_eq!(app.display(), kept);
    }

    #[test]
    fn a_click_on_nothing_does_nothing() {
        use crate::tui::messages::tests::opened;
        let mut app = opened(100, (120, 40));
        let before = (app.current.clone(), app.focus(), app.screen);
        let right = MouseEventKind::Down(MouseButton::Right);
        for (kind, column, row) in [(DOWN, 60, 4), (UP, 60, 4), (right, 5, 6)] {
            assert!(app.mouse(at(kind, column, row)).is_empty());
        }
        assert_eq!(before, (app.current.clone(), app.focus(), app.screen));
        assert!(app.composer.is_empty());
    }
}
