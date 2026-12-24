//! A bot's mention of you (spec §6.2): where its words stand, and `o`,
//! which brings them into view. A message far up its channel is looked for a
//! page at a time, and a scroll, an answer or leaving the channel ends that.
//! What the mention's card and Waiting say of it is the view's to draw.

use super::app::{App, Effect, Focus, Screen};
use super::messages::{Older, Place};
use super::view;
use forge::mentions::mentions;
use forge_proto::{ApprovalInfo, Ask, MentionAsk, Written};
use std::ops::Range;

/// What every bot may write to mention you.
const YOU: &str = "you";

/// Where a mention's words stand, by what forged says of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands<'a> {
    /// In its channel, as the message with this id.
    Message(&'a str),
    /// In a comment on this card.
    OnCard(u64),
    /// In its channel, but not as which message: forged told of the mention
    /// before it kept that.
    InChannel,
    /// It read as a comment does when it's passed on, and forged didn't say:
    /// it may stand on a card or in the channel.
    Unknown,
}

impl<'a> Stands<'a> {
    /// Where the words of `mention`, which `ask` is, stand.
    pub fn of(ask: &'a ApprovalInfo, mention: &MentionAsk) -> Self {
        match &ask.written {
            Some(Written::Message { id }) => Self::Message(id),
            Some(Written::Card { number }) => Self::OnCard(*number),
            None if passed_on(&mention.text) => Self::Unknown,
            None => Self::InChannel,
        }
    }
}

/// The mention `ask` is, and where its words stand; `None` for any other
/// ask.
pub fn mention(ask: &ApprovalInfo) -> Option<(&MentionAsk, Stands<'_>)> {
    match &ask.ask {
        Ask::Mention(mention) => Some((mention, Stands::of(ask, mention))),
        _ => None,
    }
}

/// Whether `text` starts as forged passes a comment on: `On card #62: `.
fn passed_on(text: &str) -> bool {
    let number = text.strip_prefix("On card #");
    number.is_some_and(|rest| {
        let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        digits.len() < rest.len() && digits.starts_with(": ")
    })
}

/// What a mention says, without the words forged puts before a comment.
pub fn said<'a>(mention: &'a MentionAsk, stands: Stands<'_>) -> &'a str {
    let text = mention.text.as_str();
    match stands {
        Stands::OnCard(card) => text
            .strip_prefix(&format!("On card #{card}: "))
            .unwrap_or(text),
        _ => text,
    }
}

/// A mention's message that `o` looks for in the open channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sought {
    message: String,
    /// The bot that wrote it, and when.
    pub bot: String,
    pub at_ms: i64,
    pub channel: String,
    /// The channel ends before it: there's no such message.
    missing: bool,
}

