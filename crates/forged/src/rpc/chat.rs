//! `channel.*` and `bot.list`: reading and posting in channels, in bot chats
//! and on cards.
//!
//! Your message starts one run per @mentioned bot and a roll call of the
//! channel's other bots for `@all`. When nobody is mentioned, the channel's
//! default bot answers, or the factory's lead where it has none, in a bot
//! chat the bot itself, and on a card its bot, once its work has begun
//! ([`answers_on_card`]; spec §6.2). Mentions written by bots never start
//! runs. A message that's only a stop ends runs instead (`runs::stops`).

use super::board::missing;
use super::{Failure, admitting, host, message_info, run_summary, wire};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::redaction;
use crate::runs::stops::Going;
use crate::runs::{self, Planned, Start};
use forge_core::Slug;
use forge_core::authz::Authorization;
use forge_core::chat::{
    Place, Stop, Visibility, Writer, answers_on_card, asked, bot_chat, card_refs, mentions, stop,
};
use forge_core::config::Factory;
use forge_core::run::{RunMode, RunStatus, WaitReason};
use forge_proto::{
    BotInfo, BotStatus, ChannelInfo, FactoryParams, HistoryParams, MessageInfo, MessageShareParams,
    PlannedRun, PostParams, PostPreview, PostResult, ShellRecordParams,
};
use forge_store::cards::{self, Card};
use forge_store::messages::{self, NewMessage};
use forge_store::runs::Run;
use forge_store::{StoreError, Tx};
use std::path::Path;
use std::sync::Arc;

/// The longest message you can post, in characters.
const MAX_MESSAGE: usize = 100_000;

pub fn channels(daemon: &Daemon, p: &FactoryParams) -> Result<Vec<ChannelInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = crate::rpc::loaded(&host)?;
    let f = &loaded.factory;
    let team = f.team();
    let shared = f
        .channels
        .iter()
        .map(|channel| super::channels::info(team, channel));
    let bot_chats = f.bots.keys().map(|b| ChannelInfo {
        name: bot_chat(b.as_str()),
        members: vec![b.to_string()],
        default_bot: Some(b.to_string()),
        instructions: None,
    });
    Ok(shared.chain(bot_chats).collect())
}

pub async fn history(daemon: &Daemon, p: HistoryParams) -> Result<Vec<MessageInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.min(500);
    let found = host
        .store
        .read(move |c| messages::history(c, &p.channel, p.before, limit))
        .await?;
    Ok(found.into_iter().map(message_info).collect())
}

pub async fn post(daemon: &Arc<Daemon>, p: PostParams) -> Result<PostResult, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = crate::rpc::loaded(&host)?;
    let text = p.text.trim().to_string();
    if text.is_empty() {
        return Err(Failure::invalid("the message is empty"));
    }
    if text.chars().count() > MAX_MESSAGE {
        return Err(Failure::invalid("the message is too long"));
    }
    let card = place(&host, &loaded.factory, &p.channel).await?;
    let new = Posted {
        channel: &p.channel,
        text: &text,
        from: Origin::You,
    };
    let you = |m: &str| daemon.me.is(m, |_| false);
    if let Some(whom) = stop(&loaded.factory, &p.channel, &text, you) {
        return Ok(PostResult {
            message: message_info(stop_runs(daemon, &host, new, whom).await?),
            runs: Vec::new(),
            unknown_mentions: Vec::new(),
        });
    }
    let by = you_write(&loaded.factory, &p.channel, card.as_ref());
    let asked = asked(&loaded.factory, &text, by, you);
    let targets: Vec<_> = asked.runs().collect();
    let (message, runs) = publish(daemon, &host, new, &targets).await?;
    Ok(PostResult {
        message: message_info(message),
        runs,
        unknown_mentions: asked.unknown,
    })
}

/// Refuse a name that's no place to write in, and give the card if it's a
/// card's: whether there is such a card is the board's to say, and a
/// channel or a bot's chat the factory's.
pub(super) async fn place(
    host: &FactoryHost,
    factory: &Factory,
    name: &str,
) -> Result<Option<Card>, Failure> {
    let Some(number) = Place::card_of(name) else {
        check_channel(factory, name)?;
        return Ok(None);
    };
    let card = host.store.read(move |c| cards::get(c, number)).await?;
    card.map(Some).ok_or_else(|| missing(wire(number)))
}

