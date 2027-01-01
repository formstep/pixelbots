//! `channel.*` and `bot.list`: reading and writing in the lead's chat, in
//! projects and on cards. A chat with a single bot takes nothing any more
//! (ADR 51), and what was said there is still read.
//!
//! Your message starts one run per @mentioned bot and a roll call of the
//! chat's other bots for `@all`. When nobody is mentioned, the factory's
//! lead answers, and on a card its bot, once its work has begun
//! ([`answers_on_card`]; spec §6.2). A card's own bot asked works on the
//! card ([`to_card`]). Mentions written by bots never start runs. A message
//! that's only a stop ends runs instead (`runs::stops`).

mod to_card;

use super::board::missing;
use super::{
    Failure, admitting, ask_ended, host, message_info, run_standing, run_summary, standing, wire,
};
use crate::board::{self, Held, Starter};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::redaction;
use crate::runs::stops::Going;
use crate::runs::{Planned, Start};
use forge_core::Slug;
use forge_core::approval::Notice;
use forge_core::authz::Authorization;
use forge_core::caller::Caller;
use forge_core::chat::{
    Chat, LEAD_CHAT, Place, Stop, Visibility, Writer, answers_on_card, asked, mentions, stop,
};
use forge_core::config::Factory;
use forge_core::permissions::{BotsRule, ProjectsRule};
use forge_core::run::{RunMode, RunStatus};
use forge_core::standing::Standing;
use forge_proto::{
    BotInfo, BotStatus, Face, FactoryParams, HistoryParams, MessageInfo, MessageShareParams,
    PlannedRun, PostParams, PostPreview, PostResult, RunSummary, ShellRecordParams, code,
};
use forge_store::approvals;
use forge_store::cards::{self, Card};
use forge_store::messages::{self, Message, NewMessage};
use forge_store::projects::Projects;
use forge_store::{StoreError, Tx};
use std::path::Path;
use std::sync::Arc;
use to_card::{Came, Goes, goes, starter};

/// The longest message you can post, in characters.
const MAX_MESSAGE: usize = 100_000;

pub async fn history(daemon: &Daemon, p: HistoryParams) -> Result<Vec<MessageInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.min(500);
    // Read as it's named where the factory can't say who leads it.
    let channel = match host.loaded() {
        Ok(loaded) => as_kept(&loaded.factory, p.channel),
        Err(_) => p.channel,
    };
    let (found, ended) = host
        .store
        .read(move |c| {
            let found = messages::history(c, &channel, p.before, limit)?;
            let asks: Vec<i64> = found.iter().filter_map(ask_of).collect();
            let ended = approvals::ended_of(c, &asks)?;
            Ok((found, ended))
        })
        .await?;
    let told = |message: Message| {
        let ended = ask_of(&message).and_then(|ask| ended.get(&ask).copied());
        MessageInfo {
            ended: ended.map(ask_ended),
            ..message_info(message)
        }
    };
    Ok(found.into_iter().map(told).collect())
}

/// The ask a notice is about, if `message` is one.
fn ask_of(message: &Message) -> Option<i64> {
    message.approval.as_ref().map(Notice::id)
}

/// The place `name` by the one name it's kept under: the lead's own chat is
/// the lead's chat (ADR 50).
fn as_kept(factory: &Factory, name: String) -> String {
    match factory.team().place(&name) {
        Some(Place::Lead) => LEAD_CHAT.to_string(),
        Some(Place::Project(_) | Place::Card(_) | Place::Bot(_)) | None => name,
    }
}