/// How far looking for a mention's message is, where the footer says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looking<'a> {
    /// An older page is on its way.
    On(&'a Sought),
    /// It isn't in the channel.
    Missing(&'a Sought),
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

    /// Whether `o` does something for a mention whose words stand there. In
    /// the chat it brings a message's first row into view, so there's no
    /// such key while that row is.
    pub(super) fn shows_more_of(&self, stands: Stands<'_>) -> bool {
        match stands {
            Stands::Message(id) => {
                self.screen != Screen::Chat || !view::message_starts_in_view(self, id)
            }
            Stands::OnCard(_) => true,
            Stands::InChannel | Stands::Unknown => false,
        }
    }

    /// `o` on ask `id`, a mention: its message at the top of its channel, or
    /// the card its comment is on. A second `o` ends looking for it.
    pub(super) fn show_mention(&mut self, id: u64) -> Vec<Effect> {
        let Some(ask) = self.asks.get(id) else {
            return Vec::new();
        };
        let mention = mention(ask).filter(|(_, stands)| self.shows_more_of(*stands));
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
            Stands::InChannel | Stands::Unknown => return Vec::new(),
        };
        let mut effects = Vec::new();
        if self.screen != Screen::Chat {
            effects = self.show(Screen::Chat, Focus::Navigating);
            effects.extend(self.open(&sought.channel));
        } else if self.sought.take().is_some_and(|before| before == sought) {
            return effects;
        }
        self.sought = Some(sought);
        effects.extend(self.look_on());
        effects
    }

    /// Go on looking for a mention's message, if you are: in what's loaded,
    /// then in the page before it.
    pub(super) fn look_on(&mut self) -> Vec<Effect> {
        let Some(sought) = self.sought.as_mut().filter(|sought| !sought.missing) else {
            return Vec::new();
        };
        let Some(log) = self.logs.get(&self.current) else {
            return Vec::new();
        };
        if let Some(spot) = log.spot_of(&sought.message) {
            self.sought = None;
            self.place = view::place_of(self, &spot);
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

    /// The page before the oldest message didn't load: looking for one ends
    /// where the chat says why.
    pub(super) fn looking_failed(&mut self) {
        if self.sought.take().is_some() {
            self.place = view::first_place(self);
        }
    }

    /// What the footer says of looking for a mention's message, if you are.
    pub(super) fn looking(&self) -> Option<Looking<'_>> {
        let sought = self.sought.as_ref()?;
        if sought.missing {
            return Some(Looking::Missing(sought));
        }
        (*self.older() == Older::Loading).then_some(Looking::On(sought))
    }

    /// A key was pressed: that a message is missing has been said.
    pub(super) fn heard_missing(&mut self) {
        self.sought = self.sought.take().filter(|sought| !sought.missing);
    }

    /// The chat at its newest message, whatever it looked for.
    pub(super) fn show_newest(&mut self) {
        self.sought = None;
        self.place = Place::Newest;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Msg, Request};
    use crate::tui::keys::asks::tests::{mention_ask, settle, show, written_as};
    use crate::tui::keys::tests::{hint_line, press};
    use crate::tui::messages::tests::{SIZES, older, opened, page};
    use crate::tui::mouse::tests::at;
    use crate::tui::view::tests::screen;
    use crate::tui::wheel::Turn;
    use ratatui::crossterm::event::{KeyCode, MouseEventKind};

    const SMALL: (u16, u16) = SIZES[0];

    /// Something that ends the search, and what it's called.
    type Way = (&'static str, Box<dyn Fn(&mut App)>);

    /// developer's mention in message `seq` of #all.
    fn mention_in(seq: i64) -> ApprovalInfo {
        let id = format!("m{seq}");
        written_as(mention_ask(8), Written::Message { id })
    }

    /// `#all` of 450 messages, the newest 200 loaded, with the card of a
    /// mention in message `seq`.
    fn asked(seq: i64, size: (u16, u16)) -> App {
        let mut app = opened(450, size);
        show(&mut app, vec![mention_in(seq)]);
        app
    }

    fn asks(before: i64) -> [Effect; 1] {
        let channel = "all".into();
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
        let first = if size.1 >= 30 { 5 } else { 4 };
        let said = format!("│ message {seq}");
        assert!(rows[first].contains(" developer "), "{}", rows.join("\n"));
        assert!(rows[first + 1].ends_with(&said), "{}", rows.join("\n"));
    }

    #[test]
    fn o_puts_the_message_on_top_and_keeps_its_card() {
        for size in SIZES {
            let mut app = asked(400, size);
            assert!(press(&mut app, KeyCode::Char('o')).is_empty(), "it's here");
            assert_on_top(&app, 400, size);
            assert!(app.live_card().is_some(), "its card has the keys");
            assert_eq!(app.sought, None);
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
                channel: "all".into(),
                answer: Ok(page("all", 450, Some(251))),
            };
            assert_eq!(app.update(answer), asks(51));
            assert!(footer(&app).starts_with(&looks), "it goes on");
            // Picking an answer doesn't end it.
            press(&mut app, KeyCode::Down);
            assert!(footer(&app).starts_with(&looks));
            older(&mut app, Ok(page("all", 450, Some(51))));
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
            let mut app = opened(40, size);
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
                let whole = said.is_some_and(|row| before[row - 1].contains(" developer "));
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
    fn a_scroll_an_answer_or_leaving_the_channel_ends_the_search() {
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
            ("another channel", Box::new(|app| drop(app.open("@qa")))),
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
                channel: "all".into(),
                answer: Ok(page("all", 450, Some(251))),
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
            older(&mut app, Err("forged closed the connection.".into()));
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
        let mut app = opened(300, SMALL);
        show(&mut app, vec![mention_in(9999)]);
        app.scroll_chat(-20);
        let before = chat(&app);
        press(&mut app, KeyCode::Char('o'));
        older(&mut app, Ok(page("all", 300, Some(101))));
        let says = format!("   {} isn't in #all  ", message_of());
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

    /// From Waiting, a channel not opened before loads first.
    #[test]
    fn o_in_waiting_opens_the_channel_at_the_message() {
        let mut app = asked(400, SMALL);
        app.open("@qa");
        app.open_waiting();
        settle(&mut app);
        let hints = hint_line(&app);
        assert!(hints.contains("n dismiss it · o its message"), "{hints}");
        assert_eq!(press(&mut app, KeyCode::Char('o')), []);
        assert_eq!((app.screen, app.current.as_str()), (Screen::Chat, "all"));
        assert_on_top(&app, 400, SMALL);

        let mut app = App::default();
        let (width, height) = SMALL;
        app.update(Msg::Resized { width, height });
        show(&mut app, vec![mention_in(22)]);
        app.open_waiting();
        settle(&mut app);
        let loads = Effect::Request(Request::LoadHistory("all".into()));
        assert_eq!(press(&mut app, KeyCode::Char('o')), [loads]);
        assert_eq!(app.looking(), None, "no older page is on its way yet");
        let newest = Msg::History {
            channel: "all".into(),
            page: page("all", 300, None),
        };
        assert_eq!(app.update(newest), asks(101));
        assert!(app.looking().is_some());
        older(&mut app, Ok(page("all", 300, Some(101))));
        assert_on_top(&app, 22, SMALL);
    }

    #[test]
    fn o_opens_the_card_a_comment_is_on_and_nothing_where_forged_didnt_say() {
        let on_card = written_as(mention_ask(8), Written::Card { number: 61 });
        for place in [Screen::Chat, Screen::Waiting] {
            let mut app = opened(300, SMALL);
            show(&mut app, vec![on_card.clone()]);
            app.show(place, Focus::Within);
            settle(&mut app);
            press(&mut app, KeyCode::Char('o'));
            assert_eq!((app.screen, app.board.open), (Screen::Board, Some(61)));

            let mut app = opened(300, SMALL);
            show(&mut app, vec![mention_ask(8)]);
            app.show(place, Focus::Within);
            settle(&mut app);
            assert!(!hint_line(&app).contains("o its"));
            assert!(!hint_line(&app).contains("open where"));
            assert_eq!(press(&mut app, KeyCode::Char('o')), []);
            assert_eq!((app.screen, &app.place), (place, &Place::Newest));
            assert!(app.card().is_some());
        }
    }

    #[test]
    fn only_words_put_there_by_forged_are_dropped() {
        let says = |text: &str, written| {
            let mut ask = mention_ask(8);
            ask.written = written;
            if let Ask::Mention(m) = &mut ask.ask {
                m.text = text.into();
            }
            let (m, stands) = mention(&ask).expect("a mention");
            said(m, stands).to_string()
        };
        let on = |number| Some(Written::Card { number });
        assert_eq!(says("On card #61: @you", on(61)), "@you");
        assert_eq!(says("On card #62: @you", on(61)), "On card #62: @you");
        assert_eq!(says("On card #61: @you", None), "On card #61: @you");
        for (text, passed) in [
            ("On card #61: @you", true),
            ("On card #: @you", false),
            ("On card #61 @you", false),
            ("on card #61: @you", false),
        ] {
            assert_eq!(passed_on(text), passed, "{text}");
        }
    }
}
