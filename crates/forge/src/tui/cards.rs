//! Cards named in chat (spec §6.2): `#62` in a message is the card with
//! that number. Here is what counts as naming one, what `#` completes to
//! while you write (cards and projects), and how what's named is opened.
//! Everything is read from the board the TUI already has;
//! nothing here calls forged for a card it wasn't asked to open.

use super::app::{App, Effect, Focus, Screen};
use super::board::Listed;
use super::completion::{Item, Kind, What};
use forge::cards::{before_a_run_number, card_spans};
use forge::text::clean;
use std::ops::Range;

/// Each `#<number>` in `text` that names a card, with where it is: the
/// rule forged reads a message's cards by, so a link is drawn where a bot
/// is given the card.
pub fn named(text: &str) -> Vec<(Range<usize>, u64)> {
    card_spans(text)
}

/// What a `#` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    Card(u64),
    Project(String),
}

impl Named {
    /// What Enter does with it, as the footer says it.
    pub fn opens(&self) -> &'static str {
        match self {
            Self::Card(_) => "open the card",
            Self::Project(_) => "open the project",
        }
    }
}

impl App {
    /// Whether a board you can look at has card `number`.
    fn known(&self, number: u64) -> bool {
        self.board.project_of(number).is_some()
    }

    /// Where `text` names a card there is, which a click opens.
    pub fn links(&self, text: &str) -> Vec<Range<usize>> {
        let known = |(at, number)| self.known(number).then_some(at);
        named(text).into_iter().filter_map(known).collect()
    }

    /// What `text` names and nothing else, if it's there: what Enter opens
    /// instead of sending.
    pub fn named_alone(&self, text: &str) -> Option<Named> {
        let text = text.trim();
        if let [(range, number)] = named(text).as_slice()
            && range.len() == text.len()
        {
            return self.known(*number).then_some(Named::Card(*number));
        }
        let project = self.projects.named(text.strip_prefix('#')?)?;
        Some(Named::Project(project.name.clone()))
    }

    /// Show what was named alone: a card, or a project as the page of all of
    /// them opens it.
    pub(super) fn open_named(&mut self, named: &Named) -> Vec<Effect> {
        match named {
            Named::Card(number) => self.open_card(*number),
            Named::Project(name) => self.go_to_project(name),
        }
    }

    /// Show card `number`. One that isn't found may be on a board that isn't
    /// here yet: that there's none is said only once they all are.
    pub fn open_card(&mut self, number: u64) -> Vec<Effect> {
        let Some(project) = self.board.project_of(number).map(String::from) else {
            let why = match &self.board.listed {
                Listed::Here => format!("there's no card #{number}"),
                Listed::Loading => "the boards are still loading; try again in a moment".into(),
                Listed::Failed(why) => {
                    format!("can't open #{number}: the boards didn't load: {why}")
                }
            };
            // Only a chat has a place for it. That may have
            // been left scrolled up, and the line is its last.
            let effects = if self.screen == Screen::Chat {
                Vec::new()
            } else {
                let effects = self.show(Screen::Chat, Focus::Navigating);
                self.show_newest();
                effects
            };
            self.note(&why);
            return effects;
        };
        self.show_card(&project, number)
    }

