//! What Forge itself writes in a chat: its notices, the news of a card's
//! work, and what it says of an approval.

use forge_core::approval::Notice;
use forge_core::arrival::News;
use forge_core::text::in_a_line;
use forge_store::messages::{self, NewMessage};
use forge_store::runs::Run;
use forge_store::{StoreError, Tx};

/// A message from forge itself, posted in `channel`.
pub fn post_notice(
    tx: &mut Tx<'_>,
    id: &str,
    channel: &str,
    text: &str,
    run_id: Option<&str>,
) -> Result<(), StoreError> {
    messages::insert(tx, notice(id, channel, text, run_id))?;
    Ok(())
}

/// Forge's word that `run` reached your Claude limit, with its reset or
/// retry time. What becomes of the run then is your switch's to say,
/// also once this is written, so it isn't said here.
pub fn post_limit(
    tx: &mut Tx<'_>,
    id: &str,
    run: &Run,
    reset: messages::LimitReset,
) -> Result<(), StoreError> {
    let text = format!("{} reached your Claude limit", run.bot);
    let message = notice(id, &run.channel, &text, Some(&run.id));
    messages::insert_limit(tx, message, reset).map(drop)
}

/// Forge's `news` of a card's work (spec §7.1, §10.1), as `text` for
/// whoever isn't shown more of it. It may quote what a bot's code printed,
/// or name its files.
pub fn post_news(
    tx: &mut Tx<'_>,
    id: &str,
    channel: &str,
    text: &str,
    news: News,
    run_id: Option<&str>,
) -> Result<(), StoreError> {
    let message = NewMessage {
        trust: "bot",
        ..notice(id, channel, text, run_id)
    };
    messages::insert_news(tx, message, news).map(drop)
}

/// Forge's notice about an approval (spec §8.4): the ask, posted where it
/// arose, or your answer to it, saying which beside its words. It's one
/// line, and may be all you read before you answer, so what you wouldn't
/// see in it, or would take for another line, is marked, and no run of
/// blanks sets what follows on a line of its own. `trust` is `bot` when it
/// quotes a bot's command or reason.
pub fn post_approval_notice(
    tx: &mut Tx<'_>,
    id: &str,
    channel: &str,
    text: &str,
    run_id: Option<&str>,
    trust: &str,
    about: &Notice,
) -> Result<(), StoreError> {
    let about = match about {
        Notice::Asks { id, what } => Notice::Asks {
            id: *id,
            what: in_a_line(what),
        },
        Notice::Answers { id } => Notice::Answers { id: *id },
    };
    let text = in_a_line(text);
    let message = NewMessage {
        trust,
        approval: Some(&about),
        ..notice(id, channel, &text, run_id)
    };
    messages::insert(tx, message)?;
    Ok(())
}

/// A notice from forge, with the factory's trust and about no approval.
fn notice<'a>(
    id: &'a str,
    channel: &'a str,
    text: &'a str,
    run_id: Option<&'a str>,
) -> NewMessage<'a> {
    NewMessage {
        id,
        channel,
        author: "forge",
        author_kind: "forge",
        trust: "factory",
        text,
        run_id,
        reply: None,
        visibility: forge_core::chat::Visibility::All,
        approval: None,
    }
}
