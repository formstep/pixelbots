//! A run's conversation as it starts running: read back from its journal,
//! or, for a run a message in a chat started, made on its first start
//! from what its bot reads there (spec §6.2).
//!
//! What it reads is decided here: the message that asked it, however much was
//! written since; in a chat it's in or on the card it's asked on, the recent
//! ones too; the card it's asked on and those your message names; a bot's
//! request you approved, fenced as the bot's words; in a roll call, what
//! Forge knows of its bot's work; and for the factory's lead, how the whole
//! factory is ([`overview`]).
//! The memories and notes it's given with them are [`Opening`]'s. A run
//! queued with its opening ([`Opening::queue`]), as a card's own is, has a
//! journal from the start.

use super::opening::{Basis, Opening};
use super::{journal, trust};
use crate::context::{self, overview};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::redaction;
use forge_core::authz::Authorization;
use forge_core::chat::{Place, Visibility, card_refs};
use forge_core::config::{Bot, Factory};
use forge_core::conversation::{ChatMessage, Role};
use forge_core::run::{RunMode, RunStatus};
use forge_store::cards::{Authors, Card};
use forge_store::messages::{self, Message};
use forge_store::projects::Projects;
use forge_store::runs::{self, Run};
use forge_store::{Connection, StoreError, Tx, run_messages};
use std::sync::Arc;

/// The conversation `run` goes on from, with the run set running: its
/// journal, started now if it has none.
pub async fn start(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    loaded: &Arc<Loaded>,
) -> Result<Vec<ChatMessage>, StoreError> {
    let factory = &loaded.factory;
    let run_id = run.id.clone();
    let stored = host
        .store
        .read(move |c| run_messages::list(c, &run_id))
        .await?;
    if !stored.is_empty() {
        let mut conversation: Vec<ChatMessage> = stored
            .iter()
            .map(journal::to_chat)
            .collect::<Result<_, _>>()?;
        // One of the lead's queued with its seed is told how the factory is
        // as it starts.
        let begun = |m: &ChatMessage| m.role == Role::Assistant || overview::is_opening(m);
        let mut opening = None;
        if overview::leads(factory, run) && !conversation.iter().any(begun) {
            let secrets = redaction::for_factory(daemon, host).await;
            opening = overview::opening(daemon, host, factory, run, &secrets).await?;
        }
        let (run_id, added) = (run.id.clone(), opening.clone());
        host.write(daemon.now_ms(), move |tx| {
            if let Some(opening) = &added {
                journal::append(tx, &run_id, opening)?;
            }
            runs::set_status(tx, &run_id, RunStatus::Running, None, None)
        })
        .await?;
        conversation.extend(opening);
        return Ok(conversation);
    }
    let (asked, projects) = (run.clone(), host.projects());
    let reader = Reader {
        member: reads(factory, &projects, &run.bot, &run.channel),
        may_be_setup: run.authorization == Authorization::YouConfirmed
            && crate::setups::may_be_part(factory.team(), run),
    };
    let read = host
        .store
        .read(move |c| Read::of(c, &asked, reader))
        .await?;
    let secrets = redaction::for_factory(daemon, host).await;
    let overview = overview::opening(daemon, host, factory, run, &secrets).await?;
    let bot = loaded.bot(&run.bot)?;
    let mut first = read.first(run, &projects, bot, overview);
    if run.mode == RunMode::RollCall {
        let (id, now_ms) = (&bot.config.bot.id, daemon.now_ms());
        let known = context::at_work(host, factory, id, now_ms, &secrets).await?;
        let asked = context::roll_call(&run.channel, &known.text);
        first.after.push(ChatMessage::user(asked));
        first.sources.extend(known.sources);
    }
    let (run, loaded, you) = (run.clone(), Arc::clone(loaded), daemon.me.handle());
    host.write(daemon.now_ms(), move |tx| {
        let basis = Basis {
            factory: &loaded.factory,
            bot: loaded.bot(&run.bot)?,
            mode: run.mode,
            work: context::Work::on(&projects, &run.project, run.workspace),
            you: you.as_ref(),
            history: &first.history,
            request: &first.request,
            secrets: &secrets,
        };
        let opening = Opening::of(tx.conn(), &basis)?;
        first.open(tx, &run, opening)
    })
    .await
}

