//! A bot a bot proposes, and new instructions it proposes for one, in words
//! (spec §8.4, ADR 51): the same in the TUI and the CLI. What the new bot may
//! do is in Forge's words, made of the rules a yes would write.

use super::{Act, Answer};
use crate::text::clean;
use forge_proto::{BotChangeAsk, GrantScope, NewBot, NewBotAsk};

/// What `ask` is, with who proposes it.
pub fn new_bot_title(ask: &NewBotAsk) -> String {
    format!("{} proposes a new bot", clean(&ask.by))
}

/// The same of new instructions.
pub fn bot_change_title(ask: &BotChangeAsk) -> String {
    format!(
        "{} proposes new instructions for {}",
        clean(&ask.by),
        clean(&ask.bot)
    )
}

pub(super) fn new_bot_words(ask: &NewBotAsk) -> String {
    format!("proposes the new bot {}", ask.bot.id)
}

pub(super) fn bot_change_words(ask: &BotChangeAsk) -> String {
    format!("proposes new instructions for {}", ask.bot)
}

/// What a new bot is called: `docs`, or `docs, called Handbook` if its name
/// isn't its id. A name holds no `·` nor `,`.
pub fn called(bot: &NewBot) -> String {
    let (id, name) = (clean(&bot.id), clean(&bot.name));
    if name.to_lowercase() == id {
        id
    } else {
        format!("{id}, called {name}")
    }
}

/// What a new bot may do, asks before and never does, each with the name of
/// its row. Forge's words, all of them.
pub fn may_do(bot: &NewBot) -> Vec<(&'static str, String)> {
    let never = bot.never.as_deref().map(|never| ("never", clean(never)));
    let always = [("may", clean(&bot.may)), ("asks", clean(&bot.asks))];
    always.into_iter().chain(never).collect()
}

/// That the instructions changed after you were asked, and what comes of it.
pub fn retold_warning(ask: &BotChangeAsk) -> Option<String> {
    let bot = clean(&ask.bot);
    if ask.changed {
        return Some(format!(
            "{bot}'s instructions changed since: a yes changes nothing, and you're asked again \
             with what they are now."
        ));
    }
    ask.again
        .then(|| format!("{bot}'s instructions changed since. This is how they are now."))
}

/// A yes, unless it's `stale`, and a no.
fn yes_or_no(stale: Option<&str>, yes: String, no: &'static str) -> Vec<Answer> {
    let once = Answer::new(&['y', '1'], Act::Answer(GrantScope::Once), yes);
    let no = Answer::new(&['n'], Act::Answer(GrantScope::Deny), no);
    let yes = stale.is_none().then_some(once);
    yes.into_iter().chain([no]).collect()
}

pub(super) fn new_bot_answers(ask: &NewBotAsk) -> Vec<Answer> {
    let yes = "make it · starts nothing".into();
    yes_or_no(ask.stale.as_deref(), yes, "not this · nothing is made")
}

pub(super) fn bot_change_answers(ask: &BotChangeAsk) -> Vec<Answer> {
    let yes = format!("change them · from {}'s next run", clean(&ask.bot));
    yes_or_no(ask.stale.as_deref(), yes, "leave them as they are")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_isnt_the_id_is_told_with_it() {
        let mut bot = NewBot {
            id: "docs".into(),
            name: "Docs".into(),
            job: String::new(),
            may: "read your files".into(),
            asks: "before it does anything else".into(),
            never: None,
            instructions: String::new(),
        };
        assert_eq!(called(&bot), "docs");
        bot.name = "Handbook".into();
        assert_eq!(called(&bot), "docs, called Handbook");
        let rows = |bot: &NewBot| -> Vec<&str> { may_do(bot).iter().map(|row| row.0).collect() };
        assert_eq!(rows(&bot), ["may", "asks"]);
        bot.never = Some("pushes".into());
        assert_eq!(rows(&bot), ["may", "asks", "never"]);
    }
}
