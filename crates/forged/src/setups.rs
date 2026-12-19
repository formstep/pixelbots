//! Setup runs (spec §6.3, ADR 23). A bot added through Forge whose
//! `bot.toml` has `[setup]` waits for its setup until you start it; forged
//! starts it, with its own authorization (§7.5), in the bot's chat, as
//! you'd start a run there, and asked to interview you. Only you start one,
//! one at a time; when one ends, its chat is told which is next, and
//! nothing starts it.

use crate::context::{self, HISTORY_LIMIT, Place};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_notice};
use crate::local::Project;
use crate::runs::{self, opening::Opening, trust};
use forge_core::Slug;
use forge_core::authz::Authorization;
use forge_core::chat::bot_chat;
use forge_core::config::Factory;
use forge_core::redact::Redactor;
use forge_core::run::{RunMode, RunStatus, WorkspaceKind};
use forge_llm::ChatMessage;
use forge_store::runs::{NewRun, Run};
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
    pub project: Option<Project>,
    pub you: Option<Slug>,
    pub secrets: Redactor,
}

impl Starting {
    /// Make the run in `tx`, queued with what it starts from, unless
    /// another bot's setup is under way.
    pub fn start_in(&self, tx: &mut Tx<'_>) -> Result<Run, StoreError> {
        one_at_a_time(tx)?;
        let factory = &self.loaded.factory;
        let id = self.bot.as_str();
        let bot = factory
            .bots
            .get(id)
            .ok_or_else(|| StoreError::Conflict(format!("the bot `{id}` isn't in the factory")))?;
        let chat = bot_chat(id);
        // It reads its chat as a run you start there would.
        let history = messages::for_bots(tx.conn(), &chat, HISTORY_LIMIT)?;
        let project = self.project.as_ref();
        let workspace = if project.is_some() {
            WorkspaceKind::Checkout
        } else {
            WorkspaceKind::None
        };
        let place = Place::of(workspace, project.map(|p| p.id.as_str()));
        let you = self.you.as_ref().map(Slug::as_str);
        let seed = context::seed(factory, bot, Some(&chat), &history, place, you);
        let request = context::setup(&self.skill);
        let mode = RunMode::Interactive;
        let mut opening = Opening::new(tx.conn(), seed, id, &request, mode, &self.secrets)?;
        opening.push(ChatMessage::user(request));
        opening.read(trust::of_messages(&history));
        let (budget, budget_tokens) = runs::budgets_for(factory, id);
        let run = runs::queue(
            tx,
            NewRun {
                id: &self.run_id,
                bot: id,
                channel: &chat,
                authorization: Authorization::System,
                mode,
                workspace,
                parent: None,
                trigger_message: None,
                config_snapshot: &self.loaded.snapshot,
                budget_tokens,
                budget: budget.as_ref(),
                project: project.map(|p| p.id.as_str()),
                workspace_path: project.and_then(|p| p.path.to_str()),
                card: None,
                automation: None,
                at_commit: None,
                workflow: None,
            },
            opening.messages(),
        )?;
        opening.opened(tx, &run.id, run.number)?;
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

/// Refuse a start while another setup's run is under way, or waits for
/// you; one whose run ended without its end being seen is closed first.
fn one_at_a_time(tx: &mut Tx<'_>) -> Result<(), StoreError> {
    let Some(id) = setups::under_way(tx.conn())?.and_then(|s| s.run_id) else {
        return Ok(());
    };
    match forge_store::runs::get(tx.conn(), &id)? {
        Some(run) if !run.status.is_terminal() => Err(StoreError::Conflict(format!(
            "{}'s setup is under way as run #{} ({}): let it finish, or cancel or discard that \
             run, before starting another setup",
            run.bot,
            run.number,
            run.status.as_str()
        ))),
        run => {
            setups::ended(tx, &id, run.is_some_and(|r| finished(&r)))?;
            Ok(())
        }
    }
}

fn finished(run: &Run) -> bool {
    run.status == RunStatus::Completed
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

/// The setups as they stand: each stored one whose bot still has a setup,
/// in the order the bots were added, a `started` one whose run has ended
/// read as that end left it.
pub fn stored(conn: &Connection, have: &[(String, String)]) -> Result<Vec<Setup>, StoreError> {
    let mut out = Vec::new();
    for mut s in setups::all(conn)? {
        if !have.iter().any(|(bot, _)| *bot == s.bot) {
            continue;
        }
        if s.state == State::Started
            && let Some(run) = s
                .run_id
                .as_deref()
                .map(|id| forge_store::runs::get(conn, id))
                .transpose()?
                .flatten()
            && run.status.is_terminal()
        {
            s.state = if finished(&run) {
                State::Done
            } else {
                State::Waiting
            };
        }
        out.push(s);
    }
    Ok(out)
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

/// The run `run` ended: if it set a bot up, the setup is done or waits
/// again, and its chat is told which setup is next. Nothing starts it.
pub async fn run_ended(daemon: &Daemon, host: &FactoryHost, run: &Run) -> Result<(), StoreError> {
    if run.authorization != Authorization::System {
        return Ok(());
    }
    let have = host
        .loaded()
        .map(|l| with_setup(&l.factory))
        .unwrap_or_default();
    let notice = daemon.ids.new_uuid().to_string();
    let run = run.clone();
    host.write(daemon.now_ms(), move |tx| {
        let Some(setup) = setups::ended(tx, &run.id, finished(&run))? else {
            return Ok(());
        };
        let bot = &setup.bot;
        let offer = match next(tx.conn(), &have, Some(bot))? {
            Some(next) => format!("Next: `/setup {next}` starts {next}'s setup when you're ready."),
            None => "No other bot waits for its setup.".into(),
        };
        let text = if setup.state == State::Done {
            format!("{bot}'s setup run #{} finished. {offer}", run.number)
        } else {
            format!(
                "{bot}'s setup run #{} {}, so its setup waits again: `/setup {bot}` starts it \
                 again. {offer}",
                run.number,
                run.status.as_str()
            )
        };
        post_notice(tx, &notice, &bot_chat(bot), &text, Some(&run.id))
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
            give_setup(f, "product-owner");
            forge_testkit::write(f, "bots/qa/bot.toml", "[bot]\nid = \"qa\"\nname = \"QA\"\n");
            forge_testkit::write(f, "bots/qa/system.md", "You test.");
            give_setup(f, "qa");
        });
        // product-owner was there; it got a setup, but wasn't added.
        assert_eq!(added(&before, &after), ["qa"]);
        let without = factory(|_| {});
        assert_eq!(added(&without, &before), Vec::<String>::new());
    }
}