/// Post what you wrote on `by`. A phone's `:model` line is refused, whatever
/// it says: it changes what bots run with, and is no message.
pub async fn post(daemon: &Arc<Daemon>, p: PostParams, by: Caller) -> Result<PostResult, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = crate::rpc::loaded(&host)?;
    let text = words(&p.text)?;
    renamed_mentions(&host, &text).await?;
    let projects = host.projects();
    let channel = as_kept(&loaded.factory, p.channel);
    let on = place(&host, &loaded.factory, &projects, &channel).await?;
    if crate::models::command(&text) {
        let _files = host.factory_file.lock().await;
        renamed_mentions(&host, &text).await?;
        if host
            .store
            .read(forge_store::renamed_bots::pending)
            .await?
            .is_some()
        {
            return Err(Failure::conflict(
                "a bot rename is unfinished; restart forged to finish it",
            ));
        }
        let loaded = crate::rpc::loaded(&host)?;
        if by.phone().is_some() {
            return Err(Failure::new(
                code::FORBIDDEN,
                "a phone can't choose a model; do that on the Mac",
            ));
        }
        let status = if let Some(status) =
            crate::models::bot_command(daemon, &host.id, &loaded.factory, &text)
                .await
                .map_err(|e| Failure::invalid(e.to_string()))?
        {
            status
        } else {
            let change = (text != ":model").then_some(text.as_str());
            let choice = crate::models::choice(daemon, &host.id, change)
                .await
                .map_err(|e| Failure::invalid(e.to_string()))?;
            let label = choice.unwrap_or_else(|| {
                format!(
                    "factory defaults ({})",
                    loaded
                        .factory
                        .forge
                        .defaults
                        .model
                        .as_deref()
                        .unwrap_or("Claude default")
                )
            });
            let saved = if change.is_some() { " · saved" } else { "" };
            crate::models::Status {
                history: format!(":model · {label}{saved}"),
                note: format!(":model · {label} · {}", crate::models::HELP),
            }
        };
        let new = Posted {
            channel: &channel,
            text: &status.history,
            from: Origin::You(Caller::Mac),
        };
        let (message, _, _) = publish(daemon, &host, Said::new(daemon, &host, new, &[])?).await?;
        return Ok(PostResult {
            message: message_info(message),
            runs: vec![],
            note: Some(status.note),
            unknown_mentions: vec![],
        });
    }
    let mut new = Posted {
        channel: &channel,
        text: &text,
        from: Origin::You(by),
    };
    let you = |m: &str| daemon.me.is(m, |_| false);
    if let Some(whom) = stop(&loaded.factory, &text, you) {
        return Ok(PostResult {
            message: message_info(stop_runs(daemon, &host, new, whom).await?),
            runs: Vec::new(),
            note: None,
            unknown_mentions: Vec::new(),
        });
    }
    let asked = asked(&loaded.factory, &text, on.you_write(&loaded.factory), you);
    let starter = starter(daemon, &host).await?;
    let written = (channel.as_str(), text.as_str());
    let Goes { place, not_as } = goes(&host, &starter, &loaded.factory, written, &asked).await?;
    new.channel = &place;
    let targets: Vec<_> = asked.runs().collect();
    let said = Said {
        starter: Some(starter),
        not_as,
        ..Said::new(daemon, &host, new, &targets)?
    };
    let (message, runs, note) = publish(daemon, &host, said).await?;
    Ok(PostResult {
        message: message_info(message),
        runs,
        note,
        unknown_mentions: asked.unknown,
    })
}

/// An old @ name never silently forwards work to the renamed bot.
async fn renamed_mentions(host: &FactoryHost, text: &str) -> Result<(), Failure> {
    let named = mentions(text);
    let renamed = host.store.read(forge_store::renamed_bots::all).await?;
    for (old, new) in renamed {
        if named
            .iter()
            .any(|name| name.eq_ignore_ascii_case(old.as_str()))
        {
            return Err(Failure::conflict(format!(
                "`{old}` is now called `{new}`; use @{new}"
            )));
        }
    }
    Ok(())
}

/// What you wrote, if it's something and not too long.
fn words(text: &str) -> Result<String, Failure> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Failure::invalid("the message is empty"));
    }
    if text.chars().count() > MAX_MESSAGE {
        return Err(Failure::invalid("the message is too long"));
    }
    Ok(text.to_string())
}

/// `text`, which you write on card `number` for `bot` to work on with, ready
/// to be written: that bot reads it, whomever else it names.
pub(super) fn to_work_on(
    daemon: &Daemon,
    host: &FactoryHost,
    starter: Arc<Starter>,
    (number, bot, text): (i64, &str, &str),
) -> Result<Said, Failure> {
    let place = Place::Card(number).to_string();
    let new = Posted {
        channel: &place,
        text: &words(text)?,
        from: Origin::You(Caller::Mac),
    };
    Ok(Said {
        starter: Some(starter),
        ..Said::new(daemon, host, new, &[(bot, RunMode::Interactive)])?
    })
}

/// A place there is, to write in.
#[derive(Debug)]
pub(super) enum There<'a> {
    Chat(Chat<'a>),
    Card(Box<Card>),
}

impl There<'_> {
    /// You, writing there.
    fn you_write<'a>(&'a self, factory: &'a Factory) -> Writer<'a> {
        match self {
            Self::Chat(chat) => Writer::YouIn(*chat),
            Self::Card(card) => {
                let answers = answers_on_card(factory, card.column, card.assignee.as_ref());
                Writer::YouOnCard(answers.map(Slug::as_str))
            }
        }
    }
}