/// Whether `bot`, asked in `place`, reads what's said there: every bot what's
/// said on a card, and those in a chat what's said in it (spec §6.1). In one
/// it isn't in, it reads only what asked it.
fn reads(factory: &Factory, projects: &Projects, bot: &str, place: &str) -> bool {
    let is_in = |chat| factory.team().is_in(chat, bot);
    Place::card_of(place).is_some() || projects.chat(place).is_some_and(is_in)
}

/// What the store holds of what a run reads on its first start.
struct Read {
    /// The message that started it, if one did.
    trigger: Option<Message>,
    /// What it reads of its chat.
    history: Vec<Message>,
    /// The card it's asked on and those the message that started it names,
    /// each with who wrote its title and description.
    cards: Vec<(Card, Authors)>,
    /// Whether it goes on with its bot's open setup (ADR 23).
    in_setup: bool,
}

/// What the factory says of a run where it's asked.
#[derive(Clone, Copy)]
struct Reader {
    /// Whether its bot [`reads`] what's said there.
    member: bool,
    /// Whether it's your answer to its bot, which goes on with a setup of
    /// the bot's that's open.
    may_be_setup: bool,
}

impl Read {
    fn of(conn: &Connection, run: &Run, reader: Reader) -> Result<Self, StoreError> {
        let member = reader.member;
        let trigger = run
            .trigger_message
            .as_deref()
            .map(|id| messages::get(conn, id))
            .transpose()?
            .flatten();
        // What the bot reads of its chat (spec §6.2): the message that asked
        // it and, if it's in the chat, the recent ones. Your shell output
        // stays out until you share it (§6.5).
        let limit = context::HISTORY_LIMIT;
        let recent = match &trigger {
            // A roll call that starts late reads no other's answer.
            Some(called) if member && run.mode == RunMode::RollCall => {
                messages::for_bots_up_to(conn, &run.channel, called.seq, limit)?
            }
            _ if member => messages::for_bots(conn, &run.channel, limit)?,
            _ => Vec::new(),
        };
        let history = with_asking(asking(&run.channel, trigger.as_ref()), recent);
        let in_setup = reader.may_be_setup && crate::setups::open_for(conn, &run.bot)?;
        Ok(Self {
            cards: context::cards_about(conn, about(&run.channel, trigger.as_ref()))?,
            trigger,
            history,
            in_setup,
        })
    }

    /// What `run` of `bot` starts from besides what's in every opening: what
    /// it reads, what it's asked and, for the factory's lead, its `overview`.
    fn first(
        self,
        run: &Run,
        projects: &Projects,
        bot: &Bot,
        overview: Option<ChatMessage>,
    ) -> First {
        let Self {
            trigger,
            mut history,
            cards,
            in_setup,
        } = self;
        // A bot's request you approved is given fenced (below), and only
        // so: in the history too, it would read as the bot's plain words.
        let approved = run.authorization == Authorization::YouApproved;
        if approved {
            history.retain(|m| Some(&m.id) != run.trigger_message.as_ref());
        }
        // After what it reads: the card it's asked on and those your message
        // names, as they are now, journaled with the rest, so a resumed run
        // reads what it started from.
        let mut after = Vec::new();
        let on = Place::card_of(&run.channel);
        if let Some(text) = context::cards_given(&cards, on, |p| projects.columns(p)) {
            after.push(ChatMessage::user(text));
        }
        // What of it taints it (spec §16.1), marked as it's given.
        let mut sources = trust::of_cards(cards.iter().map(|(card, _)| card));
        // A bot's request you approved (spec §5.5): what it asks, fenced as
        // a bot's words.
        if let Some(m) = trigger
            .as_ref()
            .filter(|m| approved && m.author_kind == "bot")
        {
            after.push(ChatMessage::user(context::requested(&m.author, &m.text)));
            sources.extend(trust::of_messages([m]));
        }
        // Told again that its setup is open (ADR 23).
        let setup = bot.config.setup.as_ref().filter(|_| in_setup);
        if let Some(setup) = setup {
            after.push(ChatMessage::user(context::setup_again(&setup.skill)));
        }
        First {
            overview,
            history,
            after,
            sources,
            told_setup: setup.is_some(),
            request: trigger.map(|m| m.text).unwrap_or_default(),
        }
    }
}

