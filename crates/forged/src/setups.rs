//! Setup runs (spec §6.3, ADR 23). A bot added through Forge whose
//! `bot.toml` has `[setup]` waits for its setup until you start it; forged
//! starts it, with its own authorization (§7.5), in the bot's chat, as
//! you'd start a run there, and asked to interview you. It stays open
//! across the runs your answers start there, each told it again, until the
//! bot says it's done (`finish_setup`) or you put it off. Only you start
//! one, one at a time; when one is over, its chat is told which is next,
//! and nothing starts it.

use crate::context::{self, HISTORY_LIMIT, Work};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_notice};
use crate::runs;
use crate::runs::opening::{Basis, Opening};
use crate::workplaces::Workplaces;
use forge_core::Slug;
use forge_core::authz::Authorization;
use forge_core::chat::Place;
use forge_core::config::{Factory, Team};
use forge_core::conversation::ChatMessage;
use forge_core::redact::Redactor;
use forge_core::run::{RunMode, RunStatus};
use forge_store::runs::{NewRun, Run, StartedBy};
use forge_store::setups::{self, Setup, State};
use forge_store::{Connection, StoreError, Tx, messages};
use std::sync::Arc;

/// A setup run to start, with what it needs from outside the store.
pub struct Starting {
    pub loaded: Arc<Loaded>,
    pub bot: Slug,
    /// Its setup's skill.
    pub skill: Slug,
    pub run_id: String,
    pub notice_id: String,
    pub places: Workplaces,
    pub you: Option<Slug>,
    pub secrets: Redactor,
}

impl Starting {
    /// Make the run in `tx`, queued with what it starts from, unless
    /// another bot's setup is under way.
    pub fn start_in(&self, tx: &mut Tx<'_>) -> Result<Run, StoreError> {
        let factory = &self.loaded.factory;
        one_at_a_time(tx, factory, self.bot.as_str())?;
        let id = self.bot.as_str();
        let bot = self.loaded.bot(id)?;
        let chat = factory.team().own_chat(id).to_string();
        // It reads its chat as a run you start there would.
        let history = messages::for_bots(tx.conn(), &chat, HISTORY_LIMIT)?;
        let project = self.places.asked_in(tx.conn(), &chat)?;
        let place = self.places.find(&project).map_err(StoreError::Conflict)?;
        let request = context::setup(&self.skill);
        let mode = RunMode::Interactive;
        let basis = Basis {
            factory,
            bot,
            mode,
            work: Work::on(self.places.projects(), &project, place.checkout()),
            you: self.you.as_ref(),
            history: &history,
            request: &request,
            secrets: &self.secrets,
        };
        let mut opening = Opening::of(tx.conn(), &basis)?;
        opening.push(ChatMessage::user(request));
        let (budget, budget_tokens) = runs::budgets_for(factory, id);
        let new = NewRun {
            id: &self.run_id,
            bot: id,
            channel: &chat,
            authorization: Authorization::System,
            mode,
            workspace: place.checkout(),
            started_by: StartedBy::Setup,
            config_snapshot: &self.loaded.snapshot,
            budget_tokens,
            budget: budget.as_ref(),
            project: &project,
            workspace_path: place.path(),
        };
        let run = opening.queue(tx, new)?;
        setups::started(tx, id, &run.id)?;
        let text = format!(
            "forge started {id}'s setup as run #{}: it follows its `{}` skill and asks you one \
             question at a time. Answer it here.",
            run.number, self.skill
        );
        post_notice(tx, &self.notice_id, &chat, &text, Some(&run.id))?;
        Ok(run)
    }
}

/// Refuse a start while another bot's setup is open, or while this bot's
/// has a run that hasn't ended; this bot's open setup is started again. A
/// bot that left the factory, or lost its setup, holds none open: its
/// setup is put off.
fn one_at_a_time(tx: &mut Tx<'_>, factory: &Factory, bot: &str) -> Result<(), StoreError> {
    let Some(open) = setups::open(tx.conn())? else {
        return Ok(());
    };
    let has_setup = |id: &str| {
        factory
            .bots
            .get(id)
            .is_some_and(|b| b.config.setup.is_some())
    };
    if !has_setup(&open.bot) {
        setups::put_off(tx, &open.bot)?;
        return Ok(());
    }
    if open.bot != bot {
        let other = &open.bot;
        let chat = match factory.team().own_chat(other) {
            Place::Lead => "the factory's chat".to_string(),
            own @ (Place::Bot(_) | Place::Project(_) | Place::Card(_)) => own.to_string(),
        };
        return Err(StoreError::Conflict(format!(
            "{other}'s setup is open: answer it in {chat}, or put it off with \
             `/setup {other} later`, before starting another"
        )));
    }
    let going = match open.run_id.as_deref() {
        Some(id) => forge_store::runs::get(tx.conn(), id)?.filter(|r| !r.status.is_terminal()),
        None => None,
    };
    match going {
        Some(run) => Err(StoreError::Conflict(format!(
            "{bot}'s setup is under way as run #{} ({}): let it finish, or cancel or discard \
             that run first",
            run.number,
            run.status.as_str()
        ))),
        None => Ok(()),
    }
}

