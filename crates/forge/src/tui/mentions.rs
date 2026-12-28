//! A bot's mention of you (spec §6.2): where its words stand, and `o`,
//! which brings them into view. A message far up its chat is looked for a
//! page at a time, and a scroll, an answer or leaving the chat ends that.
//! What the mention's card and Waiting say of it is the view's to draw.

use super::app::{App, Effect, Focus};
use super::looking::Search;
use super::messages::Older;
use super::view;
use forge::text::card_of;
use forge_proto::{ApprovalInfo, Ask, MentionAsk};
use forge_text::mention_spans as mentions;
use std::ops::Range;

/// What every bot may write to mention you.
const YOU: &str = "you";

/// Where a mention's words stand, by what forged says of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands<'a> {
    /// In its chat, as the message with this id.
    Message(&'a str),
    /// On this card.
    OnCard(u64),
    /// In its chat, but not as which message: forged told of the mention
    /// before it kept that.
    InChat,
}

/// A mention's message that `o` looks for in the open chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sought {
    message: String,
    /// The bot that wrote it, and when.
    pub bot: String,
    pub at_ms: i64,
    pub channel: String,
    /// The chat ends before it: there's no such message.
    pub missing: bool,
}

impl App {
    /// Where `text`, a bot's, mentions you: `@you`, or your handle unless a
    /// bot has it as its id, as forged reads it.
    pub(super) fn you_in(&self, text: &str) -> Vec<Range<usize>> {
        let handle = self.handle.as_deref();
        let handle = handle.filter(|handle| !self.bots.iter().any(|bot| bot.id == *handle));
        mentions(text)
            .into_iter()
            .filter(|(_, name)| *name == YOU || Some(*name) == handle)
            .map(|(at, _)| at)
            .collect()
    }

