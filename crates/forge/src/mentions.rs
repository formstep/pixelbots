//! Which bot a name calls (spec §6.2). Reading mentions in text belongs to
//! forge-text; resolving one against the client's team belongs here.

use forge_proto::BotInfo;

/// The one of `bots` that `word` calls after an `@`, by its id or, in upper
/// or lower case, its name; `handle` is yours, if you have one.
///
/// The client's copy of forge-core's `Team::called`, tested in forged: a
/// name calls nobody if two bots have it, or if it's another bot's id or a
/// word with a meaning of its own.
pub fn called<'a>(word: &str, bots: &'a [BotInfo], handle: Option<&str>) -> Option<&'a str> {
    let by_id = |id: &str| bots.iter().find(|bot| bot.id == id);
    if let Some(bot) = by_id(word) {
        return Some(&bot.id);
    }
    let name = word.to_ascii_lowercase();
    if ["you", "all", "forge"].contains(&name.as_str()) || handle == Some(&name) {
        return None;
    }
    let mut named = bots
        .iter()
        .filter(|bot| bot.name.eq_ignore_ascii_case(&name));
    let (bot, another) = (named.next()?, named.next());
    let anothers_id = by_id(&name).is_some_and(|other| other.id != bot.id);
    (another.is_none() && !anothers_id).then_some(&bot.id)
}