/// Whether `run` may be part of its bot's setup: in the bot's own chat (the
/// lead's is the factory's), a run you talk to, started by forged's setup
/// or by your message there. Routines, questions, workflow steps and a card's
/// work never are.
pub fn may_be_part(team: Team<'_>, run: &Run) -> bool {
    team.place(&run.channel) == Some(team.own_chat(&run.bot)) && you_talk_to(run)
}

fn you_talk_to(run: &Run) -> bool {
    run.card.is_none()
        && run.routine.is_none()
        && run.mode == RunMode::Interactive
        && matches!(
            run.authorization,
            Authorization::System | Authorization::YouConfirmed
        )
}

/// Whether `bot`'s setup is open; a run of the bot is part of it if it
/// [`may_be_part`] of one.
pub fn open_for(conn: &Connection, bot: &str) -> Result<bool, StoreError> {
    Ok(setups::open(conn)?.is_some_and(|s| s.bot == bot))
}

/// A run, as [`holds`] needs to know it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub bot: String,
    pub run_id: String,
    /// Whether it [`may_be_part`] of its bot's setup.
    pub may_be_part: bool,
}

/// Whether a setup holds `run` to reading its project's files (ADR 55): it
/// was started as part of one or said one is done, and stays part of it once
/// that's over, whichever run came after it; or its bot's is open, and it
/// may be part, also if it's from before.
pub fn holds(conn: &Connection, run: &Candidate) -> Result<bool, StoreError> {
    Ok(forge_store::runs::of_setup(conn, &run.run_id)?
        || (run.may_be_part && open_for(conn, &run.bot)?))
}

/// A bot's word that its setup is done (`finish_setup`), written with the
/// call's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub bot: String,
    pub run_id: String,
    pub run_number: i64,
    /// Where the run is.
    pub channel: String,
    /// Whether the run may be part of the bot's setup ([`may_be_part`]).
    pub may_be_part: bool,
    /// The bots with a setup, and their skills, to offer the next.
    pub have: Vec<(String, String)>,
    pub notice_id: String,
}

/// Close the bot's open setup as done by this run, and tell its chat which is
/// next; what the bot is told, and whether it was.
pub fn finish(tx: &mut Tx<'_>, f: &Finished) -> Result<(String, bool), StoreError> {
    // A setup that isn't open can't be finished, another bot's included.
    if !f.may_be_part || !setups::finished(tx, &f.bot, &f.run_id)? {
        return Ok((
            "Nothing changed: your setup isn't open in this run. Only a run in your own chat, \
             while your setup is open, finishes it."
                .into(),
            false,
        ));
    }
    let bot = &f.bot;
    let text = format!(
        "{bot}'s setup is done (run #{}). {}",
        f.run_number,
        offer(tx.conn(), &f.have, Some(bot))?
    );
    post_notice(tx, &f.notice_id, &f.channel, &text, Some(&f.run_id))?;
    Ok((
        "Your setup is done: Forge told them, and offered the next bot's setup.".into(),
        true,
    ))
}

/// Put `bot`'s open setup off, said in `chat`, its own: it waits until you
/// start it again.
pub fn put_off(
    tx: &mut Tx<'_>,
    bot: &str,
    have: &[(String, String)],
    (chat, notice_id): (&str, &str),
) -> Result<(), StoreError> {
    if !setups::put_off(tx, bot)? {
        return Err(StoreError::Conflict(format!("{bot}'s setup isn't open")));
    }
    let text = format!(
        "{bot}'s setup is put off: `/setup {bot}` starts it again when you're ready. {}",
        offer(tx.conn(), have, Some(bot))?
    );
    post_notice(tx, notice_id, chat, &text, None)
}

/// Which setup is next, as Forge offers it.
fn offer(
    conn: &Connection,
    have: &[(String, String)],
    but: Option<&str>,
) -> Result<String, StoreError> {
    Ok(match next(conn, have, but)? {
        Some(next) => format!("Next: `/setup {next}` starts {next}'s setup when you're ready."),
        None => "No other bot waits for its setup.".into(),
    })
}