/// What a run a message started starts from, besides its bot's
/// instructions, memories and notes.
struct First {
    /// How the factory is, for its lead.
    overview: Option<ChatMessage>,
    /// What it reads of its chat.
    history: Vec<Message>,
    /// What comes after what it reads.
    after: Vec<ChatMessage>,
    /// What in `after` taints the run.
    sources: Vec<String>,
    /// Whether it was told its setup is still open.
    told_setup: bool,
    /// The text of the message that started it, if one did: what its
    /// memories are searched by.
    request: String,
}

impl First {
    /// Begin `run` from `opening` with the rest of what it starts from, and
    /// set it running: all of it, or none.
    fn open(
        self,
        tx: &mut Tx<'_>,
        run: &Run,
        mut opening: Opening,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        if let Some(overview) = self.overview {
            opening.give(overview);
        }
        for m in self.after {
            opening.push(m);
        }
        opening.read(self.sources);
        let conversation = opening.begin(tx, run)?;
        if self.told_setup {
            forge_store::setups::told(tx, &run.bot, &run.id)?;
        }
        runs::set_status(tx, &run.id, RunStatus::Running, None, None)?;
        Ok(conversation)
    }
}

/// The cards a run in the place `channel` is about: the one it is, whoever asks
/// there, then those the message that started it names as `#62`. Only a
/// message you typed for bots to read names cards (spec §6.2), not shell
/// output or a bot's words.
fn about(channel: &str, trigger: Option<&Message>) -> Vec<i64> {
    let on = Place::card_of(channel);
    let named = trigger.filter(|m| names_cards(m)).map(|m| &m.text);
    let named = named.map_or_else(Vec::new, |text| card_refs(text));
    let named = named.into_iter().filter(|number| on != Some(*number));
    on.into_iter().chain(named).collect()
}

/// Whether the `#62`s in `message` name cards: you typed it, for bots to
/// read.
fn names_cards(message: &Message) -> bool {
    message.author_kind == "you" && message.visibility == Visibility::All
}

/// The message that asked a bot in the place `channel`, if it was posted
/// there for bots to read.
fn asking(channel: &str, trigger: Option<&Message>) -> Option<Message> {
    trigger
        .filter(|m| m.channel == channel && m.visibility == Visibility::All)
        .cloned()
}

