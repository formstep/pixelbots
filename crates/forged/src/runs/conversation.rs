//! A run's conversation as it starts running: read back from its journal,
//! or, for a run a message in a chat started, made on its first start
//! from what its bot reads there (spec §6.2).
//!
//! What it reads is decided here: the message that asked it, however much was
//! written since; in a chat it's in or your message names it in, and on the
//! card it's asked on, the recent ones too ([`reads`]); the card it's asked
//! on and those your message names; a bot's request you approved, fenced as
//! the bot's words; in a roll call, what Forge knows of its bot's work, and
//! in any other run what else its bot has under way ([`under_way`]); and for
//! the factory's lead, how the whole factory is ([`overview`]).
//!
//! The memories and notes it's given with them are [`Opening`]'s. A run
//! queued with its opening ([`Opening::queue`]), as a card's own is, has a
//! journal from the start.

use super::opening::{Basis, Opening};
use super::{journal, trust};
use crate::context::{self, overview, under_way};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::redaction;
use crate::tools::board::requester;
use forge_core::authz::Authorization;
use forge_core::chat::{Place, Visibility, card_refs, names};
use forge_core::config::Factory;
use forge_core::conversation::{ChatMessage, Role};
use forge_core::redact::Redactor;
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
        // One queued with its seed is told how things stand as it starts.
        let begun = |m: &ChatMessage| {
            m.role == Role::Assistant || overview::is_opening(m) || under_way::is_opening(m)
        };
        let mut standing = Vec::new();
        if !conversation.iter().any(begun) {
            let secrets = redaction::for_factory(daemon, host).await;
            standing = how_things_stand(daemon, host, factory, run, &secrets).await?;
        }
        let (run_id, added) = (run.id.clone(), standing.clone());
        host.write(daemon.now_ms(), move |tx| {
            for message in &added {
                journal::append(tx, &run_id, message)?;
            }
            runs::set_status(tx, &run_id, RunStatus::Running, None, None)
        })
        .await?;
        conversation.extend(standing);
        return Ok(conversation);
    }
    let projects = host.projects();
    let (asked, team, chats) = (run.clone(), Arc::clone(loaded), Arc::clone(&projects));
    let read = host
        .store
        .read(move |c| Read::of(c, &asked, &team.factory, &chats))
        .await?;
    let secrets = redaction::for_factory(daemon, host).await;
    let standing = how_things_stand(daemon, host, factory, run, &secrets).await?;
    let mut first = read.first(run, &projects, standing);
    if run.mode == RunMode::RollCall {
        let bot = loaded.bot(&run.bot)?;
        let (id, now_ms) = (&bot.config.bot.id, daemon.now_ms());
        let known = context::at_work(host, factory, id, &run.channel, now_ms, &secrets).await?;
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

/// What `run` is told of how things stand as it starts: the factory, for its
/// lead, and what else its bot has under way.
async fn how_things_stand(
    daemon: &Daemon,
    host: &FactoryHost,
    factory: &Factory,
    run: &Run,
    secrets: &Redactor,
) -> Result<Vec<ChatMessage>, StoreError> {
    let overview = overview::opening(daemon, host, factory, run, secrets).await?;
    let others = under_way::opening(host, run, daemon.now_ms(), secrets).await?;
    Ok(overview.into_iter().chain(others).collect())
}

/// Whether the bot of `run` reads what's said where it's asked, by `asked` if
/// a message there did: one that [`is_in`] there does whoever asked it, and
/// any other only if you did, with a message of your own that names it (spec
/// §6.2). Else it reads only what asked it.
fn reads(
    conn: &Connection,
    factory: &Factory,
    projects: &Projects,
    run: &Run,
    asked: Option<&Message>,
) -> Result<bool, StoreError> {
    if is_in(factory, projects, &run.bot, &run.channel) {
        return Ok(true);
    }
    // A channel of before that is no project has no chat to read.
    let Some(asked) = asked.filter(|_| projects.chat(&run.channel).is_some()) else {
        return Ok(false);
    };
    Ok(names(factory, &asked.text, &run.bot) && requester(conn, run)?.you_asked())
}

/// Whether `bot` is one of those in `place`: every bot on a card, and those
/// in a chat there (spec §6.1).
fn is_in(factory: &Factory, projects: &Projects, bot: &str, place: &str) -> bool {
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
}

impl Read {
    fn of(
        conn: &Connection,
        run: &Run,
        factory: &Factory,
        projects: &Projects,
    ) -> Result<Self, StoreError> {
        let trigger = run
            .trigger_message
            .as_deref()
            .map(|id| messages::get(conn, id))
            .transpose()?
            .flatten();
        // What the bot reads of its chat (spec §6.2): the message that asked
        // it and, if it reads the chat, the recent ones. Your shell output
        // stays out until you share it (§6.5).
        let asked = asking(&run.channel, trigger.as_ref());
        let limit = context::HISTORY_LIMIT;
        let recent = if reads(conn, factory, projects, run, asked.as_ref())? {
            match &trigger {
                // A roll call that starts late reads no other's answer.
                Some(called) if run.mode == RunMode::RollCall => {
                    messages::for_bots_up_to(conn, &run.channel, called.seq, limit)?
                }
                _ => messages::for_bots(conn, &run.channel, limit)?,
            }
        } else {
            Vec::new()
        };
        let history = with_asking(asked, recent);
        Ok(Self {
            cards: context::cards_about(conn, about(&run.channel, trigger.as_ref()))?,
            trigger,
            history,
        })
    }

    /// What `run` starts from besides what's in every opening: what it
    /// reads, what it's asked and how things are `standing`.
    fn first(self, run: &Run, projects: &Projects, standing: Vec<ChatMessage>) -> First {
        let Self {
            trigger,
            mut history,
            cards,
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
        First {
            standing,
            history,
            after,
            sources,
            request: trigger.map(|m| m.text).unwrap_or_default(),
        }
    }
}

/// What a run a message started starts from, besides its bot's
/// instructions, memories and notes.
struct First {
    /// How things stand ([`how_things_stand`]).
    standing: Vec<ChatMessage>,
    /// What it reads of its chat.
    history: Vec<Message>,
    /// What comes after what it reads.
    after: Vec<ChatMessage>,
    /// What in `after` taints the run.
    sources: Vec<String>,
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
        for message in self.standing {
            opening.give(message);
        }
        for m in self.after {
            opening.push(m);
        }
        opening.read(self.sources);
        let conversation = opening.begin(tx, run)?;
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
    let named = trigger.filter(|m| context::names_cards(m)).map(|m| &m.text);
    let named = named.map_or_else(Vec::new, |text| card_refs(text));
    let named = named.into_iter().filter(|number| on != Some(*number));
    on.into_iter().chain(named).collect()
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

    /// Who is in where, and reads what's said there whoever asks: every bot in
    /// the lead's chat and on a card, a project's bots and the lead there, and
    /// nobody else.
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
            ("@qa", &[]),
            // A channel of before, which is no project.
            ("retro", &[]),
        ] {
            for bot in ["developer", "lead", "qa"] {
                let read = is_in(&factory, &projects, bot, place);
                assert_eq!(read, readers.contains(&bot), "{bot} in {place}");
            }
        }
    }

    /// The project `shop`, which has no bots but the lead, and a message by
    /// each id: `names` is yours in its chat and names developer, and each
    /// other is as its id says.
    fn said_in_shop(tx: &mut Tx<'_>) -> Result<(), StoreError> {
        use forge_store::messages::NewMessage;
        let shop = forge_store::projects::NewProject {
            name: Slug::new("shop").expect("a name"),
            about: String::new(),
            folder: None,
            columns: None,
            bots: Vec::new(),
        };
        forge_store::projects::make(tx, &shop)?;
        forge_store::channels::ensure(tx, "retro", "factory")?;
        let yours = NewMessage {
            id: "names",
            channel: "shop",
            author: "you",
            author_kind: "you",
            trust: "you",
            text: "@developer what do you see?",
            run_id: None,
            reply: None,
            visibility: Visibility::All,
            approval: None,
        };
        let with = |id, text| NewMessage { id, text, ..yours };
        let also = |id| with(id, yours.text);
        for message in [
            yours,
            with("by its name, in bold", "so **@DEVELOPER**, look"),
            with("nobody", "what do you see?"),
            with("in code", "`@developer` what do you see?"),
            with("another", "@lead what did developer see?"),
            with("everyone", "@all what do you see?"),
            NewMessage {
                author: "lead",
                author_kind: "bot",
                trust: "bot",
                ..also("a bot's")
            },
            NewMessage {
                author_kind: "shell",
                trust: "external",
                ..also("printed")
            },
            NewMessage {
                visibility: Visibility::Humans,
                ..also("hidden")
            },
            NewMessage {
                channel: "all",
                ..also("elsewhere")
            },
            NewMessage {
                channel: "retro",
                ..also("of before")
            },
        ] {
            messages::insert(tx, message)?;
        }
        Ok(())
    }

    /// Developer's runs in `shop`, where it isn't: one by each message of
    /// [`said_in_shop`], named as it is, and those that `names` is the message
    /// of but that something else started.
    fn started_in_shop(tx: &mut Tx<'_>) -> Result<Vec<Run>, StoreError> {
        use Authorization::{
            Question, StandingPolicy, System, Workflow, YouApproved, YouConfirmed,
        };
        use forge_store::runs::{NewRun, StartedBy};
        forge_store::snapshots::put(tx, "snap", "{}")?;
        let by = |message| NewRun {
            authorization: YouConfirmed,
            started_by: StartedBy::Message(message),
            ..crate::testing::new_run(message, "developer", "shop")
        };
        let as_a = |id, authorization, mode| NewRun {
            id,
            authorization,
            mode,
            ..by("names")
        };
        let first = runs::insert(tx, by("names"))?;
        let started_by = |id, started_by| NewRun {
            id,
            started_by,
            ..by("names")
        };
        let nightly = StartedBy::Routine {
            name: "nightly",
            commit: None,
            by: None,
        };
        for new in [
            by("by its name, in bold"),
            by("nobody"),
            by("in code"),
            by("another"),
            by("everyone"),
            by("a bot's"),
            by("printed"),
            by("hidden"),
            by("elsewhere"),
            by("no message there is"),
            NewRun {
                channel: "retro",
                ..by("of before")
            },
            as_a("approved", YouApproved, RunMode::Interactive),
            as_a("system", System, RunMode::Interactive),
            as_a("roll call", YouConfirmed, RunMode::RollCall),
            as_a("only answers", YouConfirmed, RunMode::Question),
            as_a("automated", StandingPolicy, RunMode::Automated),
            as_a("step", Workflow, RunMode::WorkflowStep),
            as_a("question", Question, RunMode::Question),
            started_by("led to by a run", StartedBy::Question(&first)),
            started_by("routine", nightly),
        ] {
            runs::insert(tx, new)?;
        }
        // What started these outweighs a message of yours: they have one too.
        tx.conn().execute_batch(
            "UPDATE runs SET trigger_message = 'names'
             WHERE id IN ('led to by a run', 'routine')",
        )?;
        runs::with_status(tx.conn(), &[RunStatus::Queued])
    }

    /// In a project's chat a bot that isn't in it reads what's said there for
    /// one reason: a message of yours there names it, and that alone started
    /// the run.
    #[tokio::test]
    async fn only_your_own_message_that_names_a_bot_has_it_read_a_chat_it_isnt_in() {
        let (_home, _daemon, host) = crate::testing::forged_with_factory().await;
        let loaded = host.loaded().expect("it loads");
        let made = host.write(1, move |tx| {
            said_in_shop(tx)?;
            let started = started_in_shop(tx)?;
            assert_eq!(started.len(), 21);
            let projects = forge_store::projects::all(tx.conn())?;
            let mut read = Vec::new();
            for run in started {
                let trigger = run.trigger_message.as_deref().expect("its message");
                let trigger = messages::get(tx.conn(), trigger)?;
                let asked = asking(&run.channel, trigger.as_ref());
                if reads(tx.conn(), &loaded.factory, &projects, &run, asked.as_ref())? {
                    read.push(run.id);
                }
            }
            Ok(read)
        });
        assert_eq!(
            made.await.expect("read"),
            ["names", "by its name, in bold"],
            "each other run reads only what asked it"
        );
    }

    /// A bot that doesn't read the chat reads the message that asked it and no
    /// other: not one posted elsewhere, and not what's hidden from bots.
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
        let (loaded, projects) = (host.loaded().expect("it loads"), host.projects());
        let made = host.write(1, move |tx| {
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
                let read = Read::of(tx.conn(), &run, &loaded.factory, &projects)?;
                Ok::<_, StoreError>(read.history.into_iter().map(|m| m.id).collect::<Vec<_>>())
            };
            Ok([read_by("a", "hidden")?, read_by("b", "shared")?])
        });
        assert_eq!(made.await.expect("read"), [["shared"], ["shared"]]);
    }

    /// A run queued with its task is told what else its bot has under way as
    /// it starts, not as it was queued, and once: not again if forged stops
    /// before its bot said anything.
    #[tokio::test]
    async fn a_queued_run_is_told_its_bots_other_runs_as_it_starts_and_once() {
        use crate::testing::{forged_with_factory, new_run};
        let (_home, daemon, host) = forged_with_factory().await;
        let loaded = host.loaded().expect("it loads");
        let made = host.write(1, |tx| {
            forge_store::snapshots::put(tx, "snap", "{}")?;
            let run = runs::insert(tx, new_run("task", "developer", "all"))?;
            journal::append(tx, &run.id, &ChatMessage::user("Do it."))?;
            runs::insert(tx, new_run("later", "developer", "all"))?;
            Ok(run)
        });
        let run = made.await.expect("queued");
        let first = start(&daemon, &host, &run, &loaded).await.expect("starts");
        let told = |said: &[ChatMessage]| said.iter().filter(|m| under_way::is_opening(m)).count();
        assert_eq!((first.len(), told(&first)), (2, 1), "{first:?}");
        assert!(first[1].content.contains("- run #2 "), "{first:?}");

        let stopped = |tx: &mut Tx<'_>| {
            runs::set_status(tx, "task", RunStatus::Interrupted, None, None)?;
            runs::set_status(tx, "task", RunStatus::Queued, None, None).map(drop)
        };
        host.write(2, stopped).await.expect("stopped");
        let again = start(&daemon, &host, &run, &loaded).await.expect("resumes");
        assert_eq!(again, first);
    }

    /// `#62` names a card only in what you typed for bots to read: what a
    /// program printed or a bot wrote may say `#62` too, and gives the
    /// run no card.
    #[test]
    fn only_a_message_you_typed_for_bots_names_cards() {
        assert!(context::names_cards(&message("you", Visibility::All)));
        assert!(!context::names_cards(&message("shell", Visibility::All)));
        assert!(!context::names_cards(&message("bot", Visibility::All)));
        assert!(!context::names_cards(&message("you", Visibility::Humans)));
    }
}