/// The bots of `factory` that have a setup, in its order.
pub fn with_setup(factory: &Factory) -> Vec<(String, String)> {
    factory
        .bots
        .iter()
        .filter_map(|(id, bot)| {
            Some((id.to_string(), bot.config.setup.as_ref()?.skill.to_string()))
        })
        .collect()
}

/// The bots `after` has with a setup that `before` hasn't: added through
/// Forge now, they wait for their setup.
pub fn added(before: &Factory, after: &Factory) -> Vec<String> {
    with_setup(after)
        .into_iter()
        .map(|(bot, _)| bot)
        .filter(|bot| !before.bots.contains_key(bot.as_str()))
        .collect()
}

/// `bot` was added through Forge just now, with a setup: it waits for you
/// to start it. A setup it left open when it was in the factory before is
/// put off first, or it would be listed as open, with a run of the bot
/// that was, and never offered. One whose run still goes on stays open:
/// that run is under way.
pub fn added_waits(tx: &mut Tx<'_>, bot: &str) -> Result<(), StoreError> {
    if let Some(open) = setups::open(tx.conn())?.filter(|open| open.bot == bot) {
        let run = open.run_id.as_deref();
        let run = run.map(|id| forge_store::runs::get(tx.conn(), id));
        let going = run.transpose()?.flatten();
        if going.is_none_or(|run| run.status.is_terminal()) {
            setups::put_off(tx, bot)?;
        }
    }
    setups::wait_for(tx, bot)
}

/// The setups of bots that still have one, in the order they were added.
pub fn stored(conn: &Connection, have: &[(String, String)]) -> Result<Vec<Setup>, StoreError> {
    let mut all = setups::all(conn)?;
    all.retain(|s| have.iter().any(|(bot, _)| *bot == s.bot));
    Ok(all)
}

/// The bot whose setup is offered next, if one waits: the first added,
/// other than `but`.
pub fn next(
    conn: &Connection,
    have: &[(String, String)],
    but: Option<&str>,
) -> Result<Option<String>, StoreError> {
    Ok(stored(conn, have)?
        .into_iter()
        .find(|s| s.state == State::Waiting && Some(s.bot.as_str()) != but)
        .map(|s| s.bot))
}