/// You, writing in `place`, which is `card` if it's one.
fn you_write<'a>(factory: &'a Factory, place: &'a str, card: Option<&Card>) -> Writer<'a> {
    card.map_or(Writer::YouIn(place), |card| {
        let answers = answers_on_card(factory, card.column, card.assignee.as_ref());
        Writer::YouOnCard(answers.map(Slug::as_str))
    })
}

/// The cards your message `text` is about, in order: the one `place` is,
/// then those it names.
fn about(place: &str, text: &str) -> Vec<i64> {
    let on = Place::card_of(place);
    let named = card_refs(text).into_iter().filter(|n| on != Some(*n));
    on.into_iter().chain(named).collect()
}

/// A message of yours to store.
#[derive(Clone, Copy)]
struct Posted<'a> {
    channel: &'a str,
    text: &'a str,
    from: Origin,
}

/// What a message of yours is: words you wrote, or a command you ran with
/// what it printed.
#[derive(Clone, Copy)]
enum Origin {
    You,
    /// Who sees it: bots only in a bot chat.
    Shell(Visibility),
}

impl Origin {
    fn author_kind(self) -> &'static str {
        match self {
            Self::You => "you",
            Self::Shell(_) => "shell",
        }
    }

    /// What a program printed is a log, whoever ran it (spec §16.1).
    fn trust(self) -> &'static str {
        match self {
            Self::You => "you",
            Self::Shell(_) => "external",
        }
    }

    fn visibility(self) -> Visibility {
        match self {
            Self::You => Visibility::All,
            Self::Shell(visibility) => visibility,
        }
    }
}

/// Store a message of yours and start a run for each of `targets`, with
/// your authorization (spec §7.5), in one transaction.
async fn publish(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    new: Posted<'_>,
    targets: &[(&str, RunMode)],
) -> Result<(messages::Message, Vec<forge_proto::RunSummary>), Failure> {
    let said = Said::new(daemon, host, new, targets)?;
    let (message, made) = host
        .write(daemon.now_ms(), move |tx| said.write(tx))
        .await?;
    Ok((message, drive(daemon, host, made)))
}

/// Store a message of yours that's only a stop, and end the runs that are
/// going on in its channel as it's stored (spec §6.2).
async fn stop_runs(
    daemon: &Daemon,
    host: &FactoryHost,
    new: Posted<'_>,
    whom: Stop,
) -> Result<messages::Message, Failure> {
    let said = Said::new(daemon, host, new, &[])?;
    let (message, going) = host
        .write(daemon.now_ms(), move |tx| {
            let (message, _) = said.write(tx)?;
            let going = Going::of(tx.conn(), &message.channel, &whom)?;
            Ok((message, going))
        })
        .await?;
    going.stop(daemon, host).await?;
    Ok(message)
}

/// A message of yours with the runs it starts, ready to be made in one
/// transaction: the message and its runs are kept, or none of them.
struct Said {
    id: String,
    channel: String,
    text: String,
    from: Origin,
    runs: Vec<Planned>,
}

impl Said {
    fn new(
        daemon: &Daemon,
        host: &FactoryHost,
        new: Posted<'_>,
        targets: &[(&str, RunMode)],
    ) -> Result<Self, Failure> {
        let id = daemon.ids.new_uuid().to_string();
        // Only what you typed names cards; shell output may say `#62` too.
        let cards = match new.from {
            Origin::You => about(new.channel, new.text),
            Origin::Shell(_) => Vec::new(),
        };
        let runs = targets
            .iter()
            .map(|&(bot, mode)| {
                let start = Start {
                    bot,
                    mode,
                    channel: new.channel,
                    trigger_message: Some(&id),
                    authorization: Authorization::YouConfirmed,
                    cards: &cards,
                    approved: None,
                };
                Planned::new(daemon, host, start)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            id,
            channel: new.channel.to_string(),
            text: new.text.to_string(),
            from: new.from,
            runs,
        })
    }

    /// Make the message and its runs in `tx`; [`drive`] the runs once it
    /// commits.
    fn write(&self, tx: &mut Tx<'_>) -> Result<(messages::Message, Vec<Run>), StoreError> {
        let message = messages::insert(
            tx,
            NewMessage {
                id: &self.id,
                channel: &self.channel,
                author: "you",
                author_kind: self.from.author_kind(),
                trust: self.from.trust(),
                text: &self.text,
                run_id: None,
                reply: None,
                visibility: self.from.visibility(),
                approval: None,
            },
        )?;
        let runs = self
            .runs
            .iter()
            .map(|p| p.start_in(tx))
            .collect::<Result<_, _>>()?;
        Ok((message, runs))
    }
}

