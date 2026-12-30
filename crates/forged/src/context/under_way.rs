//! What else a bot has under way, told to a run of it as it starts (spec
//! §5.2): its other runs that haven't ended, so that it can say what it's
//! working on. Only the lead is told of other bots' ([`super::overview`]).
//!
//! It's of the run's own project alone: chats and cards stay in theirs (ADR
//! 52). Reading it taints nobody, as with the overview.

use super::telling::{Outside, Telling, on, stands};
use super::whereabouts;
use crate::host::FactoryHost;
use crate::runs::trust;
use forge_core::chat::Place;
use forge_core::conversation::ChatMessage;
use forge_core::redact::Redactor;
use forge_core::run::RunMode;
use forge_store::cards::{self, Card};
use forge_store::projects::Scope;
use forge_store::runs::{self, Run};
use forge_store::{Connection, StoreError};

/// The most runs told.
const MAX_RUNS: usize = 5;

/// How it begins.
const OPENING: &str = "forge: You have other runs besides this one, as things stood when this \
    run started. They're your work too: say so if you're asked what you're working on.";

/// What `run` is told of its bot's other runs at `now_ms`, without
/// `secrets`; `None` if there are none. A roll call isn't told: it has its
/// bot's work already ([`super::at_work`]), and one that nobody asked for is
/// about something else.
pub async fn opening(
    host: &FactoryHost,
    run: &Run,
    now_ms: i64,
    secrets: &Redactor,
) -> Result<Option<ChatMessage>, StoreError> {
    if run.mode == RunMode::RollCall {
        return Ok(None);
    }
    let reader = run.clone();
    let others = host.store.read(move |c| Others::of(c, &reader)).await?;
    if others.all == 0 {
        return Ok(None);
    }
    let telling = Telling::new(now_ms, secrets, Outside::LeftOut);
    let told = others.tell(&run.project, telling);
    Ok(Some(ChatMessage::user(format!("{OPENING}\n{told}"))))
}

/// Whether `message` is what [`opening`] gave a run.
pub fn is_opening(message: &ChatMessage) -> bool {
    message.content.starts_with(OPENING)
}

/// A bot's other runs.
struct Others {
    /// The newest, each with the card it's on.
    shown: Vec<(Run, Option<Card>)>,
    all: usize,
}

impl Others {
    /// Those of the bot of `reader` in its project.
    fn of(conn: &Connection, reader: &Run) -> Result<Self, StoreError> {
        let mut going = runs::going_of(conn, &reader.bot, Scope::Project(&reader.project))?;
        going.retain(|run| run.id != reader.id);
        let all = going.len();
        going.truncate(MAX_RUNS);
        let with_card = |run: Run| {
            // Its channel alone doesn't say: a card's run from before cards
            // had their own talk talks in a chat, and may still wait there.
            let card = run.card.or_else(|| Place::card_of(&run.channel));
            let card = card.map(|number| cards::get(conn, number)).transpose()?;
            Ok((run, card.flatten()))
        };
        let shown = going.into_iter().map(with_card);
        Ok(Self {
            shown: shown.collect::<Result<_, StoreError>>()?,
            all,
        })
    }

    fn tell(&self, project: &str, mut telling: Telling<'_>) -> String {
        let lines = self.shown.iter().map(|(run, card)| {
            let place = match run.card {
                Some(card) => on(Some(card)),
                None => format!(" {}", whereabouts(&run.channel)),
            };
            let how = stands(run);
            let since = telling.ago(run.created_at_ms);
            // Whoever wrote a title, it isn't Forge's words.
            let left_out = card.as_ref().map_or("", |card| {
                let what = format!("title of card #{}", card.number);
                telling.wrote(&what, &card.title, trust::of_cards([card]).pop())
            });
            format!(
                "run #{}{place} {how}; it was asked {since}{left_out}",
                run.number
            )
        });
        let lines = lines.collect();
        let of = format!("Your other runs in the project `{project}`");
        telling.newest(&of, lines, self.all);
        telling.told().0
    }
}

#[cfg(test)]
mod tests;
