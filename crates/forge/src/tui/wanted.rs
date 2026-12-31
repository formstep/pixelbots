//! `/new-project` and `/new-bot` (spec §6.4, ADR 38): what you want goes to
//! the lead in the factory's chat, as a message you typed. Neither makes
//! anything: the lead proposes the project or the bot, and your yes to that
//! makes it (ADR 50, ADR 51). A `+` row of the sidebar is its command
//! without words.

use super::app::{App, Effect, Focus};
use super::commands::{Ran, Refusal};
use forge_proto::{BotInfo, LEAD_CHAT};
use forge_text::mention_spans;

/// Something new that you ask a bot for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Project,
    Bot,
}

impl Wanted {
    /// What the sidebar and the footer call it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Project => "new project",
            Self::Bot => "new bot",
        }
    }

    /// Its command as it waits in the prompt for your words.
    pub fn command(self) -> &'static str {
        match self {
            Self::Project => "/new-project ",
            Self::Bot => "/new-bot ",
        }
    }

    /// What the message begins with, so that the lead knows what's asked
    /// for, and that it's no card.
    fn asks(self) -> &'static str {
        match self {
            Self::Project => "New project: ",
            Self::Bot => "New bot: ",
        }
    }

    /// Whether `bot`'s rules let it propose one.
    fn is_proposed_by(self, bot: &BotInfo) -> bool {
        match self {
            Self::Project => bot.proposes_projects,
            Self::Bot => bot.proposes_bots,
        }
    }

    /// What you're told where no bot may, with how to get one yourself.
    fn nobody(self) -> &'static str {
        match self {
            Self::Project => {
                "no bot may propose projects: `projects = \"ask\"` under [permissions] in its \
                 bot.toml lets it · `forge project new` makes one yourself"
            }
            Self::Bot => {
                "no bot may propose bots: `bots = \"ask\"` under [permissions] in its bot.toml \
                 lets it · /starter has the bots Forge ships"
            }
        }
    }
}

impl App {
    /// `⏎` or a click on the sidebar's row for it.
    pub(super) fn open_wanted(&mut self, wanted: Wanted) -> Vec<Effect> {
        super::commands::run(self, wanted.command().trim_start_matches('/'))
    }

    /// Whether there's a bot to ask for it, so that the sidebar has a row.
    pub(super) fn may_ask_for(&self, wanted: Wanted) -> bool {
        self.proposer(wanted).is_ok()
    }

    /// Tell the bot that proposes it what you want: `words`, or the command
    /// in the prompt of the factory's chat, ready for them.
    pub(super) fn ask_for_new(&mut self, wanted: Wanted, words: Option<&str>) -> Ran {
        let bot = self.proposer(wanted).map_err(Refusal::Why)?.to_string();
        let mut effects = self.go_to_chat(LEAD_CHAT, Focus::Typing);
        // What you had begun to write there is in the composer.
        self.settle_draft();
        let Some(words) = words else {
            if self.composer.is_empty() {
                self.composer = wanted.command().into();
            } else if !self.composer.text().starts_with(wanted.command()) {
                self.note("the composer holds a draft; ^u clears it");
            }
            return Ok(effects);
        };
        // A bot your words name would be asked in place of the lead.
        let named = self.lead() != Some(&bot) || !mention_spans(words).is_empty();
        let to = if named {
            format!("@{bot} ")
        } else {
            String::new()
        };
        let message = format!("{to}{}{words}", wanted.asks());
        if self.composer.is_empty() {
            self.composer = message.as_str().into();
            effects.extend(self.send());
        } else {
            let both = format!("{}\n{message}", self.composer.text());
            self.composer = both.as_str().into();
            self.note("you had begun a message here: what you want is under it, not sent yet");
        }
        Ok(effects)
    }

