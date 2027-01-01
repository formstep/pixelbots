//! Starting what a routine starts (spec §9.1), a bot or a workflow: its
//! guards, the run it starts and what that run is told, in the transaction
//! that writes down the event.

use super::Look;
use super::story::Story;
use crate::context::{self, Work};
use crate::git::branches::Moved;
use crate::github::PullRequest;
use crate::host::post_notice;
use crate::runs::opening::{Basis, Opening};
use crate::runs::{self, trust};
use crate::workflows::{Begin, StartError, Told};
use forge_core::Slug;
use forge_core::authz::Authorization;
use forge_core::chat;
use forge_core::conversation::ChatMessage;
use forge_core::github::Repo;
use forge_core::redact::Redactor;
use forge_core::routine::{
    self, Action, BREAKER, CardEvent, FireOutcome, PullEvent, Routine, Switch,
};
use forge_core::run::{MAX_DEPTH, RunMode, RunStatus, WorkspaceKind};
use forge_core::workflow::Input;
use forge_store::cards::{Authors, Card};
use forge_store::routines;
use forge_store::runs::{NewRun, Run, StartedBy};
use forge_store::workflow_runs::WorkflowRun;
use forge_store::{StoreError, Tx};

/// Something that happened, for one routine.
#[derive(Debug)]
pub(super) struct Happened<'a> {
    pub(super) routine: &'a Routine,
    /// The event's key.
    pub(super) key: String,
    /// The project it happened in or the routine names, whose chat is told
    /// of it. What it starts is in the main one if there's none.
    pub(super) project: Option<Slug>,
    pub(super) cause: Cause,
}

/// What happened, as the run it starts is told.
#[derive(Debug, Clone)]
pub(super) struct Cause {
    /// The commit its snapshot is of; the folder's newest if none.
    commit: Option<String>,
    /// What happened, in Forge's words.
    told: String,
    /// What others wrote of it, fenced as theirs.
    given: Option<String>,
    /// Why reading that taints the run.
    sources: Vec<String>,
    /// The card it's about, if it's a card's.
    card: Option<i64>,
    /// The card what comes of it is written on: that one, or the one that
    /// the run which ended was asked or worked on.
    on: Option<i64>,
    /// The pull request it's about, if it's one's.
    pull: Option<u64>,
    /// The run that did it.
    by: Option<Box<Run>>,
}

/// What a routine started.
#[derive(Debug, Clone)]
pub(crate) enum Started {
    Run(Run),
    Workflow(WorkflowRun),
}

impl Started {
    fn id(&self) -> routines::Started<'_> {
        match self {
            Self::Run(run) => routines::Started::Run(&run.id),
            Self::Workflow(run) => routines::Started::WorkflowRun(&run.id),
        }
    }
}

/// What keeps a routine from starting what it starts.
#[derive(Debug)]
struct Held {
    by: FireOutcome,
    why: String,
}

impl Held {
    /// Told where what it starts writes, or to you when you started it.
    fn why(&self, routine: &Routine) -> String {
        let (name, starts) = (&routine.name, routine.action.words());
        format!("the routine `{name}` didn't start {starts}: {}.", self.why)
    }
}

impl Cause {
    /// The run that did it, if one did.
    pub(super) fn by_run(&self) -> Option<&Run> {
        self.by.as_deref()
    }

    /// The card it's about, if it's a card's.
    pub(super) fn card_number(&self) -> Option<i64> {
        self.card
    }

    /// The same, told the card's story too.
    pub(super) fn with_story(mut self, story: Story) -> Self {
        if !story.text.is_empty() {
            let given = self.given.get_or_insert_with(String::new);
            given.push_str("\n\n");
            given.push_str(&story.text);
        }
        for source in story.sources {
            if !self.sources.contains(&source) {
                self.sources.push(source);
            }
        }
        self
    }