    /// Where the words of `mention` stand, seen from where you are: on its
    /// own page, a card's are among the messages.
    pub fn where_stands<'a>(&self, mention: &'a MentionAsk) -> Stands<'a> {
        let elsewhere = card_of(&mention.channel).filter(|card| self.card_page() != Some(*card));
        match (elsewhere, &mention.message) {
            (Some(card), _) => Stands::OnCard(card),
            (None, Some(id)) => Stands::Message(id),
            (None, None) => Stands::InChat,
        }
    }

    /// The mention `ask` is, and where its words stand; `None` for any
    /// other ask.
    pub fn mention_in<'a>(&self, ask: &'a ApprovalInfo) -> Option<(&'a MentionAsk, Stands<'a>)> {
        match &ask.ask {
            Ask::Mention(mention) => Some((mention, self.where_stands(mention))),
            _ => None,
        }
    }

    /// Whether `o` does something for a mention whose words stand there. In
    /// the chat and on a card's page it brings a message's first row into
    /// view, so there's no such key while that row is.
    pub(super) fn shows_more_of(&self, stands: Stands<'_>) -> bool {
        match stands {
            Stands::Message(id) => !self.shows_a_place() || !view::message_starts_in_view(self, id),
            Stands::OnCard(_) => true,
            Stands::InChat => false,
        }
    }

    /// `o` on ask `id`, a mention: its message at the top of its chat, or
    /// the card its comment is on. A second `o` ends looking for it.
    pub(super) fn show_mention(&mut self, id: u64) -> Vec<Effect> {
        let Some(ask) = self.asks.get(id) else {
            return Vec::new();
        };
        let mention = self.mention_in(ask);
        let mention = mention.filter(|(_, stands)| self.shows_more_of(*stands));
        let Some((mention, stands)) = mention else {
            return Vec::new();
        };
        let sought = match stands {
            Stands::Message(message) => Sought {
                message: message.to_string(),
                bot: mention.bot.clone(),
                at_ms: ask.created_at_ms,
                channel: mention.channel.clone(),
                missing: false,
            },
            Stands::OnCard(card) => return self.open_card(card),
            Stands::InChat => return Vec::new(),
        };
        let mut effects = Vec::new();
        if !self.shows_a_place() {
            effects = self.go_to_chat(&sought.channel, Focus::Navigating);
        } else if self.search == Some(Search::Mention(sought.clone())) {
            self.search = None;
            return effects;
        }
        self.search = Some(Search::Mention(sought));
        effects.extend(self.look_on());
        effects
    }

    /// Go on looking for a mention's message, unless it's missing: in what's
    /// loaded, then in the page before it.
    pub(super) fn look_on_for_mention(&mut self) -> Vec<Effect> {
        let here = self.here().into_owned();
        let Some(Search::Mention(sought)) = &mut self.search else {
            return Vec::new();
        };
        if sought.missing {
            return Vec::new();
        }
        let Some(log) = self.logs.get(&here) else {
            return Vec::new();
        };
        if let Some(spot) = log.spot_of(&sought.message) {
            self.search = None;
            self.go_to(view::place_of(self, &spot));
            return Vec::new();
        }
        // Its newest page is on its way, so what's older isn't known yet.
        if !log.is_loaded() {
            return Vec::new();
        }
        match log.older {
            Older::None => sought.missing = true,
            // It goes on once that page is here.
            Older::Loading => {}
            Older::Unloaded | Older::Failed(_) => return self.load_older(),
        }
        Vec::new()
    }

    /// The page before the oldest message didn't load: looking for a mention's
    /// ends where the chat says why.
    pub(super) fn mention_not_reached(&mut self) {
        self.search = None;
        self.go_to(view::place_of_older(self));
    }

    /// The ask of a mention is answered: its message isn't looked for any
    /// longer.
    pub(super) fn forget_mention(&mut self) {
        let other = |search: &Search| !matches!(search, Search::Mention(_));
        self.search = self.search.take().filter(other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Msg, Request, Screen};
    use crate::tui::keys::asks::tests::{mention_ask, settle, show, written_in};
    use crate::tui::keys::tests::{hint_line, press};
    use crate::tui::messages::Place;
    use crate::tui::messages::tests::{SIZES, older_in, opened_in, page};
    use crate::tui::mouse::tests::at;
    use crate::tui::view::tests::{beside, screen};
    use crate::tui::wheel::Turn;
    use ratatui::crossterm::event::{KeyCode, MouseEventKind};

    const SMALL: (u16, u16) = SIZES[0];

    /// Something that ends the search, and what it's called.
    type Way = (&'static str, Box<dyn Fn(&mut App)>);

    /// developer's mention in message `seq` of `shop`'s chat.
    fn mention_in(seq: i64) -> ApprovalInfo {
        let id = format!("m{seq}");
        written_in(mention_ask(8), "shop", Some(&id))
    }

    /// `shop`'s chat of 450 messages, the newest 200 loaded, with the card of a
    /// mention in message `seq`.
    fn asked(seq: i64, size: (u16, u16)) -> App {
        let mut app = opened_in("shop", 450, size);
        show(&mut app, vec![mention_in(seq)]);
        app
    }

    fn asks(before: i64) -> [Effect; 1] {
        let channel = "shop".into();
        [Effect::Request(Request::LoadOlder { channel, before })]
    }

    fn rows(app: &App, size: (u16, u16)) -> Vec<String> {
        let text = screen(app, size.0, size.1);
        text.lines().map(String::from).collect()
    }

    /// The chat's rows, without the footer.
    fn chat(app: &App) -> Vec<String> {
        let mut rows = rows(app, SMALL);
        rows.pop();
        rows
    }

    fn footer(app: &App) -> String {
        rows(app, SMALL).pop().expect("a footer")
    }

    /// Where the footer says the message of `mention_ask` is.
    fn message_of() -> String {
        // The hour is this Mac's, as on the card.
        let text = screen(&asked(400, SMALL), SMALL.0, SMALL.1);
        let at = text.split("Its message of ").nth(1).expect("its time");
        format!("developer's message of {}", &at[..5])
    }

    /// Whether message `seq`'s head is the first row of the messages.
    fn assert_on_top(app: &App, seq: i64, size: (u16, u16)) {
        let rows = rows(app, size);
        let first = if size.1 >= 30 { 3 } else { 2 };
        let said = format!("│ message {seq}");
        let head = beside(&rows[first]).trim();
        assert_eq!(head, "▚▄▞ developer", "{}", rows.join("\n"));
        assert!(rows[first + 1].ends_with(&said), "{}", rows.join("\n"));
    }

    #[test]
    fn o_puts_the_message_on_top_and_keeps_its_card() {
        for size in SIZES {
            let mut app = asked(400, size);
            assert!(press(&mut app, KeyCode::Char('o')).is_empty(), "it's here");
            assert_on_top(&app, 400, size);
            assert!(app.live_card().is_some(), "its card has the keys");
            assert_eq!(app.search, None);
        }
    }

    #[test]
    fn o_loads_older_pages_until_the_message_is_there() {
        for size in SIZES {
            let mut app = asked(22, size);
            let before = app.place.clone();
            assert_eq!(press(&mut app, KeyCode::Char('o')), asks(251));
            let looks = format!("   looking for {}…  ", message_of());
            assert!(footer(&app).starts_with(&looks), "{}", footer(&app));
            assert_eq!(app.place, before, "nothing moves meanwhile");

            // The page before it doesn't have it: the one before that does.
            let answer = Msg::Older {
                channel: "shop".into(),
                answer: Ok(page("shop", 450, Some(251))),
            };
            assert_eq!(app.update(answer), asks(51));
            assert!(footer(&app).starts_with(&looks), "it goes on");
            // Picking an answer doesn't end it.
            press(&mut app, KeyCode::Down);
            assert!(footer(&app).starts_with(&looks));
            older_in(&mut app, "shop", Ok(page("shop", 450, Some(51))));
            assert_on_top(&app, 22, size);
            assert!(footer(&app).starts_with("   ↑/↓ pick   "), "the keys again");
        }
    }

    /// Wherever the chat is, the card and the footer name `o` while it does
    /// something, and only then: it brings the message's head into view.
    #[test]
    fn o_is_offered_only_while_the_messages_head_is_out_of_view() {
        // In 40 columns the longer of the card's notes takes two rows.
        for size in [SMALL, SIZES[1], (60, 20), (40, 30)] {
            let mut app = opened_in("shop", 40, size);
            show(&mut app, vec![mention_in(22)]);
            let mut offers = Vec::new();
            loop {
                let before = rows(&app, size);
                let at = format!("{size:?}:\n{}", before.join("\n"));
                let offered = hint_line(&app).contains("o its message");
                let text = crate::tui::view::tests::flat(&before.join("\n"));
                assert!(text.contains("is above"), "{at}");
                assert_eq!(text.contains("above · o shows it"), offered, "{at}");
                let said = before.iter().position(|row| row.ends_with("│ message 22"));
                let whole = said.is_some_and(|row| before[row - 1].ends_with("▚▄▞ developer"));
                assert!(!(offered && whole), "{at}");
                assert!(offered || whole || said.is_none(), "{at}");
                // The longer note decides: once the shorter one gives the
                // chat its row back, a head in view has a row below it.
                assert!(offered || whole || size.0 > 40, "{at}");

                let place = app.place.clone();
                assert_eq!(press(&mut app, KeyCode::Char('o')), [], "{at}");
                assert_eq!(app.place != place, offered, "{at}");
                assert!(!hint_line(&app).contains("o its message"), "{at}");
                app.place = place.clone();
                offers.push(offered);
                app.scroll_chat(-1);
                if app.place == place {
                    break;
                }
            }
            // Above the pane, in it, then below it.
            offers.dedup();
            assert_eq!(offers, [true, false, true], "{size:?}");
        }
    }

    #[test]
    fn a_scroll_an_answer_or_leaving_the_chat_ends_the_search() {
        let key = |code| move |app: &mut App| drop(press(app, code));
        let ways: [Way; 9] = [
            ("pgup", Box::new(key(KeyCode::PageUp))),
            ("pgdn", Box::new(key(KeyCode::PageDown))),
            (
                "the wheel",
                Box::new(|app| {
                    let notch = at(MouseEventKind::ScrollUp, 60, 10);
                    app.wheel(Turn::of(notch).expect("a notch"));
                }),
            ),
            ("o again", Box::new(key(KeyCode::Char('o')))),
            ("y", Box::new(key(KeyCode::Char('y')))),
            ("n", Box::new(key(KeyCode::Char('n')))),
            ("esc", Box::new(key(KeyCode::Esc))),
            ("another chat", Box::new(|app| drop(app.open("all")))),
            (
                "another screen",
                Box::new(|app| drop(app.show(Screen::Factory, Focus::Navigating))),
            ),
        ];
        for (what, end) in ways {
            let mut app = asked(22, SMALL);
            press(&mut app, KeyCode::Char('o'));
            assert!(app.looking().is_some());
            end(&mut app);
            assert_eq!(app.looking(), None, "{what}");
            let place = app.place.clone();
            // What was asked for still comes, and moves nothing.
            let answer = Msg::Older {
                channel: "shop".into(),
                answer: Ok(page("shop", 450, Some(251))),
            };
            assert_eq!(app.update(answer), [], "{what}: no more is asked for");
            assert_eq!(app.place, place, "{what}");
        }
    }

    #[test]
    fn a_page_that_fails_shows_why_and_o_tries_again() {
        for size in SIZES {
            let mut app = asked(22, size);
            press(&mut app, KeyCode::Char('o'));
            older_in(
                &mut app,
                "shop",
                Err("forged closed the connection.".into()),
            );
            let text = crate::tui::view::tests::flat(&screen(&app, size.0, size.1));
            let why = "⋯ older messages didn't load: forged closed the connection";
            assert!(text.contains(why), "{text}");
            assert_eq!(app.looking(), None, "it's over");
            assert!(hint_line(&app).contains("o its message"));
            assert_eq!(press(&mut app, KeyCode::Char('o')), asks(251));
        }
    }

    #[test]
    fn a_message_that_isnt_there_is_said_and_the_chat_stays() {
        let mut app = opened_in("shop", 300, SMALL);
        show(&mut app, vec![mention_in(9999)]);
        app.scroll_chat(-20);
        let before = chat(&app);
        press(&mut app, KeyCode::Char('o'));
        older_in(&mut app, "shop", Ok(page("shop", 300, Some(101))));
        let says = format!("   {} isn't in shop's chat  ", message_of());
        assert!(footer(&app).starts_with(&says), "{}", footer(&app));
        assert_eq!(chat(&app), before);
        // It's said until you do something else, which still does it.
        press(&mut app, KeyCode::Down);
        assert!(footer(&app).starts_with("   ↑/↓ pick   "), "the keys again");
        assert!(hint_line(&app).contains("o its message"));
        press(&mut app, KeyCode::Char('o'));
        assert!(footer(&app).starts_with(&says), "asked again");
        app.scroll_chat(3);
        assert_eq!(app.looking(), None);
    }

    /// A chat not opened before loads as you go there, and its older messages
    /// only then.
    #[test]
    fn enter_in_waiting_opens_the_chat_at_the_message() {
        let mut app = asked(400, SMALL);
        app.open("web");
        app.open_waiting();
        settle(&mut app);
        let hints = hint_line(&app);
        assert!(hints.contains("⏎ open shop's chat"), "{hints}");
        let effects = press(&mut app, KeyCode::Enter);
        let says = |e: &Effect| {
            let loads =
                |r: &Request| matches!(r, Request::LoadHistory(_) | Request::LoadOlder { .. });
            matches!(e, Effect::Request(request) if loads(request))
        };
        assert!(!effects.iter().any(says), "it's here: {effects:?}");
        assert_eq!((app.screen, app.current.as_str()), (Screen::Chat, "shop"));
        assert_on_top(&app, 400, SMALL);

        let mut app = crate::tui::keys::tests::with_bots();
        let (width, height) = SMALL;
        app.update(Msg::Resized { width, height });
        show(&mut app, vec![mention_in(22)]);
        app.open("web");
        app.open_waiting();
        settle(&mut app);
        let loads = Effect::Request(Request::LoadHistory("shop".into()));
        assert!(press(&mut app, KeyCode::Enter).contains(&loads));
        assert_eq!(app.looking(), None, "no older page is on its way yet");
        let newest = Msg::History {
            channel: "shop".into(),
            page: page("shop", 300, None),
        };
        assert_eq!(app.update(newest), asks(101));
        assert!(app.looking().is_some());
        older_in(&mut app, "shop", Ok(page("shop", 300, Some(101))));
        assert_on_top(&app, 22, SMALL);
    }

    #[test]
    fn the_card_a_comment_is_on_opens_and_nothing_where_forged_didnt_say() {
        let on_card = written_in(mention_ask(8), "#61", Some("m1"));
        for (place, focus, key) in [
            (Screen::Chat, Focus::Typing, KeyCode::Char('o')),
            (Screen::Waiting, Focus::Within, KeyCode::Enter),
        ] {
            let mut app = opened_in("shop", 300, SMALL);
            crate::tui::board::tests::arrives(&mut app, crate::tui::board::tests::board());
            show(&mut app, vec![on_card.clone()]);
            app.show(place, focus);
            settle(&mut app);
            press(&mut app, key);
            assert_eq!((app.screen, app.card_page()), (Screen::Card, Some(61)));

            let mut app = opened_in("shop", 300, SMALL);
            show(&mut app, vec![mention_ask(8)]);
            app.show(place, focus);
            settle(&mut app);
            assert!(!hint_line(&app).contains("o its"));
            assert!(!hint_line(&app).contains("open where"));
            assert_eq!(press(&mut app, KeyCode::Char('o')), []);
            assert_eq!((app.screen, &app.place), (place, &Place::Newest));
            assert!(app.card().is_some());
        }
    }
}