    /// The bot that proposes it: the lead, or the first other one with the
    /// rule; or why nobody does.
    fn proposer(&self, wanted: Wanted) -> Result<&str, String> {
        if self.bots.is_empty() {
            return Err("the bots are still loading; try again in a moment".into());
        }
        let may = self.bots.iter().filter(|bot| wanted.is_proposed_by(bot));
        let may: Vec<&str> = may.map(|bot| bot.id.as_str()).collect();
        let lead = self.lead().filter(|lead| may.contains(lead));
        lead.or(may.first().copied())
            .ok_or_else(|| wanted.nobody().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Msg, Request, Screen};
    use crate::tui::composer::Outgoing;
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use ratatui::crossterm::event::KeyCode;

    const BOTH: [Wanted; 2] = [Wanted::Project, Wanted::Bot];

    /// Its command with `words`, typed and entered in `shop`'s chat.
    fn typed(app: &mut App, wanted: Wanted, words: &str) -> Vec<Effect> {
        app.go_to_chat("shop", Focus::Typing);
        type_text(app, &format!("{}{words}", wanted.command().trim_end()));
        press(app, KeyCode::Enter)
    }

    fn post(text: &str) -> Effect {
        Effect::Request(Request::Post(Outgoing::in_chat(LEAD_CHAT, text)))
    }

    /// The bots with only `may` let propose a `wanted`, and all of them the
    /// other: one rule never stands in for the other.
    fn only(app: &mut App, wanted: Wanted, may: &str) {
        let mut bots = app.bots.clone();
        for bot in &mut bots {
            let is = bot.id == may;
            bot.proposes_projects = is || wanted == Wanted::Bot;
            bot.proposes_bots = is || wanted == Wanted::Project;
        }
        app.update(Msg::Bots(bots));
    }

    #[test]
    fn your_words_go_to_the_lead_in_the_factorys_chat_as_you_wrote_them() {
        for (wanted, message) in [
            (Wanted::Project, "New project: orders  as CSV"),
            (Wanted::Bot, "New bot: orders  as CSV"),
        ] {
            let mut app = with_bots();
            let effects = typed(&mut app, wanted, "  orders  as CSV ");
            assert!(effects.contains(&post(message)), "{effects:?}");
            assert_eq!((app.screen, &*app.current), (Screen::Chat, LEAD_CHAT));
            assert!(app.composer.is_empty());
        }
    }

    #[test]
    fn without_words_the_command_waits_in_the_prompt_for_them() {
        for wanted in BOTH {
            let mut app = with_bots();
            let effects = typed(&mut app, wanted, "");
            assert!(!effects.iter().any(sends), "{effects:?}");
            assert_eq!(
                (&*app.current, app.composer.text()),
                (LEAD_CHAT, wanted.command())
            );
            type_text(&mut app, "orders as CSV");
            let effects = press(&mut app, KeyCode::Enter);
            let message = format!("{}orders as CSV", wanted.asks());
            assert!(effects.contains(&post(&message)), "{effects:?}");
        }
    }

    /// The sidebar's row for it, by `⏎` and by a click.
    fn opened_by(app: &mut App, wanted: Wanted, width: u16, click: bool) -> Vec<Effect> {
        use crate::tui::places::{Place, Stop};
        app.update(Msg::Resized { width, height: 32 });
        app.go_to_place(&Place::Project("shop".into()), Focus::Places);
        if click {
            return crate::tui::mouse::tests::click_on(app, wanted.name());
        }
        while app.stop_lit() != Stop::New(wanted) {
            let was = app.stop_lit();
            press(app, KeyCode::Down);
            assert_ne!(app.stop_lit(), was, "no row for a {}", wanted.name());
        }
        press(app, KeyCode::Enter)
    }

    fn sends(effect: &Effect) -> bool {
        matches!(
            effect,
            Effect::Request(Request::Post(_) | Request::Preview(_))
        )
    }

    #[test]
    fn the_sidebars_row_puts_the_command_in_that_prompt_and_sends_nothing() {
        let wanted = Wanted::Project;
        for (width, click) in [(80, false), (80, true), (120, false), (120, true)] {
            let mut app = with_bots();
            // A second time the command is there already, and that's no draft.
            for _ in 0..2 {
                let effects = opened_by(&mut app, wanted, width, click);
                assert!(!effects.iter().any(sends), "{effects:?}");
                assert_eq!((app.screen, &*app.current), (Screen::Chat, LEAD_CHAT));
                assert_eq!(app.focus(), Focus::Typing);
                assert_eq!(app.composer.text(), wanted.command());
                assert!(app.entries().is_empty(), "nothing to say");
            }
            type_text(&mut app, "a shop");
            let effects = press(&mut app, KeyCode::Enter);
            assert!(effects.contains(&post(&format!("{}a shop", wanted.asks()))));
        }
    }

    #[test]
    fn the_sidebars_row_keeps_what_you_had_begun_in_that_chat() {
        for click in [false, true] {
            let mut app = with_bots();
            app.go_to_chat(LEAD_CHAT, Focus::Typing);
            type_text(&mut app, "Half a thought");
            let effects = opened_by(&mut app, Wanted::Project, 120, click);
            assert!(!effects.iter().any(sends), "{effects:?}");
            assert_eq!(app.composer.text(), "Half a thought");
            let said = &app.entries().last().expect("a note").text;
            assert!(said.contains("holds a draft"), "{said}");
        }
    }

    /// A bot they name would answer alone, so the lead is named too, and you
    /// see whom it starts before it's sent.
    #[test]
    fn words_that_name_a_bot_still_go_to_the_lead() {
        for wanted in BOTH {
            let mut app = with_bots();
            let effects = typed(&mut app, wanted, " orders as CSV, @developer knows them");
            let asks = wanted.asks();
            let text = format!("@lead {asks}orders as CSV, @developer knows them");
            let asked = Request::Preview(Outgoing::in_chat(LEAD_CHAT, &text));
            assert!(effects.contains(&Effect::Request(asked)), "{effects:?}");
            assert_eq!(app.composer.text(), text);
        }
    }

    #[test]
    fn a_draft_in_that_chat_is_kept() {
        for wanted in BOTH {
            let under = format!("Half a thought\n{}a shop", wanted.asks());
            for (words, prompt) in [("", "Half a thought"), (" a shop", &under)] {
                let mut app = with_bots();
                app.go_to_chat(LEAD_CHAT, Focus::Typing);
                type_text(&mut app, "Half a thought");
                let effects = typed(&mut app, wanted, words);
                assert_eq!(app.composer.text(), prompt);
                assert!(!effects.iter().any(sends), "{effects:?}");
            }
        }
    }

    #[test]
    fn the_bot_with_the_rule_is_asked_and_none_says_how_to_make_one() {
        for (wanted, refused, yourself) in [
            (
                Wanted::Project,
                "no bot may propose projects",
                "`forge project new`",
            ),
            (Wanted::Bot, "no bot may propose bots", "/starter"),
        ] {
            let mut app = with_bots();
            only(&mut app, wanted, "developer");
            typed(&mut app, wanted, " a shop");
            let asked = format!("@developer {}a shop", wanted.asks());
            assert_eq!(app.composer.text(), asked);

            let mut app = with_bots();
            only(&mut app, wanted, "nobody");
            typed(&mut app, wanted, " a shop");
            let said = &app.entries().last().expect("a note").text;
            assert!(said.starts_with(refused), "{said}");
            assert!(said.contains(yourself), "{said}");
            assert_eq!(&*app.current, "shop", "you stay where you are");
        }
    }
}
