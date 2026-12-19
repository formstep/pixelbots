//! Starting an automation's bot (spec §9.1): its guards, the run it starts
//! and what that run is told, in the transaction that writes down the event.

use super::Look;
use crate::context::{self, Place};
use crate::git::branches::Moved;
use crate::github::PullRequest;
use crate::host::post_notice;
use crate::local::Project;
use crate::runs::{self, opening::Opening, trust};
use forge_core::Slug;
use forge_core::authz::Authorization;
use forge_core::automation::{
    self, Automation, BREAKER, CardEvent, FireOutcome, PullEvent, Switch,
};
use forge_core::chat::bot_chat;
use forge_core::github::Repo;
use forge_core::redact::Redactor;
use forge_core::run::{MAX_DEPTH, RunMode, RunStatus, WorkspaceKind};
use forge_llm::ChatMessage;
use forge_store::automations;
use forge_store::cards::{Authors, Card};
use forge_store::runs::{NewRun, Run};
use forge_store::{StoreError, Tx};

/// An automation, the key of the event that's for it, and the event.
pub(super) type Happened<'a> = (&'a Automation, String, Cause);

/// What happened, as the run it starts is told.
#[derive(Debug, Clone)]
pub(super) struct Cause {
    /// The project the run works in.
    project: Option<Slug>,
    /// The commit its snapshot is of; the project's newest if none.
    commit: Option<String>,
    /// What happened, in Forge's words.
    told: String,
    /// What others wrote of it, fenced as theirs.
    given: Option<String>,
    /// Why reading that taints the run.
    sources: Vec<String>,
    /// The run that did it.
    by: Option<Box<Run>>,
}

/// What keeps an automation from starting its bot.
#[derive(Debug)]
struct Held {
    by: FireOutcome,
    why: String,
}

impl Held {
    /// Told in its bot's chat, or to you when you started it.
    fn why(&self, automation: &Automation) -> String {
        let Automation { name, bot, .. } = automation;
        format!("the automation `{name}` didn't start {bot}: {}.", self.why)
    }
}

impl Cause {
    fn by_hand(project: Option<Slug>) -> Self {
        Self {
            project,
            commit: None,
            told: "you started it by hand".into(),
            given: None,
            sources: Vec::new(),
            by: None,
        }
    }

    /// The same, caused by the run `by` (ADR 13).
    pub(super) fn by(self, by: Option<Run>) -> Self {
        Self {
            by: by.map(Box::new),
            ..self
        }
    }

    /// A branch's new commit; `by` is the run that moved it there, if one
    /// did (ADR 13).
    pub(super) fn commit(project: &Slug, moved: &Moved, by: Option<Run>) -> Self {
        // Whoever names a branch can write in its name.
        let plain = |c: char| c.is_ascii_alphanumeric() || "/._-".contains(c);
        let branch = if moved.branch.chars().all(plain) {
            format!("the branch `{}`", moved.branch)
        } else {
            "a branch".into()
        };
        Self {
            project: Some(project.clone()),
            commit: Some(moved.sha.clone()),
            told: format!(
                "{branch} of the project `{project}` has a new commit, {}",
                moved.sha
            ),
            given: None,
            sources: Vec::new(),
            by: by.map(Box::new),
        }
    }

    /// What happened to `card`; `by` is the run that made it, if one did.
    pub(super) fn card(
        project: Option<Slug>,
        card: &Card,
        authors: &Authors,
        on: CardEvent,
        by: Option<Run>,
    ) -> Self {
        let did = match on {
            CardEvent::Created => "was made",
            CardEvent::Moved => "was moved",
            CardEvent::Assigned => "was assigned",
        };
        Self {
            project,
            commit: None,
            told: format!("card #{} {did}", card.number),
            given: Some(context::card_given(card, authors)),
            sources: trust::of_cards([card]),
            by: by.map(Box::new),
        }
    }

    pub(super) fn finished(run: Run, said: Option<&str>) -> Self {
        let how = match run.status {
            RunStatus::Failed => "failed",
            RunStatus::Cancelled => "was cancelled",
            _ => "completed",
        };
        let mut sources = Vec::new();
        if run.tainted && said.is_some() {
            sources.push(format!(
                "what {} said last in run #{}, after reading untrusted content",
                run.bot, run.number
            ));
        }
        Self {
            project: run.project.as_deref().and_then(|p| Slug::new(p).ok()),
            commit: None,
            told: format!("run #{} of the bot `{}` {how}", run.number, run.bot),
            given: said.map(|text| context::said_last(&run.bot, text)),
            sources,
            by: Some(Box::new(run)),
        }
    }

    pub(super) fn due(project: Option<Slug>, at: &jiff::Zoned) -> Self {
        Self {
            project,
            commit: None,
            told: format!("it was due at {}", at.strftime("%Y-%m-%d %H:%M")),
            given: None,
            sources: Vec::new(),
            by: None,
        }
    }

