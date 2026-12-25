//! Cards named in chat (spec §6.2): `#62` in a message is the card with
//! that number. Here is what counts as naming one, what `#` completes to
//! while you write (cards and channels), and how a named card is opened
//! on the board. Everything is read from the board the TUI already has;
//! nothing here calls forged for a card it wasn't asked to open.

use super::app::{App, Effect, Focus, Screen};
use super::board::{Notice, Prompt};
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

impl App {
    /// Whether a board you can look at has card `number`.
    fn known(&self, number: u64) -> bool {
        self.board.card(number).is_some() || self.board.elsewhere(number).is_some()
    }

    /// Where `text` names a card there is, which a click opens.
    pub fn links(&self, text: &str) -> Vec<Range<usize>> {
        let known = |(at, number)| self.known(number).then_some(at);
        named(text).into_iter().filter_map(known).collect()
    }

    /// The card `text` names and nothing else, if there's one: what Enter
    /// opens instead of sending.
    pub fn card_alone(&self, text: &str) -> Option<u64> {
        let text = text.trim();
        let number = match named(text).as_slice() {
            [(range, number)] if range.len() == text.len() => *number,
            _ => return None,
        };
        self.known(number).then_some(number)
    }

    /// Open card `number` on its board, the keys on it; or go back to what
    /// you've written there, if it's on another card.
    pub fn open_card(&mut self, number: u64) -> Vec<Effect> {
        let written = self
            .board
            .prompt
            .as_ref()
            .is_some_and(Prompt::is_written_in);
        if written && self.board.open != Some(number) {
            self.board.notice = Some(Notice::news(format!(
                "send or cancel this before you open #{number}"
            )));
            return self.show(Screen::Board, Focus::Within);
        }
        if let Some(project) = self.board.elsewhere(number).map(String::from) {
            if self.board.awaiting.is_some() {
                self.board.notice = Some(Notice::news(format!(
                    "#{number} is on another board: open it once your change is made"
                )));
                return self.show(Screen::Board, Focus::Within);
            }
            // Arriving loads it, below.
            let _ = self.board.show_project(&project);
        }
        self.board.pick(number);
        self.board.selected = Some(number);
        self.board.open = Some(number);
        self.board.detail = None;
        self.board.scroll = 0;
        if !written {
            self.board.prompt = None;
        }
        // A card a card names, opened here, still leads back there.
        let back_to = match self.screen {
            Screen::Chat | Screen::Waiting => Some((self.screen, self.focus)),
            _ => self.board.back_to,
        };
        // Arriving at the board loads it and the open card with it.
        let mut effects = self.show(Screen::Board, Focus::Within);
        effects.push(Self::read_card(number));
        self.board.back_to = back_to;
        effects
    }