/// The run `run` ended. If it was its bot's open setup's latest run and
/// didn't complete, the setup stays open, and its chat is told how to go
/// on; a run that completed asked its question, or finished the setup.
pub async fn run_ended(daemon: &Daemon, host: &FactoryHost, run: &Run) -> Result<(), StoreError> {
    if !you_talk_to(run) || run.status == RunStatus::Completed {
        return Ok(());
    }
    let notice = daemon.ids.new_uuid().to_string();
    let run = run.clone();
    host.write(daemon.now_ms(), move |tx| {
        let open = setups::open(tx.conn())?;
        if open.is_none_or(|s| s.bot != run.bot || s.run_id.as_deref() != Some(run.id.as_str())) {
            return Ok(());
        }
        let bot = &run.bot;
        let text = format!(
            "{bot}'s setup run #{} {}. Its setup is still open: answer here, `/setup {bot}` \
             starts it again, or `/setup {bot} later` puts it off.",
            run.number,
            run.status.as_str()
        );
        post_notice(tx, &notice, &run.channel, &text, Some(&run.id))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn factory(edit: impl Fn(&std::path::Path)) -> Factory {
        let dir = forge_testkit::temp_factory();
        edit(dir.path());
        forge_core::config::load_factory(dir.path()).expect("it loads")
    }

    /// A bot that left the factory while its setup was open, and is added
    /// again: its setup waits, as the answer to adding it says, and isn't
    /// listed as open with a run of the bot that was. One whose run still
    /// goes on stays open: that run is under way.
    #[tokio::test]
    async fn a_bot_added_again_waits_for_its_setup_unless_its_run_goes_on() {
        use crate::testing::new_run;
        use forge_core::run::RunStatus;
        use forge_store::setups::State;
        let dir = tempfile::tempdir().expect("a folder");
        let store = forge_store::Store::open(&dir.path().join("forge.db")).expect("a store");
        let states = store.write(1, |tx| {
            forge_store::snapshots::put(tx, "snap", "{}")?;
            forge_store::channels::ensure(tx, "@qa", "factory")?;
            let mut states = Vec::new();
            for (id, ends) in [("ended", true), ("going", false)] {
                let new = new_run(id, "qa", "@qa");
                forge_store::runs::insert(tx, new)?;
                if ends {
                    forge_store::runs::set_status(tx, id, RunStatus::Cancelled, None, None)?;
                }
                setups::started(tx, "qa", id)?;
                added_waits(tx, "qa")?;
                states.push(setups::all(tx.conn())?[0].state);
            }
            Ok(states)
        });
        let (states, _events) = states.await.expect("written");
        assert_eq!(states, [State::Waiting, State::Started]);
    }

    fn give_setup(f: &std::path::Path, bot: &str) {
        let toml = f.join(format!("bots/{bot}/bot.toml"));
        let mut text = std::fs::read_to_string(&toml).expect("bot.toml");
        text.push_str("[context]\nskills = [\"learn\"]\n[setup]\nskill = \"learn\"\n");
        std::fs::write(toml, text).expect("written");
        forge_testkit::write(
            f,
            "skills/learn/SKILL.md",
            "---\nname: learn\ndescription: Learn.\n---\n",
        );
    }

    /// Only a bot that wasn't there waits: one there already, with a setup
    /// or without, isn't added again.
    #[test]
    fn only_the_bots_added_now_wait() {
        let before = factory(|f| give_setup(f, "developer"));
        let after = factory(|f| {
            give_setup(f, "developer");
            give_setup(f, "lead");
            forge_testkit::write(f, "bots/qa/bot.toml", "[bot]\nid = \"qa\"\nname = \"QA\"\n");
            forge_testkit::write(f, "bots/qa/system.md", "You test.");
            give_setup(f, "qa");
        });
        // lead was there; it got a setup, but wasn't added.
        assert_eq!(added(&before, &after), ["qa"]);
        let without = factory(|_| {});
        assert_eq!(added(&without, &before), Vec::<String>::new());
    }

    /// Only a run you talk to, in the bot's own chat, started by its setup
    /// or by your message there, may be part of its setup: no other mode,
    /// authorization or place.
    #[test]
    fn only_a_run_you_talk_to_in_its_chat_may_be_part_of_its_setup() {
        let factory = factory(|_| {});
        let may_be_part = |run: &Run| may_be_part(factory.team(), run);
        let run = |channel: &str, mode, authorization| Run {
            id: "r".into(),
            number: 1,
            bot: "developer".into(),
            channel: channel.into(),
            status: RunStatus::Running,
            wait_reason: None,
            authorization,
            mode,
            workspace: forge_core::run::WorkspaceKind::None,
            root_id: "r".into(),
            parent_id: None,
            depth: 0,
            tainted: false,
            taint_sources: Vec::new(),
            trigger_message: None,
            config_snapshot: String::new(),
            budget_tokens: 0,
            tokens_in: 0,
            tokens_out: 0,
            tokens_cached: 0,
            error: None,
            created_at_ms: 0,
            updated_at_ms: 0,
            finished_at_ms: None,
            project: "app".into(),
            workspace_path: None,
            budget: None,
            running_ms: 0,
            card: None,
            routine: None,
            at_commit: None,
            workflow_run: None,
        };
        let mut part = Vec::new();
        for channel in ["@developer", "@qa", "@lead", "all"] {
            for &mode in RunMode::ALL {
                for authorization in [
                    Authorization::YouConfirmed,
                    Authorization::YouApproved,
                    Authorization::StandingPolicy,
                    Authorization::Workflow,
                    Authorization::Question,
                    Authorization::System,
                ] {
                    if may_be_part(&run(channel, mode, authorization)) {
                        part.push((channel, mode, authorization));
                    }
                }
            }
        }
        assert_eq!(
            part,
            [
                (
                    "@developer",
                    RunMode::Interactive,
                    Authorization::YouConfirmed
                ),
                ("@developer", RunMode::Interactive, Authorization::System),
            ]
        );
        // The lead's own chat is the one every bot is in.
        let yours = |channel| run(channel, RunMode::Interactive, Authorization::YouConfirmed);
        for channel in ["all", "@developer", "app"] {
            let leads = Run {
                bot: "lead".into(),
                ..yours(channel)
            };
            assert_eq!(may_be_part(&leads), channel == "all", "{channel}");
        }
        // A card's work, or a routine's, in its chat isn't either.
        let yours = yours("@developer");
        let card = Run {
            card: Some(4),
            ..yours.clone()
        };
        let routine = Run {
            routine: Some("nightly".into()),
            ..yours
        };
        assert!(!may_be_part(&card) && !may_be_part(&routine));
    }
}