/// The place `name` names, or a refusal if there is none: whether there is
/// such a card or project is the store's to say, and a bot the factory's.
pub(super) async fn place<'a>(
    host: &FactoryHost,
    factory: &Factory,
    projects: &'a Projects,
    name: &'a str,
) -> Result<There<'a>, Failure> {
    let Some(number) = Place::card_of(name) else {
        return chat(factory, projects, name).map(There::Chat);
    };
    let card = host.store.read(move |c| cards::get(c, number)).await?;
    let card = card.ok_or_else(|| missing(wire(number)))?;
    Ok(There::Card(Box::new(card)))
}

/// The chat `name` names, if there is one; a bot's own isn't any more, and
/// the refusal says where you reach the bot.
fn chat<'a>(factory: &Factory, projects: &'a Projects, name: &'a str) -> Result<Chat<'a>, Failure> {
    projects.chat(name).ok_or_else(|| match Place::read(name) {
        Some(Place::Project(project)) => super::projects::missing(project),
        Some(Place::Bot(bot)) if factory.bots.contains_key(bot) => Failure::invalid(format!(
            "chats with single bots are over: write to `@{bot}` in the factory's chat, in a \
             project or on a card"
        )),
        _ => {
            let name = forge_core::text::shown(name);
            Failure::not_found(format!("there's no chat `{name}`"))
        }
    })
}

/// A message of yours to store.
#[derive(Clone, Copy)]
struct Posted<'a> {
    channel: &'a str,
    text: &'a str,
    from: Origin,
}

/// What a message of yours is: words you wrote, and where, or a command you
/// ran with what it printed.
#[derive(Clone, Copy)]
enum Origin {
    You(Caller),
    Shell,
}

impl Origin {
    /// A command runs on the Mac alone.
    fn by(self) -> Caller {
        match self {
            Self::You(by) => by,
            Self::Shell => Caller::Mac,
        }
    }

    fn author_kind(self) -> &'static str {
        match self {
            Self::You(_) => "you",
            Self::Shell => "shell",
        }
    }

    /// What a program printed is a log, whoever ran it (spec §16.1).
    fn trust(self) -> &'static str {
        match self {
            Self::You(_) => "you",
            Self::Shell => "external",
        }
    }

    /// Bots see shell output once you share it.
    fn visibility(self) -> Visibility {
        match self {
            Self::You(_) => Visibility::All,
            Self::Shell => Visibility::Humans,
        }
    }
}

/// Store a message of yours and start what it asks for, with your
/// authorization (spec §7.5), in one transaction; and how each of its runs
/// started, and what else came of it.
async fn publish(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    said: Said,
) -> Result<(messages::Message, Vec<RunSummary>, Option<String>), Failure> {
    let (message, came) = host
        .write(daemon.now_ms(), move |tx| said.write(tx))
        .await?;
    let runs = came.runs.iter().map(run_summary).collect();
    board::drive(daemon, host, came.runs);
    Ok((message, runs, came.note))
}

/// Store a message of yours that's only a stop, and end the runs that are
/// going on where it's written as it's stored (spec §6.2).
async fn stop_runs(
    daemon: &Daemon,
    host: &FactoryHost,
    new: Posted<'_>,
    whom: Stop,
) -> Result<messages::Message, Failure> {
    let (said, by) = (Said::new(daemon, host, new, &[])?, new.from.by());
    let (message, going) = host
        .write(daemon.now_ms(), move |tx| {
            let (message, _) = said.write(tx)?;
            let going = Going::of(tx.conn(), &message.channel, &whom, by)?;
            Ok((message, going))
        })
        .await?;
    let stopped = going.stop(daemon, host).await;
    stopped.map_err(Failure::half_done)?;
    Ok(message)
}

/// A message of yours with the runs it starts, ready to be made in one
/// transaction: the message and its runs are kept, or none of them.
pub(super) struct Said {
    id: String,
    channel: String,
    text: String,
    from: Origin,
    runs: Vec<Planned>,
    /// What starts the card's work, if it's written on one.
    starter: Option<Arc<Starter>>,
    not_as: Option<(i64, String)>,
}