    /// What the `#` word at the end of `text` could be: a channel by the
    /// start of its name, a card by the start of its number or a word of
    /// its title, the newest card first.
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
        let channels = self
            .channels
            .iter()
            .filter(|name| !digits && name.to_lowercase().starts_with(&wanted))
            .map(|name| item(name.clone(), "channel".into()));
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
            channels.chain(cards).collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Msg, Request};
    use crate::tui::board::tests::board;
    use crate::tui::board::{Awaiting, BoardCall, BoardMsg, shown_tests};
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use forge_proto::ChannelInfo;
    use ratatui::crossterm::event::KeyCode;

    fn with_cards() -> App {
        let mut app = with_bots();
        let channel = |name: &str| ChannelInfo {
            name: name.into(),
            members: Vec::new(),
            default_bot: None,
            instructions: None,
        };
        app.update(Msg::Channels(vec![channel("all"), channel("launch")]));
        app.update(Msg::Board(BoardMsg::Loaded(board())));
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
    fn a_hash_completes_channels_and_cards_the_newest_first() {
        let mut app = with_cards();
        type_text(&mut app, "look at #");
        let all = labels(&app);
        assert_eq!(all[..2], ["#all", "#launch"]);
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

        // By a word of the title, and a channel by how its name starts.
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
    fn a_comment_you_are_writing_stays_when_you_go_to_a_card() {
        let mut app = with_cards();
        app.open_card(61);
        press(&mut app, KeyCode::Char('c'));
        type_text(&mut app, "half a comment");
        let written = app.board.prompt.clone();
        assert!(written.is_some());

        app.show(Screen::Chat, Focus::Typing);
        app.open_card(61);
        assert_eq!((app.screen, &app.board.prompt), (Screen::Board, &written));

        app.show(Screen::Chat, Focus::Typing);
        app.open_card(6);
        assert_eq!((app.screen, &app.board.prompt), (Screen::Board, &written));
        assert_eq!(app.board.open, Some(61), "the card it's on");
        let said = app.board.notice.as_ref().map(|n| n.text.as_str());
        assert_eq!(said, Some("send or cancel this before you open #6"));

        // Nothing written, it's only a question that goes.
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('c'));
        app.open_card(6);
        assert_eq!((app.board.open, &app.board.prompt), (Some(6), &None));
    }

    /// A card opened from what you read leads back there with `esc`; one
    /// opened on the board leads back to the board.
    #[test]
    fn esc_goes_back_to_where_a_card_was_opened() {
        use crate::tui::keys::tests::hint_line;
        let mut app = with_cards();
        for (screen, focus, back) in [
            (Screen::Chat, Focus::Typing, "esc chat"),
            (Screen::Chat, Focus::Navigating, "esc chat"),
            (Screen::Waiting, Focus::Navigating, "esc waiting"),
        ] {
            app.show(screen, focus);
            let focus = app.focus;
            app.open_card(61);
            // A card it names still leads back there.
            app.open_card(63);
            assert!(hint_line(&app).contains(back), "{}", hint_line(&app));
            press(&mut app, KeyCode::Esc);
            assert_eq!((app.screen, app.focus), (screen, focus));
            assert_eq!(app.board.open, None);
        }

        // Once you went elsewhere, or opened it there, it's the board.
        app.open_card(61);
        app.show(Screen::Files, Focus::Navigating);
        app.show(Screen::Board, Focus::Within);
        assert!(hint_line(&app).contains("esc board"), "{}", hint_line(&app));
        press(&mut app, KeyCode::Esc);
        assert_eq!((app.screen, app.board.open), (Screen::Board, None));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Esc);
        assert_eq!((app.screen, app.board.open), (Screen::Board, None));
    }

    /// Every linked project's cards are links, whichever board is shown.
    #[test]
    fn a_card_on_another_projects_board_opens_there() {
        let mut app = with_cards();
        let mut boards = shown_tests::boards();
        for b in &mut boards {
            match b.project.as_deref() {
                Some("web") => b.numbers = vec![7, 8],
                // Not linked here, so there's no board to look at.
                Some("gone") => b.numbers = vec![9],
                _ => {}
            }
        }
        app.update(Msg::Board(BoardMsg::Boards(boards)));
        assert_eq!(app.links("see #7, #61, #9 and #777"), [4..6, 8..11]);
        assert_eq!(app.card_alone("#7"), Some(7));
        assert_eq!(app.card_alone("#9"), None);

        let effects = app.open_card(7);
        assert_eq!(app.screen, Screen::Board);
        assert_eq!(app.board.project(), Some("web"));
        assert_eq!((app.board.open, app.board.selected), (Some(7), Some(7)));
        for call in [BoardCall::Load(Some("web".into())), BoardCall::Open(7)] {
            let asked = Effect::Request(Request::Board(call));
            let times = effects.iter().filter(|e| **e == asked).count();
            assert_eq!(times, 1, "{asked:?} in {effects:?}");
        }

        // A change on its way keeps the board it was made on.
        let mut app = with_cards();
        let mut boards = shown_tests::boards();
        boards[4].numbers = vec![7];
        app.update(Msg::Board(BoardMsg::Boards(boards)));
        app.board.awaiting = Some(Awaiting::Change);
        app.open_card(7);
        assert_eq!((app.board.project(), app.board.open), (Some("shop"), None));
        let said = app.board.notice.as_ref().map(|n| n.text.as_str());
        assert_eq!(
            said,
            Some("#7 is on another board: open it once your change is made")
        );
    }

    #[test]
    fn enter_on_a_card_alone_opens_it_on_the_board() {
        let mut app = with_cards();
        type_text(&mut app, "#61");
        let effects = press(&mut app, KeyCode::Enter);
        assert_eq!((app.screen, app.focus), (Screen::Board, Focus::Within));
        assert_eq!((app.board.open, app.board.selected), (Some(61), Some(61)));
        assert_eq!(app.board.current().map(|c| c.number), Some(61));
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
}