/// Drive the runs a committed transaction made, and say how each started.
fn drive(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    made: Vec<Run>,
) -> Vec<forge_proto::RunSummary> {
    made.into_iter()
        .map(|run| {
            let summary = run_summary(&run);
            runs::spawn(Arc::clone(daemon), Arc::clone(host), run);
            summary
        })
        .collect()
}

/// The most of a shell command's output kept: its start and its end.
const SHELL_HEAD: usize = 48 * 1024;
const SHELL_TAIL: usize = 16 * 1024;

/// Record a command you ran with `!` (spec §6.5). In a bot's chat the bot
/// sees it and starts a run to react; in a channel it's hidden from bots
/// until you share it. A card takes none: what's on it is what somebody
/// said of it. Secrets are removed from it first (spec §16.2).
pub async fn shell_record(
    daemon: &Arc<Daemon>,
    p: ShellRecordParams,
) -> Result<PostResult, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = crate::rpc::loaded(&host)?;
    let command = p.command.trim();
    if command.is_empty() {
        return Err(Failure::invalid("the command is empty"));
    }
    check_channel(&loaded.factory, &p.channel)?;
    let ending = p
        .exit_code
        .map_or_else(|| "[killed]".to_string(), |c| format!("[exit code {c}]"));
    let output = keep_ends(p.output.trim_end());
    let text = if output.is_empty() {
        format!("$ {command}\n{ending}")
    } else {
        format!("$ {command}\n{output}\n{ending}")
    };
    let secrets = redaction::redactor(daemon, Some(Path::new(&p.cwd))).await;
    let text = secrets.redact(&text).into_owned();
    let (visibility, targets) = match Place::read(&p.channel) {
        Some(Place::Bot(bot)) => (Visibility::All, vec![(bot, RunMode::Interactive)]),
        _ => (Visibility::Humans, Vec::new()),
    };
    let new = Posted {
        channel: &p.channel,
        text: &text,
        from: Origin::Shell(visibility),
    };
    let (message, runs) = publish(daemon, &host, new, &targets).await?;
    Ok(PostResult {
        message: message_info(message),
        runs,
        unknown_mentions: Vec::new(),
    })
}

/// Share shell output with the channel's bots. It starts nothing: they see
/// it the next time they run there.
pub async fn share(daemon: &Daemon, p: MessageShareParams) -> Result<MessageInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let id = p.id.clone();
    let shared = host
        .write(daemon.now_ms(), move |tx| messages::share(tx, &id))
        .await?;
    Ok(message_info(shared))
}

/// The start and end of a long text, with how much was left out between.
fn keep_ends(text: &str) -> String {
    if text.len() <= SHELL_HEAD + SHELL_TAIL {
        return text.to_string();
    }
    let mut head = SHELL_HEAD;
    while !text.is_char_boundary(head) {
        head -= 1;
    }
    let mut tail = text.len() - SHELL_TAIL;
    while !text.is_char_boundary(tail) {
        tail += 1;
    }
    format!(
        "{}\n[… {} bytes not kept …]\n{}",
        &text[..head],
        tail - head,
        &text[tail..]
    )
}

/// Which runs `post` would start, so you can confirm them (spec §6.2),
/// and which card each would work.
pub async fn preview(daemon: &Daemon, p: &PostParams) -> Result<PostPreview, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = crate::rpc::loaded(&host)?;
    let f = &loaded.factory;
    let card = place(&host, f, &p.channel).await?;
    let you = |m: &str| daemon.me.is(m, |_| false);
    // A stop starts nothing: nothing to confirm.
    if stop(f, &p.channel, &p.text, you).is_some() {
        return Ok(PostPreview {
            mentioned: false,
            runs: Vec::new(),
            unknown_mentions: Vec::new(),
        });
    }
    let by = you_write(f, &p.channel, card.as_ref());
    let asked = asked(f, &p.text, by, you);
    // A message that mentions only you is one with no mention: nothing to
    // confirm.
    let mentioned = mentions(&p.text)
        .iter()
        .any(|m| f.bots.contains_key(m.as_str()) || !you(m));
    let targets: Vec<_> = asked.runs().collect();
    Ok(PostPreview {
        mentioned,
        runs: planned(&host, f, &targets, &about(&p.channel, &p.text)).await?,
        unknown_mentions: asked.unknown,
    })
}