    /// What the `#` word at the end of `text` could be: a project by the
    /// start of its name, a card by the start of its number or a word of its
    /// title, the newest card first.
    pub(super) fn references_for(&self, text: &str) -> Option<(What, String, Vec<Item>)> {
        let word = text.rsplit(char::is_whitespace).next()?;
        let typed = word.strip_prefix('#')?;
        if !typed
            .chars()
            .all(|c| c.is_alphanumeric() || "-_".contains(c))
        {
            return None;
        }
        let from = text.len() - word.len();
        // A run's number is being written, not a card's.
        if before_a_run_number(&text[..from]) {
            return None;
        }
        let wanted = typed.to_lowercase();
        let item = |name: String, about: String| Item {
            from,
            insert: format!("#{name} "),
            label: format!("#{name}"),
            about,
            kind: Kind::Word,
        };
        let digits = !wanted.is_empty() && wanted.chars().all(|c| c.is_ascii_digit());
        let named = |name: &String| !digits && name.to_lowercase().starts_with(&wanted);
        let projects = self.projects.list.iter().map(|project| &project.name);
        let projects = projects
            .filter(|name| named(name))
            .map(|name| item(name.clone(), "project".into()));
        let mut cards: Vec<_> = self.board.info.iter().flat_map(|b| &b.cards).collect();
        cards.sort_by_key(|c| std::cmp::Reverse(c.number));
        let cards = cards
            .into_iter()
            .filter(|c| {
                if digits || wanted.is_empty() {
                    c.number.to_string().starts_with(&wanted)
                } else {
                    c.title.to_lowercase().contains(&wanted)
                }
            })
            .map(|c| item(c.number.to_string(), clean(&c.title)));
        Some((
            What::References,
            word.to_string(),
            projects.chain(cards).collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Msg, Request};
    use crate::tui::board::tests::{arrives, board};
    use crate::tui::board::{BoardCall, BoardMsg, shown_tests};
    use crate::tui::keys::tests::{hint_line, press, type_text, with_bots};
    use crate::tui::projects::tests::{listed, project, shop};
    use forge_proto::{Actor, CardColumn, CardDetail, LEAD_CHAT};
    use ratatui::crossterm::event::KeyCode;

    fn with_cards() -> App {
        let mut app = with_bots();
        app.update(listed(vec![shop(&[]), project("launch", &[])]));
        app.board.visit();
        arrives(&mut app, board());
        app
    }

    fn labels(app: &App) -> Vec<String> {
        let list = app.completion();
        list.iter()
            .flat_map(|l| l.items.iter().map(|i| i.label.clone()))
            .collect()
    }

    #[test]
    fn a_number_after_a_hash_names_a_card_only_as_a_word_of_its_own() {
        let numbers = |text: &str| named(text).into_iter().map(|(_, n)| n).collect::<Vec<_>>();
        assert_eq!(numbers("see #62, then (#7) and #8."), [62, 7, 8]);
        assert_eq!(named("é #62"), [(3..6, 62)], "where it is, in bytes");
        assert_eq!(numbers("run #5 is done"), [] as [u64; 0], "a run's number");
        assert_eq!(numbers("Run #5, runs  #6 and (run\n#7)"), [] as [u64; 0]);
        assert_eq!(
            numbers("overrun #5 run#6 run: #8"),
            [5, 8],
            "only the word run"
        );
        assert_eq!(numbers("rerun#5 a#6 ##7 #8a #9-b #x # #"), [] as [u64; 0]);
        assert_eq!(
            numbers("#99999999999999999999999"),
            [] as [u64; 0],
            "no number"
        );
    }

    #[test]
    fn a_hash_completes_projects_and_cards_the_newest_first() {
        let mut app = with_cards();
        type_text(&mut app, "look at #");
        let all = labels(&app);
        assert_eq!(all[..2], ["#shop", "#launch"]);
        let cards: Vec<u64> = all[2..]
            .iter()
            .map(|l| l.trim_start_matches('#').parse().unwrap())
            .collect();
        assert!(
            cards.len() > 1 && cards.is_sorted_by(|a, b| a > b),
            "{cards:?}"
        );
        let list = app.completion().unwrap();
        assert_eq!(list.what, What::References);
        let card = list.items.iter().find(|i| i.label == "#61").unwrap();
        assert_eq!(card.about, app.board.card(61).unwrap().title);
        assert_eq!(list.items[0].about, "project");

        type_text(&mut app, "6");
        assert!(
            labels(&app).iter().all(|l| l.starts_with("#6")),
            "by number"
        );
        assert!(!labels(&app).is_empty());
        press(&mut app, KeyCode::Down);
        let picked = app.completion().unwrap().selected().unwrap().insert.clone();
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.composer.text(), format!("look at {picked}"));

        // By a word of the title, and a project by how its name starts.
        app.composer = "#la".into();
        assert_eq!(labels(&app)[0], "#launch");
        let title = app.board.card(61).unwrap().title.to_lowercase();
        let word = title.split(' ').next().unwrap();
        app.composer = format!("#{word}").as_str().into();
        assert!(
            labels(&app).contains(&"#61".to_string()),
            "{:?}",
            labels(&app)
        );
        app.composer = "a#6".into();
        assert!(app.completion().is_none(), "not inside a word");
        app.composer = "retry run #6".into();
        assert!(app.completion().is_none(), "a run's number");
        assert!(
            matches!(
                press(&mut app, KeyCode::Enter)[..],
                [Effect::Request(Request::Post(_))]
            ),
            "and it is sent as written"
        );
    }

    /// Going to a card never drops what you've written on another.
    #[test]
    fn a_draft_on_a_card_stays_when_you_go_to_another() {
        let mut app = with_cards();
        app.open_card(61);
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "half a thought");
        app.open_card(63);
        assert_eq!((app.card_page(), app.focus), (Some(63), Focus::Within));
        assert!(app.composer.is_empty(), "it isn't this card's");
        app.open_card(61);
        assert_eq!(app.composer.text(), "half a thought");
    }