    fn by_hand() -> Self {
        Self {
            card: None,
            on: None,
            pull: None,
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

    /// A new commit on a branch in `folder`; `by` is the run that moved it
    /// there, if one did (ADR 13).
    pub(super) fn commit(folder: &Slug, moved: &Moved, by: Option<Run>) -> Self {
        // Whoever names a branch can write in its name.
        let plain = |c: char| c.is_ascii_alphanumeric() || "/._-".contains(c);
        let branch = if moved.branch.chars().all(plain) {
            format!("the branch `{}`", moved.branch)
        } else {
            "a branch".into()
        };
        Self {
            card: None,
            on: None,
            pull: None,
            commit: Some(moved.sha.clone()),
            told: format!(
                "{branch} in the folder `{folder}` has a new commit, {}",
                moved.sha
            ),
            given: None,
            sources: Vec::new(),
            by: by.map(Box::new),
        }
    }

    /// What happened to `card`; `by` is the run that made it, if one did.
    pub(super) fn card(card: &Card, authors: &Authors, on: CardEvent, by: Option<Run>) -> Self {
        let did = match on {
            CardEvent::Created => "was made",
            CardEvent::Moved => "was moved",
            CardEvent::Assigned => "was assigned",
        };
        Self {
            card: Some(card.number),
            on: Some(card.number),
            pull: None,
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
            card: None,
            on: run.card.or_else(|| chat::Place::card_of(&run.channel)),
            pull: None,
            commit: None,
            told: format!("run #{} of the bot `{}` {how}", run.number, run.bot),
            given: said.map(|text| context::said_last(&run.bot, text)),
            sources,
            by: Some(Box::new(run)),
        }
    }

    pub(super) fn due(at: &jiff::Zoned) -> Self {
        Self {
            card: None,
            on: None,
            pull: None,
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
    pub(super) fn pull(repo: &Repo, pull: &PullRequest, on: PullEvent) -> Self {
        let did = match on {
            PullEvent::Opened => "was opened",
            PullEvent::Updated => "has new commits",
            PullEvent::Reviewed => "was reviewed",
            PullEvent::Merged => "was merged",
            PullEvent::Closed => "was closed",
        };
        let number = pull.number;
        Self {
            card: None,
            on: None,
            pull: Some(number),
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
    /// Start what the routine that `happened` is for starts, unless it did
    /// already, or its guards say no, or its workflow can't start; the
    /// event is then written down with why. One that's off, or paused, is
    /// as if nothing happened.
    pub(super) fn fire(
        &self,
        tx: &mut Tx<'_>,
        happened: &Happened<'_>,
        secrets: &Redactor,
    ) -> Result<Option<Started>, StoreError> {
        let (routine, key) = (happened.routine, happened.key.as_str());
        let name = routine.name.as_str();
        if routines::paused_at(tx.conn())?.is_some()
            || routines::state(tx.conn(), name, routine.first_switch())?.switch != Switch::On
            || routines::has_fired(tx.conn(), name, key)?
        {
            return Ok(None);
        }
        let held = match self.held_back(tx, happened)? {
            Some(held) => held,
            None => match self.start(tx, happened, secrets)? {
                Ok(started) => return Ok(Some(started)),
                Err(held) => held,
            },
        };
        if !self.said_today(tx, routine, held.by)? {
            self.say(tx, happened, &held.why(routine), None)?;
        }
        routines::fired(tx, name, key, held.by, None)?;
        Ok(None)
    }

    /// Start what `routine` starts because you said so: what happened
    /// doesn't matter, nor whether it's switched on, but its guards hold.
    pub(super) fn by_hand(
        &self,
        tx: &mut Tx<'_>,
        routine: &Routine,
        secrets: &Redactor,
    ) -> Result<Result<Started, String>, StoreError> {
        if routines::paused_at(tx.conn())?.is_some() {
            return Ok(Err("every routine is paused. Let them start again with \
                           `pixelbots routine resume-all`."
                .into()));
        }
        if matches!(routine.trigger, routine::Trigger::Backlog { .. }) {
            return Ok(Err("this routine picks cards automatically when switched on. Move one to Ready to start it by hand.".into()));
        }
        let happened = Happened {
            routine,
            key: routine::by_hand(&self.ids.new_uuid().to_string()),
            project: routine.project.clone(),
            cause: Cause::by_hand(),
        };
        if let Some(held) = self.held_back(tx, &happened)? {
            return Ok(Err(held.why(routine)));
        }
        let started = self.start(tx, &happened, secrets)?;
        Ok(started.map_err(|held| held.why(routine)))
    }

    /// Start its bot or its workflow, or say why its workflow can't start,
    /// having written nothing.
    fn start(
        &self,
        tx: &mut Tx<'_>,
        happened: &Happened<'_>,
        secrets: &Redactor,
    ) -> Result<Result<Started, Held>, StoreError> {
        let (routine, key) = (happened.routine, happened.key.as_str());
        let name = routine.name.as_str();
        let started = match &routine.action {
            Action::Bot(bot) => Started::Run(self.queue(tx, happened, bot, secrets)?),
            Action::Workflow(workflow) => match self.flow(tx, happened, workflow) {
                Ok(run) => Started::Workflow(run),
                Err(StartError::Refused(why)) => {
                    let by = FireOutcome::Refused;
                    return Ok(Err(Held { by, why }));
                }
                Err(StartError::Store(e)) => return Err(e),
            },
        };
        routines::fired(tx, name, key, FireOutcome::Started, Some(started.id()))?;
        tracing::info!(
            routine = name,
            event = key,
            "a routine started {}",
            routine.action.words()
        );
        Ok(Ok(started))
    }

    /// Start a run of `workflow` for what happened, which each of its steps
    /// is told, in the chain of the run that did it.
    fn flow(
        &self,
        tx: &mut Tx<'_>,
        happened: &Happened<'_>,
        workflow: &Slug,
    ) -> Result<WorkflowRun, StartError> {
        let (routine, cause) = (happened.routine, &happened.cause);
        let name = routine.name.as_str();
        let factory = &self.loaded.factory;
        // One that starts from the card is given it as it is, by its steps.
        let input = factory.workflows.get(workflow).map(|w| w.input);
        let takes_card = input == Some(Input::Card);
        let (given, sources) = if takes_card {
            (None, Vec::new())
        } else {
            (cause.given.clone(), cause.sources.clone())
        };
        let begin = Begin {
            workflow: workflow.clone(),
            project: self.works_in(happened).to_string(),
            commit: cause.commit.clone(),
            told_in: self.told_in(tx, happened)?,
            card: cause.card.filter(|_| takes_card),
            pull_request: cause.pull.filter(|_| input == Some(Input::PullRequest)),
            authorization: Authorization::StandingPolicy,
            chain: cause.by.as_ref().map(|r| (r.root_id.clone(), r.depth + 1)),
            told: Some(Told {
                routine: name.into(),
                what: cause.told.clone(),
                given,
                sources,
            }),
        };
        let run = self.starting.begin(tx, &begin)?;
        let text = format!(
            "the routine `{name}` started the workflow `{workflow}` as workflow run #{}: {}.",
            run.number, cause.told
        );
        self.say(tx, happened, &text, None)?;
        Ok(run)
    }

    /// A backlog pick uses the same project and daily budgets as an event.
    /// A temporary hold leaves the card available for a later look.
    pub(super) fn can_pick(&self, tx: &Tx<'_>, routine: &Routine) -> Result<bool, StoreError> {
        let Some(project) = routine.project.as_ref() else {
            return Ok(false);
        };
        Ok(self.guard(tx, routine, project)?.is_none())
    }

    /// What keeps the routine from starting a run for what `happened`, if
    /// anything.
    fn held_back(&self, tx: &Tx<'_>, happened: &Happened<'_>) -> Result<Option<Held>, StoreError> {
        let (routine, cause) = (happened.routine, &happened.cause);
        let held = |by, why| Ok(Some(Held { by, why }));
        if let Some(by) = &cause.by
            && by.depth >= MAX_DEPTH
        {
            return held(
                FireOutcome::TooDeep,
                format!(
                    "routines starting each other led to run #{}, and they do so {MAX_DEPTH} \
                     deep at most",
                    by.number
                ),
            );
        }
        self.guard(tx, routine, self.works_in(happened))
    }

    fn guard(
        &self,
        tx: &Tx<'_>,
        routine: &Routine,
        project: &Slug,
    ) -> Result<Option<Held>, StoreError> {
        let held = |by, why| Ok(Some(Held { by, why }));
        let (name, today) = (routine.name.as_str(), self.today());
        if let Some(most) = routine.guards.daily_tokens {
            let used = routines::tokens_since(tx.conn(), name, today)?;
            if used >= most {
                return held(
                    FireOutcome::OverBudget,
                    format!(
                        "it used {used} tokens today, and may use {most} (`daily_tokens` in \
                         routines/{name}.toml). It goes on tomorrow"
                    ),
                );
            }
        }
        let most = self.loaded.factory.forge.budgets.daily_tokens;
        let used = routines::all_tokens_since(tx.conn(), today)?;
        if used >= most {
            return held(
                FireOutcome::FactoryOverBudget,
                format!(
                    "the factory's runs used {used} tokens today, and routines start nothing \
                     over {most} (`daily_tokens` in forge.toml). They go on tomorrow"
                ),
            );
        }
        match self.places.find(project.as_str()) {
            Ok(_) => Ok(None),
            Err(why) => held(FireOutcome::NoProject, why),
        }
    }

    /// Queue the run of `bot`, told what happened and what to do about
    /// it.
    fn queue(
        &self,
        tx: &mut Tx<'_>,
        happened: &Happened<'_>,
        bot: &Slug,
        secrets: &Redactor,
    ) -> Result<Run, StoreError> {
        let (routine, cause) = (happened.routine, &happened.cause);
        let factory = &self.loaded.factory;
        let id = bot.as_str();
        let bot = self.loaded.bot(id)?;
        let project = self.works_in(happened).as_str();
        let folder = self
            .places
            .find(project)
            .map_err(StoreError::Conflict)?
            .folder;
        let workspace = if folder.is_some() {
            WorkspaceKind::Snapshot
        } else {
            WorkspaceKind::None
        };
        let mode = RunMode::Automated;
        let place = self.told_in(tx, happened)?;
        let basis = Basis {
            factory,
            bot,
            mode,
            work: Work::on(self.places.projects(), project, workspace),
            you: self.you.as_ref(),
            history: &[],
            request: &routine.instruction,
            secrets,
        };
        let mut opening = Opening::of(tx.conn(), &basis)?;
        opening.push(ChatMessage::user(context::automated(
            routine,
            &cause.told,
            cause.given.as_deref(),
            &place,
        )));
        opening.read(cause.sources.clone());
        let (budget, budget_tokens) = runs::budgets_for(factory, id);
        let run_id = self.ids.new_uuid().to_string();
        let at = self.worktrees.join(&run_id);
        let new = NewRun {
            id: &run_id,
            bot: id,
            channel: &place,
            authorization: Authorization::StandingPolicy,
            mode,
            workspace,
            started_by: StartedBy::Routine {
                name: routine.name.as_str(),
                commit: cause.commit.as_deref(),
                by: cause.by_run(),
            },
            config_snapshot: &self.loaded.snapshot,
            budget_tokens,
            budget: budget.as_ref(),
            project,
            workspace_path: folder.and_then(|_| at.to_str()),
        };
        let run = opening.queue(tx, new)?;
        let text = format!(
            "the routine `{}` started {id} as run #{}: {}.",
            routine.name, run.number, cause.told
        );
        self.say(tx, happened, &text, Some(&run.id))?;
        Ok(run)
    }

    /// Whether the same already held it back today, so you were told.
    fn said_today(
        &self,
        tx: &Tx<'_>,
        routine: &Routine,
        by: FireOutcome,
    ) -> Result<bool, StoreError> {
        let newest = routines::fires(tx.conn(), routine.name.as_str(), 1)?;
        Ok(newest
            .first()
            .is_some_and(|f| f.outcome == by && f.fired_at_ms >= self.today()))
    }

    /// When today began here.
    fn today(&self) -> i64 {
        self.here.day_began(self.now.as_millisecond())
    }

    /// Switch a routine off once its runs failed [`BREAKER`] times in a
    /// row; `run` just ended.
    pub(super) fn trip(&self, tx: &mut Tx<'_>, run: &Run) -> Result<(), StoreError> {
        let Some(name) = run.routine.as_deref() else {
            return Ok(());
        };
        // Started by hand, it may be one that's off; one gone from the
        // factory since is taken as it was on.
        let first = self
            .loaded
            .factory
            .routines
            .get(name)
            .map_or(Switch::On, Routine::first_switch);
        if run.status != RunStatus::Failed
            || routines::state(tx.conn(), name, first)?.switch != Switch::On
            || routines::failures_in_a_row(tx.conn(), name)? < BREAKER
        {
            return Ok(());
        }
        routines::switch(tx, name, Switch::Tripped)?;
        let text = format!(
            "the routine `{name}` failed {BREAKER} times in a row, last in run #{}, so it \
             switched itself off. Switch it on again with `pixelbots routine on {name}`.",
            run.number
        );
        let id = self.ids.new_uuid().to_string();
        post_notice(tx, &id, &run.channel, &text, Some(&run.id))?;
        tracing::warn!(
            routine = name,
            run = run.number,
            "a routine switched itself off"
        );
        Ok(())
    }

    /// Tell what came of what `happened` where what it starts writes too.
    fn say(
        &self,
        tx: &mut Tx<'_>,
        happened: &Happened<'_>,
        text: &str,
        run: Option<&str>,
    ) -> Result<(), StoreError> {
        let id = self.ids.new_uuid().to_string();
        let place = self.told_in(tx, happened)?;
        post_notice(tx, &id, &place, text, run)
    }

    /// Where what `happened` is told, and what it starts writes.
    fn told_in(&self, tx: &Tx<'_>, happened: &Happened<'_>) -> Result<String, StoreError> {
        let project = happened.project.as_ref().map(Slug::as_str);
        self.places.told_in(tx.conn(), happened.cause.on, project)
    }

    /// The project that what `happened` starts is in.
    fn works_in<'h>(&'h self, happened: &'h Happened<'_>) -> &'h Slug {
        let main = || &self.places.projects().main().name;
        happened.project.as_ref().unwrap_or_else(main)
    }
}
