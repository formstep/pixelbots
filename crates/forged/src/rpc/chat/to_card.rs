//! Your message to a card's own bot (spec §6.2): one in a chat goes to the
//! card if it starts or continues the work there, and on the card its bot's
//! work starts as any does ([`crate::board`]). What came of it is said in
//! Forge's words where no run says it.

use crate::board::{Held, Starter, Work, own_bot};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::redaction;
use crate::rpc::Failure;
use crate::runs::Planned;
use forge_core::Slug;
use forge_core::chat::{Asked, Place, card_refs, mentions};
use forge_core::config::Factory;
use forge_store::messages::Message;
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, Tx, approvals, cards};
use std::sync::Arc;

/// What starts cards for your message, with the factory as it is now.
pub(super) async fn starter(daemon: &Daemon, host: &FactoryHost) -> Result<Arc<Starter>, Failure> {
    let secrets = redaction::for_factory(daemon, host).await;
    let starter = Starter::new(daemon, host, secrets).map_err(Failure::conflict)?;
    Ok(Arc::new(starter))
}

/// Where your message goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Goes {
    pub place: String,
    /// The card it names whose bot it asks, and why the run that answers in
    /// the chat can't be that card's.
    pub not_as: Option<(i64, String)>,
}

impl Goes {
    pub(super) fn to(place: &str) -> Self {
        Self {
            place: place.to_string(),
            not_as: None,
        }
    }
}

/// Where `text`, which you wrote in the place `channel` and which asks whom `asked`
/// says, goes: from a chat to the card it names, if it names one and that
/// card's bot and no other, and the card can be worked or is at work. What
/// you write on a card stays there, whichever others it names.
pub(super) async fn goes(
    host: &FactoryHost,
    starter: &Arc<Starter>,
    factory: &Factory,
    (channel, text): (&str, &str),
    asked: &Asked,
) -> Result<Goes, Failure> {
    let stays = Goes::to(channel);
    if Place::card_of(channel).is_some() {
        return Ok(stays);
    }
    let (Some(bot), &[number]) = (only_named(factory, channel, text, asked), &*card_refs(text))
    else {
        return Ok(stays);
    };
    Ok(match would(host, starter, number, bot).await? {
        Some(Ok(_) | Err(Held::Going(_))) => Goes::to(&Place::Card(number).to_string()),
        Some(Err(Held::Cannot(why))) => Goes {
            not_as: Some((number, why)),
            ..stays
        },
        None => stays,
    })
}

/// What your message to `bot` on card `number` would start now, as
/// [`Starter::would`] says it; `None` if it isn't that bot's card.
pub(super) async fn would(
    host: &FactoryHost,
    starter: &Arc<Starter>,
    number: i64,
    bot: &str,
) -> Result<Option<Result<Option<Slug>, Held>>, StoreError> {
    let (bot, starter) = (bot.to_string(), Arc::clone(starter));
    let read = move |c: &Connection| {
        let card = cards::get(c, number)?;
        let own = card.as_ref().and_then(|c| Some((c, own_bot(c, &bot)?)));
        own.map(|(card, bot)| starter.would(c, card, bot))
            .transpose()
    };
    host.store.read(read).await
}

/// The one bot `text` names, by its name or by standing in its chat; not one
/// that only answers there what's for nobody.
fn only_named<'a>(
    factory: &Factory,
    channel: &str,
    text: &str,
    asked: &'a Asked,
) -> Option<&'a str> {
    let [bot] = asked.bots.as_slice() else {
        return None;
    };
    let alone = asked.roll_call.is_empty() && asked.unknown.is_empty();
    let called = |name: &String| {
        let called = factory.team().called(name, |_| false);
        called.is_some_and(|id| id.as_str() == bot)
    };
    let named = Place::read(channel) == Some(Place::Bot(bot)) || mentions(text).iter().any(called);
    (alone && named).then_some(bot)
}

/// What came of your message besides being written down.
#[derive(Debug, Default)]
pub(in crate::rpc) struct Came {
    pub runs: Vec<Run>,
    /// What no run says, in Forge's words.
    pub note: Option<String>,
}

impl Came {
    /// What `planned` comes to, in `tx`, for your `message`: work on the card
    /// it's written on if that's its bot's, or a run that answers.
    pub(super) fn of(
        &mut self,
        tx: &mut Tx<'_>,
        starter: Option<&Starter>,
        planned: &Planned,
        (message, not_as): (&Message, Option<&(i64, String)>),
    ) -> Result<(), StoreError> {
        let not_as = not_as.map(|(card, why)| (*card, why.as_str()));
        let (Some(starter), Some(card)) = (starter, Place::card_of(&message.channel)) else {
            self.runs.push(planned.start_in(tx, not_as)?);
            return Ok(());
        };
        match starter.ask(tx, card, planned.bot(), message)? {
            None => {
                // The lead answers on a card that no bot has: what names
                // nobody says there too that the card isn't done.
                if mentions(&message.text).is_empty() {
                    approvals::not_done(tx, card)?;
                }
                self.runs.push(planned.start_in(tx, None)?);
            }
            Some(Ok(Work::Run(run))) => self.runs.push(run),
            Some(Ok(Work::Workflow(run))) => {
                self.note = Some(works(&run.workflow, card));
            }
            Some(Err(Held::Going(why))) => self.note = Some(waits(planned.bot(), card, &why)),
            Some(Err(Held::Cannot(why))) => {
                self.runs.push(planned.start_in(tx, Some((card, &why)))?);
            }
        }
        Ok(())
    }
}

/// That a workflow works on the card now, and not one run you can follow.
pub(super) fn works(workflow: &str, card: i64) -> String {
    format!("workflow `{workflow}` works on #{card}")
}

/// That your message is kept on the card and starts nothing beside its work.
pub(super) fn waits(bot: &str, card: i64, why: &str) -> String {
    format!("it waits on #{card}: {why}, and {bot} reads it when that ends")
}