    /// Pull request `pull` of `repo`, as GitHub says it is: its title and
    /// who opened it are anyone's words, so the run reads them fenced, and
    /// is tainted by them.
    pub(super) fn pull(project: &Slug, repo: &Repo, pull: &PullRequest, on: PullEvent) -> Self {
        let did = match on {
            PullEvent::Opened => "was opened",
            PullEvent::Updated => "has new commits",
            PullEvent::Reviewed => "was reviewed",
            PullEvent::Merged => "was merged",
            PullEvent::Closed => "was closed",
        };
        let number = pull.number;
        Self {
            project: Some(project.clone()),
            commit: Some(pull.head.sha.clone()),
            told: format!(
                "pull request #{number} of {repo} on GitHub {did}; its newest commit is {}",
                pull.head.sha
            ),
            given: Some(context::pull_given(&pull.user.login, &pull.title)),
            sources: vec![format!(
                "pull request #{number} of {repo}, written on GitHub"
            )],
            by: None,
        }
    }
}

impl Look {
    /// Start `automation`'s bot for the event `key`, unless it was already,
    /// or its guards say no; the event is then written down with why. One
    /// that's off, or paused, is as if nothing happened.
    pub(super) fn fire(
        &self,
        tx: &mut Tx<'_>,
        automation: &Automation,
        key: &str,
        cause: &Cause,
        secrets: &Redactor,
    ) -> Result<Option<Run>, StoreError> {
        let name = automation.name.as_str();
        if automations::paused_at(tx.conn())?.is_some()
            || automations::state(tx.conn(), name)?.switch != Switch::On
            || automations::has_fired(tx.conn(), name, key)?
        {
            return Ok(None);
        }
        if let Some(held) = self.held_back(tx, automation, cause)? {
            if !self.said_today(tx, automation, held.by)? {
                self.say(tx, &automation.bot, &held.why(automation), None)?;
            }
            automations::fired(tx, name, key, held.by, None)?;
            return Ok(None);
        }
        self.start(tx, automation, key, cause, secrets).map(Some)
    }

    /// Start `automation`'s bot because you said so: what happened doesn't
    /// matter, nor whether it's switched on, but its guards hold.
    pub(super) fn by_hand(
        &self,
        tx: &mut Tx<'_>,
        automation: &Automation,
        secrets: &Redactor,
    ) -> Result<Result<Run, String>, StoreError> {
        if automations::paused_at(tx.conn())?.is_some() {
            return Ok(Err(
                "every automation is paused. Let them start again with \
                           `forge automation resume-all`."
                    .into(),
            ));
        }
        let cause = Cause::by_hand(self.project(automation));
        if let Some(held) = self.held_back(tx, automation, &cause)? {
            return Ok(Err(held.why(automation)));
        }
        let key = automation::by_hand(&self.ids.new_uuid().to_string());
        self.start(tx, automation, &key, &cause, secrets).map(Ok)
    }

    fn start(
        &self,
        tx: &mut Tx<'_>,
        automation: &Automation,
        key: &str,
        cause: &Cause,
        secrets: &Redactor,
    ) -> Result<Run, StoreError> {
        let name = automation.name.as_str();
        let run = self.queue(tx, automation, cause, secrets)?;
        automations::fired(tx, name, key, FireOutcome::Started, Some(&run.id))?;
        tracing::info!(
            automation = name,
            event = key,
            run = run.number,
            "an automation started its bot"
        );
        Ok(run)
    }

    /// What keeps `automation` from starting a run for this, if anything.
    fn held_back(
        &self,
        tx: &Tx<'_>,
        automation: &Automation,
        cause: &Cause,
    ) -> Result<Option<Held>, StoreError> {
        let held = |by, why| Ok(Some(Held { by, why }));
        if let Some(by) = &cause.by
            && by.depth >= MAX_DEPTH
        {
            return held(
                FireOutcome::TooDeep,
                format!(
                    "automations starting each other led to run #{}, and they do so {MAX_DEPTH} \
                     deep at most",
                    by.number
                ),
            );
        }
        let (name, today) = (automation.name.as_str(), self.today());
        if let Some(most) = automation.guards.daily_tokens {
            let used = automations::tokens_since(tx.conn(), name, today)?;
            if used >= most {
                return held(
                    FireOutcome::OverBudget,
                    format!(
                        "it used {used} tokens today, and may use {most} (`daily_tokens` in \
                         automations/{name}.toml). It goes on tomorrow"
                    ),
                );
            }
        }
        let most = self.loaded.factory.forge.budgets.daily_tokens;
        let used = automations::all_tokens_since(tx.conn(), today)?;
        if used >= most {
            return held(
                FireOutcome::FactoryOverBudget,
                format!(
                    "the factory's runs used {used} tokens today, and automations start nothing \
                     over {most} (`daily_tokens` in forge.toml). They go on tomorrow"
                ),
            );
        }
        if let Some(project) = &cause.project
            && self.linked(project).is_none()
        {
            return held(
                FireOutcome::NoProject,
                format!(
                    "`{project}` isn't linked on this Mac. Link it with `forge project link \
                     {project} <folder>`"
                ),
            );
        }
        Ok(None)
    }