    /// Wherever you opened it from, and through whichever cards.
    #[test]
    fn esc_from_a_card_goes_to_its_project_on_that_card() {
        let mut app = with_cards();
        for (screen, focus) in [
            (Screen::Chat, Focus::Typing),
            (Screen::Waiting, Focus::Within),
            (Screen::Project, Focus::Within),
            (Screen::Knowledge, Focus::Within),
        ] {
            app.show(screen, focus);
            app.open_card(63);
            app.open_card(61);
            arrives(&mut app, crate::tui::board::tests::shop_board());
            press(&mut app, KeyCode::Esc);
            assert_eq!(app.in_project(), Some("shop"), "{screen:?}");
            assert_eq!(app.card_at(), Some(61), "{screen:?}");
        }
    }

    /// Every project's cards are links, whichever project you're in.
    #[test]
    fn a_card_of_another_project_opens_in_that_project() {
        use crate::tui::board::tests::{card, shop_board};
        let mut app = with_cards();
        app.open("shop");
        app.update(Msg::Board(BoardMsg::Loaded(shop_board())));
        let mut boards = shown_tests::boards();
        boards[2].numbers = vec![7, 8];
        app.update(Msg::Board(BoardMsg::Boards(boards)));
        assert_eq!(app.links("see #7, #61, #9 and #777"), [4..6, 8..11]);
        assert_eq!(app.named_alone("#7"), Some(Named::Card(7)));
        assert_eq!(app.named_alone("#9"), None);

        let effects = app.open_card(7);
        assert_eq!((app.in_project(), app.card_page()), (Some("web"), Some(7)));
        let asked = |request: Request| {
            let asked = Effect::Request(request);
            effects.iter().filter(|e| **e == asked).count()
        };
        assert_eq!(asked(Request::Board(BoardCall::Load("web".into()))), 1);
        assert_eq!(asked(Request::Board(BoardCall::Open(7))), 1);
        assert_eq!(asked(Request::LoadHistory("#7".into())), 1);
        // Its board isn't here yet, and that doesn't open another one.
        let mut its = card(7, CardColumn::InProgress, "Faster search");
        its.project = "web".into();
        app.update(Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
            card: its.clone(),
            description_by: Actor::You,
            columns: Vec::new(),
            activity: Vec::new(),
            works: None,
        }))));
        assert_eq!(app.board.current().map(|c| c.number), Some(7));
        let mut web = shop_board();
        (web.project, web.cards) = ("web".into(), vec![its]);
        app.update(Msg::Board(BoardMsg::Loaded(web)));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.card_at(), Some(7));
    }

    /// A card that isn't known may be on a board that isn't here yet, right
    /// after the start and after forged was away.
    #[test]
    fn theres_no_such_card_only_once_every_board_is_here() {
        let connected = || Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        };
        let says = |app: &mut App, number| {
            assert_eq!(app.open_card(number), []);
            app.entries().last().expect("a note").text.clone()
        };
        let loading = "the boards are still loading; try again in a moment";
        let mut app = with_bots();
        app.update(connected());
        assert_eq!(says(&mut app, 97), loading);
        app.update(Msg::Board(BoardMsg::Unlisted("the disk is full".into())));
        let failed = "can't open #97: the boards didn't load: the disk is full";
        assert_eq!(says(&mut app, 97), failed);

        arrives(&mut app, board());
        assert_eq!(says(&mut app, 97), "there's no card #97");
        app.update(Msg::Disconnected);
        app.update(connected());
        assert_eq!(says(&mut app, 97), loading, "it may be new");
        app.open_card(61);
        assert_eq!(app.card_page(), Some(61), "one that's here opens at once");
    }

    /// It's asked for from Waiting too, which has no line for it.
    #[test]
    fn why_a_card_doesnt_open_is_said_where_you_see_it() {
        use crate::tui::keys::asks::tests::{ask, settle};
        use crate::tui::project::tests::{cards_of, forty};
        use crate::tui::view::tests::{flat, screen};
        for key in ['o', 'n'] {
            let mut app = forty();
            cards_of(&mut app, "shop", Vec::new());
            let asked = match key {
                'o' => ask(7, "#80", "cargo test", &["cargo test"]),
                _ => crate::tui::not_done::tests::done_ask(7),
            };
            app.update(Msg::Asks(vec![asked]));
            app.open_waiting();
            settle(&mut app);
            press(&mut app, KeyCode::Char(key));
            let shown = flat(&screen(&app, 80, 24));
            assert!(shown.contains("the boards are still loading"), "{shown}");
            // What you write here next isn't what's missing on that card.
            assert!(!app.were_whats_missing("/knowledge"), "{key}");
            assert_ne!(app.focus, Focus::Typing, "{key}");
        }
    }

    /// Its line is the chat's last, and you may have left the chat scrolled up.
    #[test]
    fn from_what_waits_it_is_said_at_the_chats_newest_message() {
        use crate::tui::keys::asks::tests::{ask, settle};
        use crate::tui::messages::Place;
        use crate::tui::messages::tests::page;
        use crate::tui::project::tests::{SMALL, cards_of, forty, resize};
        use crate::tui::view::tests::{flat, screen};
        let mut app = forty();
        resize(&mut app, SMALL);
        cards_of(&mut app, "shop", Vec::new());
        app.update(Msg::History {
            channel: LEAD_CHAT.into(),
            page: page(LEAD_CHAT, 60, None),
        });
        app.go_to_chat(LEAD_CHAT, Focus::Navigating);
        app.scroll_chat(-20);
        let left_at = app.place_here().clone();
        assert_ne!(left_at, Place::Newest);

        // Within the chat you're reading where you are.
        app.open_card(97);
        assert_eq!(*app.place_here(), left_at);

        app.update(Msg::Asks(vec![ask(
            7,
            "#80",
            "cargo test",
            &["cargo test"],
        )]));
        app.open_waiting();
        settle(&mut app);
        press(&mut app, KeyCode::Char('o'));
        let shown = flat(&screen(&app, SMALL.0, SMALL.1));
        assert!(shown.contains("the boards are still loading"), "{shown}");
        assert_eq!(*app.place_here(), Place::Newest);
    }

    #[test]
    fn enter_on_a_card_alone_opens_it() {
        let mut app = with_cards();
        type_text(&mut app, "#61");
        let effects = press(&mut app, KeyCode::Enter);
        assert_eq!((app.card_page(), app.focus), (Some(61), Focus::Within));
        assert_eq!(app.in_project(), Some("shop"));
        assert!(app.composer.is_empty());
        let open = Effect::Request(Request::Board(BoardCall::Open(61)));
        assert!(effects.contains(&open), "{effects:?}");
        assert!(
            !effects
                .iter()
                .any(|e| matches!(e, Effect::Request(Request::Post(_) | Request::Preview(_)))),
            "nothing is sent: {effects:?}"
        );

        // A card the board doesn't have, or a card among words, is sent.
        for text in ["#99999", "fix #61 first"] {
            let mut app = with_cards();
            app.composer = text.into();
            let effects = press(&mut app, KeyCode::Enter);
            assert_eq!(app.screen, Screen::Chat, "{text}");
            assert!(
                matches!(effects[..], [Effect::Request(Request::Post(_))]),
                "{text}: {effects:?}"
            );
        }
    }

    /// Anything but a project's whole name is sent, or filled in, as before.
    #[test]
    fn enter_on_a_project_alone_opens_it_as_the_page_of_all_projects_does() {
        let mut app = with_cards();
        type_text(&mut app, "#launc");
        assert!(hint_line(&app).contains("⏎ complete"), "half a name");
        type_text(&mut app, "h");
        assert!(app.completion().is_some(), "its row stays");
        let says = hint_line(&app);
        assert!(says.contains("⏎ open the project"), "{says}");
        let effects = press(&mut app, KeyCode::Enter);
        assert_eq!(
            (app.screen, app.in_project()),
            (Screen::Project, Some("launch"))
        );
        assert!(app.composer.is_empty());
        let sends = |effects: &[Effect]| {
            let mut effects = effects.iter();
            effects.any(|e| matches!(e, Effect::Request(Request::Post(_))))
        };
        assert!(!sends(&effects), "{effects:?}");
        let mut listed = with_cards();
        listed.go_to_project("launch");
        assert_eq!((app.at(), app.focus), (listed.at(), listed.focus));

        // Another row picked goes in; so written out it opens.
        let mut app = with_cards();
        app.update(listed_with_a_longer_name());
        type_text(&mut app, "#launch");
        press(&mut app, KeyCode::Down);
        assert!(hint_line(&app).contains("⏎ complete"));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.composer.text(), "#launch-day ");
        assert!(hint_line(&app).starts_with("⏎ open the project"));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.in_project(), Some("launch-day"));

        for text in ["#lunch", "#launch is late"] {
            let mut app = with_cards();
            app.composer = text.into();
            assert!(sends(&press(&mut app, KeyCode::Enter)), "{text}");
            assert_eq!(app.screen, Screen::Chat, "{text}");
        }
    }

    fn listed_with_a_longer_name() -> Msg {
        listed(vec![
            shop(&[]),
            project("launch-day", &[]),
            project("launch", &[]),
        ])
    }
}