/// The runs `targets` would be, as you confirm them (spec §6.2): each
/// bot's model, and the card of those it's `about` it would work.
async fn planned(
    host: &FactoryHost,
    factory: &Factory,
    targets: &[(&str, RunMode)],
    about: &[i64],
) -> Result<Vec<PlannedRun>, Failure> {
    let mut planned = Vec::with_capacity(targets.len());
    for &(id, mode) in targets {
        let would = runs::would_work(host, id, mode, about).await?;
        planned.push(PlannedRun {
            bot: id.to_string(),
            model: factory
                .bots
                .get(id)
                .and_then(|bot| crate::context::model(factory, bot)),
            card: would.card,
            project: would.project.map(|p| p.to_string()),
        });
    }
    Ok(planned)
}

pub async fn bots(daemon: &Daemon, p: FactoryParams) -> Result<Vec<BotInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = host.loaded().map_err(Failure::conflict)?;
    let (open, notes) = host
        .store
        .read(|c| {
            let open = forge_store::runs::with_status(
                c,
                &[
                    RunStatus::Queued,
                    RunStatus::Running,
                    RunStatus::Waiting,
                    RunStatus::Interrupted,
                ],
            )?;
            Ok((open, forge_store::notes::waiting_by_bot(c)?))
        })
        .await?;
    Ok(loaded
        .factory
        .bots
        .values()
        .map(|b| {
            let id = b.config.bot.id.as_str();
            // The newest open run decides the status shown, but for a roll
            // call's: that would hide the bot's own work (spec §17.2).
            let mut newest = open.iter().rev();
            let current = newest.find(|r| r.bot == id && r.mode != RunMode::RollCall);
            // A run waiting for another bot's answer is still at work.
            let status = current.map(|r| match (r.status, r.wait_reason) {
                (RunStatus::Waiting, Some(WaitReason::Question)) => RunStatus::Running,
                (status, _) => status,
            });
            BotInfo {
                id: id.to_string(),
                name: b.config.bot.name.clone(),
                description: b.config.bot.description.clone(),
                status: bot_status(status),
                run: current.and_then(|r| u64::try_from(r.number).ok()),
                notes: notes
                    .iter()
                    .find_map(|(to, n)| (to == id).then_some(*n))
                    .unwrap_or(0),
            }
        })
        .collect())
}

/// What a bot shows, from the status of its newest open run.
/// Ended, suspended and not-yet-confirmed runs leave the bot idle.
fn bot_status(run: Option<RunStatus>) -> BotStatus {
    match run {
        Some(RunStatus::Queued) => BotStatus::Queued,
        Some(RunStatus::Running) => BotStatus::Running,
        Some(RunStatus::Waiting) => BotStatus::Waiting,
        Some(RunStatus::Interrupted) => BotStatus::Interrupted,
        None
        | Some(
            RunStatus::Proposed
            | RunStatus::Completed
            | RunStatus::Failed
            | RunStatus::Cancelled
            | RunStatus::Rejected
            | RunStatus::Suspended,
        ) => BotStatus::Idle,
    }
}

fn check_channel(factory: &Factory, channel: &str) -> Result<(), Failure> {
    let exists = match Place::read(channel) {
        Some(Place::Bot(bot)) => factory.bots.contains_key(bot),
        Some(Place::Channel(name)) => factory.channel(name).is_some(),
        Some(Place::Card(_)) | None => false,
    };
    if exists {
        Ok(())
    } else {
        Err(Failure::not_found(format!(
            "there's no channel `{channel}`"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_is_one_of_the_factory_or_a_bots_chat() {
        let dir = forge_testkit::temp_factory();
        let f = forge_core::config::load_factory(dir.path()).unwrap();
        check_channel(&f, "@ghost").unwrap_err();
        check_channel(&f, "incidents").unwrap();
    }

    #[test]
    fn a_message_on_a_card_is_about_it_first_and_each_card_once() {
        assert_eq!(about("#80", "like #7, but #80 is worse"), [80, 7]);
        assert_eq!(about("all", "like #7, but #80 is worse"), [7, 80]);
    }
}