    fn linked(&self, id: &Slug) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == *id)
    }

    /// Queue the run, told what happened and what to do about it.
    fn queue(
        &self,
        tx: &mut Tx<'_>,
        automation: &Automation,
        cause: &Cause,
        secrets: &Redactor,
    ) -> Result<Run, StoreError> {
        let factory = &self.loaded.factory;
        let id = automation.bot.as_str();
        let bot = factory
            .bots
            .get(&automation.bot)
            .ok_or_else(|| StoreError::Conflict(format!("the bot `{id}` isn't in the factory")))?;
        let project = cause.project.as_ref().and_then(|id| self.linked(id));
        let project = project.map(|p| p.id.as_str());
        let workspace = if project.is_some() {
            WorkspaceKind::Snapshot
        } else {
            WorkspaceKind::None
        };
        let mode = RunMode::Automated;
        let you = self.you.as_ref().map(Slug::as_str);
        let seed = context::seed(factory, bot, None, &[], Place::of(workspace, project), you);
        // Its memories are found for what it's asked to do.
        let request = &automation.instruction;
        let mut opening = Opening::new(tx.conn(), seed, id, request, mode, secrets)?;
        opening.push(ChatMessage::user(context::automated(
            automation,
            &cause.told,
            cause.given.as_deref(),
        )));
        opening.read(cause.sources.clone());
        let (budget, budget_tokens) = runs::budgets_for(factory, id);
        let run_id = self.ids.new_uuid().to_string();
        let at = self.worktrees.join(&run_id);
        let new = NewRun {
            id: &run_id,
            bot: id,
            channel: &bot_chat(id),
            authorization: Authorization::StandingPolicy,
            mode,
            workspace,
            parent: cause.by.as_deref(),
            trigger_message: None,
            config_snapshot: &self.loaded.snapshot,
            budget_tokens,
            budget: budget.as_ref(),
            project,
            workspace_path: project.and(at.to_str()),
            card: None,
            automation: Some(automation.name.as_str()),
            at_commit: cause.commit.as_deref(),
            workflow: None,
        };
        let run = runs::queue(tx, new, opening.messages())?;
        opening.opened(tx, &run.id, run.number)?;
        let text = format!(
            "the automation `{}` started {id} as run #{}: {}.",
            automation.name, run.number, cause.told
        );
        self.say(tx, &automation.bot, &text, Some(&run.id))?;
        Ok(run)
    }

    /// Whether the same already held it back today, so its bot's chat was
    /// told.
    fn said_today(
        &self,
        tx: &Tx<'_>,
        automation: &Automation,
        by: FireOutcome,
    ) -> Result<bool, StoreError> {
        let newest = automations::fires(tx.conn(), automation.name.as_str(), 1)?;
        Ok(newest
            .first()
            .is_some_and(|f| f.outcome == by && f.fired_at_ms >= self.today()))
    }

    /// When today began here.
    fn today(&self) -> i64 {
        let now = self.now.to_zoned(self.here.zone.clone());
        now.start_of_day()
            .map_or(self.now, |day| day.timestamp())
            .as_millisecond()
    }

    /// Switch an automation off once its runs failed [`BREAKER`] times in a
    /// row; `run` just ended.
    pub(super) fn trip(&self, tx: &mut Tx<'_>, run: &Run) -> Result<(), StoreError> {
        let Some(name) = run.automation.as_deref() else {
            return Ok(());
        };
        if run.status != RunStatus::Failed
            || automations::state(tx.conn(), name)?.switch != Switch::On
            || automations::failures_in_a_row(tx.conn(), name)? < BREAKER
        {
            return Ok(());
        }
        automations::switch(tx, name, Switch::Tripped)?;
        let text = format!(
            "the automation `{name}` failed {BREAKER} times in a row, last in run #{}, so it \
             switched itself off. Switch it on again with `forge automation on {name}`.",
            run.number
        );
        let id = self.ids.new_uuid().to_string();
        post_notice(tx, &id, &run.channel, &text, Some(&run.id))?;
        tracing::warn!(
            automation = name,
            run = run.number,
            "an automation switched itself off"
        );
        Ok(())
    }

    fn say(
        &self,
        tx: &mut Tx<'_>,
        bot: &Slug,
        text: &str,
        run: Option<&str>,
    ) -> Result<(), StoreError> {
        let id = self.ids.new_uuid().to_string();
        post_notice(tx, &id, &bot_chat(bot.as_str()), text, run)
    }
}