impl Said {
    fn new(
        daemon: &Daemon,
        host: &FactoryHost,
        new: Posted<'_>,
        targets: &[(&str, RunMode)],
    ) -> Result<Self, Failure> {
        let id = daemon.ids.new_uuid().to_string();
        let runs = targets
            .iter()
            .map(|&(bot, mode)| {
                let start = Start {
                    bot,
                    mode,
                    channel: new.channel,
                    message: &id,
                    authorization: Authorization::YouConfirmed,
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
            starter: None,
            not_as: None,
        })
    }

    /// Make the message and what it starts in `tx`; [`board::drive`] the
    /// runs once it commits.
    pub(super) fn write(&self, tx: &mut Tx<'_>) -> Result<(messages::Message, Came), StoreError> {
        let new = NewMessage {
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
        };
        let by = self.from.by();
        let message = messages::insert_from(tx, new, by)?;
        let mut came = Came::default();
        for planned in &self.runs {
            let asked = (&message, by, self.not_as.as_ref());
            came.of(tx, self.starter.as_deref(), planned, asked)?;
        }
        if !self.runs.is_empty() && forge_store::pause::paused_at(tx.conn())?.is_some() {
            let text = "Everything is paused. Bots answer when you resume.";
            crate::host::post_notice(tx, &format!("pause-{}", self.id), &self.channel, text, None)?;
            came.note = Some(text.into());
        }
        Ok((message, came))
    }
}

/// The most of a shell command's output kept: its start and its end.
const SHELL_HEAD: usize = 48 * 1024;
const SHELL_TAIL: usize = 16 * 1024;

/// Record a command you ran with `!` (spec §6.5): it starts nothing, and is
/// hidden from bots until you share it. A card takes none: what's on it is
/// what somebody said of it. Secrets are removed from it first (spec §16.2).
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
    let projects = host.projects();
    let channel = as_kept(&loaded.factory, p.channel);
    chat(&loaded.factory, &projects, &channel)?;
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
    let new = Posted {
        channel: &channel,
        text: &text,
        from: Origin::Shell,
    };
    let said = Said::new(daemon, &host, new, &[])?;
    let (message, runs, note) = publish(daemon, &host, said).await?;
    Ok(PostResult {
        message: message_info(message),
        runs,
        note,
        unknown_mentions: Vec::new(),
    })
}

/// Share shell output with the chat's bots. It starts nothing: they see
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

/// Where `post` would put a message and what it would start, so you can
/// confirm it (spec §6.2).
pub async fn preview(daemon: &Daemon, p: &PostParams) -> Result<PostPreview, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    renamed_mentions(&host, &p.text).await?;
    let loaded = crate::rpc::loaded(&host)?;
    let f = &loaded.factory;
    let projects = host.projects();
    let channel = as_kept(f, p.channel.clone());
    let on = place(&host, f, &projects, &channel).await?;
    let you = |m: &str| daemon.me.is(m, |_| false);
    // Settings reads the canonical command without posting it. A daemon
    // without this capability returns no command, so clients disable saving.
    let model = crate::models::command(&p.text);
    if model || stop(f, &p.text, you).is_some() {
        let note = if model && p.text.trim() == ":model" {
            let choice = crate::models::choice(daemon, &host.id, None)
                .await
                .map_err(|e| Failure::internal(e.to_string()))?;
            Some(crate::models::selection(choice.as_deref()))
        } else {
            None
        };
        return Ok(PostPreview {
            mentioned: false,
            channel,
            runs: Vec::new(),
            note,
            unknown_mentions: Vec::new(),
        });
    }
    let asked = asked(f, &p.text, on.you_write(f), you);
    let starter = starter(daemon, &host).await?;
    let to = goes(&host, &starter, f, (&channel, &p.text), &asked).await?;
    // A message that mentions only you is one with no mention: nothing to
    // confirm.
    let mentioned = mentions(&p.text)
        .iter()
        .any(|m| f.bots.contains_key(m.as_str()) || !you(m));
    let mut preview = PostPreview {
        mentioned,
        channel: to.place,
        runs: Vec::new(),
        note: None,
        unknown_mentions: Vec::new(),
    };
    let (places, place) = (host.workplaces(), preview.channel.clone());
    let main = places.projects().main().name.to_string();
    let read = move |c: &forge_store::Connection| places.asked_in(c, &place);
    let project = Some(host.store.read(read).await?).filter(|project| *project != main);
    for (bot, _) in asked.runs() {
        plan(
            (daemon, &host),
            &starter,
            (f, bot),
            project.as_ref(),
            &mut preview,
        )
        .await?;
    }
    preview.unknown_mentions = asked.unknown;
    Ok(preview)
}

