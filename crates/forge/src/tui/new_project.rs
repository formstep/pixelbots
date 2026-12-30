//! `/new-project` (spec §6.4, ADR 38): what you want goes to the lead in the
//! factory's chat, as a message you typed. It makes nothing: the lead
//! proposes the project, and your yes to that makes it (ADR 50).

use super::app::{App, Focus};
use super::commands::{Ran, Refusal};
use forge_proto::LEAD_CHAT;
use forge_text::mention_spans;

/// What the message begins with, so that the lead knows a project is asked
/// for, and not a card.
const ASKS: &str = "New project: ";

impl App {
    /// Tell the bot that proposes projects what you want: `words`, or the
    /// command in the prompt of the factory's chat, ready for them.
    pub(super) fn ask_for_project(&mut self, words: Option<&str>) -> Ran {
        let bot = self.proposer().map_err(Refusal::Why)?.to_string();
        let mut effects = self.go_to_chat(LEAD_CHAT, Focus::Typing);
        // What you had begun to write there is in the composer.
        self.settle_draft();
        let Some(words) = words else {
            if self.composer.is_empty() {
                self.composer = "/new-project ".into();
            } else {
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
        let message = format!("{to}{ASKS}{words}");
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

    /// The bot that proposes projects: the lead, or the first other one with
    /// the rule; or why nobody does.
    fn proposer(&self) -> Result<&str, String> {
        if self.bots.is_empty() {
            return Err("the bots are still loading; try again in a moment".into());
        }
        let may = self.bots.iter().filter(|bot| bot.proposes_projects);
        let may: Vec<&str> = may.map(|bot| bot.id.as_str()).collect();
        let lead = self.lead().filter(|lead| may.contains(lead));
        lead.or(may.first().copied()).ok_or_else(|| {
            "no bot may propose projects: `projects = \"ask\"` under [permissions] in its bot.toml \
             lets it · `forge project new` makes one yourself"
                .into()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Effect, Msg, Request, Screen};
    use crate::tui::composer::Outgoing;
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use ratatui::crossterm::event::KeyCode;

    /// `/new-project` with `words`, typed and entered in `shop`'s chat.
    fn typed(app: &mut App, words: &str) -> Vec<Effect> {
        app.go_to_chat("shop", Focus::Typing);
        type_text(app, &format!("/new-project{words}"));
        press(app, KeyCode::Enter)
    }

    fn post(text: &str) -> Effect {
        Effect::Request(Request::Post(Outgoing::in_chat(LEAD_CHAT, text)))
    }

    /// The bots with only `may` let propose projects.
    fn only(app: &mut App, may: &str) {
        let mut bots = app.bots.clone();
        for bot in &mut bots {
            bot.proposes_projects = bot.id == may;
        }
        app.update(Msg::Bots(bots));
    }

    #[test]
    fn your_words_go_to_the_lead_in_the_factorys_chat_as_you_wrote_them() {
        let mut app = with_bots();
        let effects = typed(&mut app, "  orders  as CSV ");
        assert!(
            effects.contains(&post("New project: orders  as CSV")),
            "{effects:?}"
        );
        assert_eq!((app.screen, &*app.current), (Screen::Chat, LEAD_CHAT));
        assert!(app.composer.is_empty());
    }

    #[test]
    fn without_words_the_command_waits_in_the_prompt_for_them() {
        let mut app = with_bots();
        let effects = typed(&mut app, "");
        let posts = |effect: &Effect| matches!(effect, Effect::Request(Request::Post(_)));
        assert!(!effects.iter().any(posts), "{effects:?}");
        assert_eq!(
            (&*app.current, app.composer.text()),
            (LEAD_CHAT, "/new-project ")
        );
        type_text(&mut app, "orders as CSV");
        let effects = press(&mut app, KeyCode::Enter);
        assert!(effects.contains(&post("New project: orders as CSV")));
    }

    /// A bot they name would answer alone, so the lead is named too, and you
    /// see whom it starts before it's sent.
    #[test]
    fn words_that_name_a_bot_still_go_to_the_lead() {
        let mut app = with_bots();
        let effects = typed(&mut app, " orders as CSV, @developer knows them");
        let text = "@lead New project: orders as CSV, @developer knows them";
        let asked = Request::Preview(Outgoing::in_chat(LEAD_CHAT, text));
        assert!(effects.contains(&Effect::Request(asked)), "{effects:?}");
        assert_eq!(app.composer.text(), text);
    }

    #[test]
    fn a_draft_in_that_chat_is_kept() {
        for (words, prompt) in [
            ("", "Half a thought"),
            (" a shop", "Half a thought\nNew project: a shop"),
        ] {
            let mut app = with_bots();
            app.go_to_chat(LEAD_CHAT, Focus::Typing);
            type_text(&mut app, "Half a thought");
            let effects = typed(&mut app, words);
            assert_eq!(app.composer.text(), prompt);
            let sends = |effect: &Effect| {
                matches!(
                    effect,
                    Effect::Request(Request::Post(_) | Request::Preview(_))
                )
            };
            assert!(!effects.iter().any(sends), "{effects:?}");
        }
    }

    #[test]
    fn the_bot_with_the_rule_is_asked_and_none_says_how_to_make_one() {
        let mut app = with_bots();
        only(&mut app, "developer");
        typed(&mut app, " a shop");
        assert_eq!(app.composer.text(), "@developer New project: a shop");

        let mut app = with_bots();
        only(&mut app, "nobody");
        typed(&mut app, " a shop");
        let said = &app.entries().last().expect("a note").text;
        assert!(said.starts_with("no bot may propose projects"), "{said}");
        assert!(said.contains("`forge project new`"), "{said}");
        assert_eq!(&*app.current, "shop", "you stay where you are");
    }
}