/// The `recent` messages of a chat with the one that asked, `asked`, once:
/// if they don't have it, more was written since than a run reads, so it's
/// older than all of them.
fn with_asking(asked: Option<Message>, recent: Vec<Message>) -> Vec<Message> {
    let missing = asked.filter(|asked| recent.iter().all(|m| m.id != asked.id));
    missing.into_iter().chain(recent).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::Slug;

    fn message(author_kind: &str, visibility: Visibility) -> Message {
        Message {
            seq: 1,
            id: "m1".into(),
            channel: "all".into(),
            author: "you".into(),
            author_kind: author_kind.into(),
            trust: "you".into(),
            text: "look at #62".into(),
            run_id: None,
            reply: None,
            ts_ms: 0,
            visibility,
            approval: None,
            news: None,
            limit_resets_at_ms: None,
            tainted: false,
        }
    }

    /// Who reads what's said where: every bot in the lead's chat and on a
    /// card, a project's bots and the lead there, and nobody else.
    #[tokio::test]
    async fn a_bot_reads_what_is_said_where_it_is_in() {
        use forge_store::projects;
        let dir = forge_testkit::temp_factory();
        let qa = "[bot]\nid = \"qa\"\nname = \"QA\"\n";
        forge_testkit::write(dir.path(), "bots/qa/bot.toml", qa);
        forge_testkit::write(dir.path(), "bots/qa/system.md", "Test it.");
        let factory = forge_core::config::load_factory(dir.path()).expect("a factory");
        let store = forge_store::Store::open(&dir.path().join("forge.db")).expect("a store");
        let (projects, _) = store
            .write(1, |tx| {
                let slug = |name| Slug::new(name).expect("a name");
                projects::settle(tx, &slug("shop"), None, &projects::Before::default())?;
                let export = projects::NewProject {
                    name: slug("export"),
                    about: String::new(),
                    folder: None,
                    columns: None,
                    bots: vec![slug("developer")],
                };
                projects::make(tx, &export)?;
                projects::all(tx.conn())
            })
            .await
            .expect("made");
        for (place, readers) in [
            ("all", &["developer", "lead", "qa"][..]),
            ("export", &["developer", "lead"]),
            ("shop", &["lead"]),
            ("#1", &["developer", "lead", "qa"]),
            ("@qa", &["qa"]),
            // A channel of before, which is no project.
            ("retro", &[]),
        ] {
            for bot in ["developer", "lead", "qa"] {
                let read = reads(&factory, &projects, bot, place);
                assert_eq!(read, readers.contains(&bot), "{bot} in {place}");
            }
        }
    }

    /// A bot asked in a chat it isn't in reads the message that asked
    /// it and no other: not one posted elsewhere, and not what's hidden
    /// from bots.
    #[test]
    fn a_bot_outside_the_chat_reads_only_the_message_that_asked_it_there() {
        let asked = message("you", Visibility::All);
        let read = with_asking(asking("all", Some(&asked)), Vec::new());
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].id, "m1");

        assert_eq!(asking("incidents", Some(&asked)), None, "elsewhere");
        let hidden = message("shell", Visibility::Humans);
        assert_eq!(asking("all", Some(&hidden)), None, "hidden from bots");
        assert_eq!(asking("all", None), None, "nothing asked it");
    }

    /// A message hidden from bots stays hidden from the run it started, and
    /// from one in the chat too.
    #[tokio::test]
    async fn a_hidden_message_that_asked_isnt_read_in_the_chat_either() {
        use crate::testing::{forged_with_factory, new_run};
        use forge_store::messages::NewMessage;
        use forge_store::runs::{NewRun, StartedBy};
        let (_home, _daemon, host) = forged_with_factory().await;
        let made = host.write(1, |tx| {
            forge_store::snapshots::put(tx, "snap", "{}")?;
            let shared = NewMessage {
                id: "shared",
                channel: "all",
                author: "you",
                author_kind: "you",
                trust: "you",
                text: "hello",
                run_id: None,
                reply: None,
                visibility: Visibility::All,
                approval: None,
            };
            let hidden = NewMessage {
                id: "hidden",
                visibility: Visibility::Humans,
                ..shared
            };
            messages::insert(tx, hidden)?;
            messages::insert(tx, shared)?;
            let mut read_by = |id, asked| {
                let new = NewRun {
                    started_by: StartedBy::Message(asked),
                    ..new_run(id, "developer", "all")
                };
                let run = runs::insert(tx, new)?;
                let reader = Reader {
                    member: true,
                    may_be_setup: false,
                };
                let read = Read::of(tx.conn(), &run, reader)?;
                Ok::<_, StoreError>(read.history.into_iter().map(|m| m.id).collect::<Vec<_>>())
            };
            Ok([read_by("a", "hidden")?, read_by("b", "shared")?])
        });
        assert_eq!(made.await.expect("read"), [["shared"], ["shared"]]);
    }

    /// `#62` names a card only in what you typed for bots to read: what a
    /// program printed or a bot wrote may say `#62` too, and gives the
    /// run no card.
    #[test]
    fn only_a_message_you_typed_for_bots_names_cards() {
        assert!(names_cards(&message("you", Visibility::All)));
        assert!(!names_cards(&message("shell", Visibility::All)));
        assert!(!names_cards(&message("bot", Visibility::All)));
        assert!(!names_cards(&message("you", Visibility::Humans)));
    }
}