/// Add to `preview` what asking `bot` with your message comes to: a run,
/// with its model, or the work on the card it's written on. `project` is
/// said if it isn't the main one.
async fn plan(
    (daemon, host): (&Daemon, &FactoryHost),
    starter: &Arc<Starter>,
    (factory, bot): (&Factory, &str),
    project: Option<&String>,
    preview: &mut PostPreview,
) -> Result<(), Failure> {
    let mut card = None;
    if let Some(number) = Place::card_of(&preview.channel) {
        match to_card::would(host, starter, number, bot).await? {
            Some(Ok(workflow)) => {
                card = Some(wire(number));
                preview.note = workflow.map(|w| to_card::works(w.as_str(), number));
            }
            Some(Err(Held::Going(why))) => {
                preview.note = Some(to_card::waits(bot, number, &why));
                return Ok(());
            }
            Some(Err(Held::Cannot(_))) | None => {}
        }
    }
    let selected = crate::models::for_run(daemon, &host.id, bot)
        .await
        .map_err(|e| Failure::internal(e.to_string()))?;
    let model = selected.or_else(|| {
        factory
            .bots
            .get(bot)
            .and_then(|bot| crate::context::model(factory, bot))
    });
    preview.runs.push(PlannedRun {
        bot: bot.to_string(),
        model,
        card,
        project: project.cloned(),
    });
    Ok(())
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
            let stands = current.map(run_standing);
            let face = loaded.face(&b.config.bot.id);
            BotInfo {
                id: id.to_string(),
                name: b.config.bot.name.clone(),
                description: b.config.bot.description.clone(),
                face: Face {
                    shape: face.shape,
                    hue: face.hue,
                },
                status: bot_status(stands),
                standing: stands.map(standing),
                run: current.map(|r| wire(r.number)),
                card: current.and_then(|r| r.card).map(wire),
                notes: notes
                    .iter()
                    .find_map(|(to, n)| (to == id).then_some(*n))
                    .unwrap_or(0),
                proposes_projects: b.config.permissions.projects == ProjectsRule::Ask,
                proposes_bots: b.config.permissions.bots == BotsRule::Ask,
            }
        })
        .collect())
}

/// The status of a bot whose newest open run stands so, for a client at
/// protocol 33, which can't read how it stands.
fn bot_status(stands: Option<Standing>) -> BotStatus {
    match stands {
        None => BotStatus::Idle,
        Some(Standing::Queued) => BotStatus::Queued,
        Some(Standing::Working) => BotStatus::Running,
        Some(Standing::Interrupted) => BotStatus::Interrupted,
        Some(_) => BotStatus::Waiting,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::forged_with_factory;

    /// An old message can outlast its ask: it's still read, and nothing is
    /// made up of how the ask ended.
    #[tokio::test]
    async fn a_notice_whose_ask_is_gone_is_read_and_says_nothing_of_it() {
        let (_home, daemon, host) = forged_with_factory().await;
        let left = host.write(1, |tx| {
            let new = NewMessage {
                id: "m1",
                channel: LEAD_CHAT,
                author: "forge",
                author_kind: "forge",
                trust: "factory",
                text: "You allowed `ls` once.",
                run_id: None,
                reply: None,
                visibility: Visibility::All,
                approval: Some(&Notice::Answers { id: 404 }),
            };
            messages::insert(tx, new)
        });
        left.await.expect("written");
        let asked = HistoryParams {
            factory: None,
            channel: LEAD_CHAT.into(),
            before: None,
            limit: 10,
        };
        let read = history(&daemon, asked).await;
        let read = read.map_err(|refused| refused.into_rpc().message);
        let read = read.expect("it's read");
        let about = read.last().and_then(|m| m.approval.clone());
        assert_eq!(
            about,
            Some(forge_proto::ApprovalNotice::Answers { id: 404 })
        );
        assert_eq!(read.last().and_then(|m| m.ended), None);
    }

    /// A channel of before that has messages is no place to write in until
    /// a project is made under its name.
    #[tokio::test]
    async fn a_place_is_the_leads_chat_a_project_or_a_card_that_there_is() {
        let (_home, _daemon, host) = forged_with_factory().await;
        let left = host.write(1, |tx| {
            forge_store::channels::ensure(tx, "retro", "factory")
        });
        left.await.expect("written");
        let loaded = host.loaded().expect("it loads");
        let projects = host.projects();
        let main = projects.main().name.to_string();
        for (name, why) in [
            ("all", None),
            (main.as_str(), None),
            (
                "@developer",
                Some(
                    "chats with single bots are over: write to `@developer` in the factory's \
                     chat, in a project or on a card",
                ),
            ),
            ("@ghost", Some("there's no chat `@ghost`")),
            ("retro", Some("there's no project `retro`; ")),
            ("#7", Some("there's no card #7")),
            ("../x", Some("there's no chat `../x`")),
        ] {
            let found = place(&host, &loaded.factory, &projects, name).await;
            let said = found.err().map(|refused| refused.into_rpc().message);
            let as_expected = match (&said, why) {
                (Some(said), Some(why)) => said.contains(why),
                (None, None) => true,
                _ => false,
            };
            assert!(as_expected, "{name}: {said:?}");
        }
    }
}
