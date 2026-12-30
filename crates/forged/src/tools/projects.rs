//! `propose_project` and `change_project` (spec §8.4, §10.1, ADR 50): a bot
//! proposes a project with its first cards, or a change to one, and it waits
//! for you as an ask. Nothing is made until you say yes (that is
//! `rpc/approvals/plan.rs`).
//!
//! Both are only for a bot whose `bot.toml` says `projects = "ask"`, in a
//! run your own typed message started: the gate says so first
//! (`runs/agent/projects.rs`), and [`put`] again as the ask is written.
//! What a plan would do is Forge's to work out ([`crate::plans`]), never the
//! bot's to say. A bot it proposes ([`super::bots`]) is put in Waiting here
//! too, and held to more.

use super::board::requester;
use super::bots::{BotArgs, TAINTED};
use super::proposals::Proposer;
use crate::host::post_approval_notice;
use crate::new_bots;
use forge_core::Slug;
use forge_core::approval::plan::{Goes, MAX_CARD_TEXT, Pace, Placed, Proposed, ProposedCard, Then};
use forge_core::approval::{
    ApprovalKind, ApprovalStatus, Ask, BotChangeAsk, NewBotAsk, Notice, PlanAsk, ProjectChangeAsk,
    Was,
};
use forge_core::board;
use forge_core::conversation::ToolSpec;
use forge_core::diff::Change;
use forge_core::new_bot::NewBot;
use forge_core::redact::Redactor;
use forge_core::text::listed;
use forge_store::approvals::{self, NewApproval};
use forge_store::projects::Projects;
use forge_store::{Connection, StoreError, Tx, runs};
use serde::Deserialize;
use serde_json::{Value, json};

/// `propose_project`: a project, as the bot would have it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanArgs {
    pub name: String,
    pub instructions: String,
    /// Only for a bot that may propose one by itself (ADR 51).
    #[serde(default)]
    pub new_bots: Vec<BotArgs>,
    pub bots: Vec<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub cards: Vec<CardArgs>,
}

/// A card of a plan. It says nothing of what the card starts: that's worked
/// out.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardArgs {
    pub title: String,
    #[serde(default)]
    pub text: String,
    pub bot: String,
    #[serde(default)]
    pub after: Vec<usize>,
    #[serde(default)]
    pub column: Goes,
}

/// `change_project`: what a project's bots are told, or which they are.
/// Its folder and its columns can't be named.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeArgs {
    pub project: String,
    #[serde(default)]
    pub instructions: Option<String>,
    #[serde(default)]
    pub bots: Option<Vec<String>>,
}

/// A call of one of the two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectsCall {
    Propose(PlanArgs),
    Change(ChangeArgs),
}

impl ProjectsCall {
    /// What it acts on: the project, as the call names it.
    pub fn target(&self) -> &str {
        match self {
            Self::Propose(a) => a.name.trim(),
            Self::Change(a) => a.project.trim(),
        }
    }
}

/// What the model is told about `propose_project`.
pub fn propose_spec() -> (&'static str, Value) {
    (
        "Propose a project: work of several cards that belong together, with what its bots are \
         told, the bots in it, the folder it works in and its first cards. The person sees all \
         of it and nothing is made until they say yes; then all of it is made at once. Cards \
         that wait for no other start side by side. Let cards that change the same files wait \
         for each other, with `after`. For one piece of work, make a card instead.",
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "What it's called: lowercase letters, digits and `-`, e.g. `csv-export`" },
                "instructions": { "type": "string", "description": "What every bot in it is told: what it's for and what holds for all of its cards, at most 2000 characters" },
                "bots": { "type": "array", "items": { "type": "string" }, "description": "The ids of its bots: each that a card is for" },
                NEW_BOTS: super::bots::in_a_plan(),
                "folder": { "type": "string", "description": "The name of the folder on this Mac it works in, as the projects you were told of name theirs; left out, it works without files" },
                "cards": {
                    "type": "array",
                    "maxItems": 20,
                    "description": "Its first cards: the first is card 1",
                    "items": {
                        "type": "object",
                        "properties": {
                            "title": { "type": "string", "description": "One line, at most 200 characters" },
                            "text": { "type": "string", "description": "What its bot needs to know, at most 4000 characters" },
                            "bot": { "type": "string", "description": "The id of the bot it's for" },
                            "after": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "description": "The numbers of the cards that have to be done first" },
                            "column": { "type": "string", "enum": ["ready", "backlog"], "description": "`ready`, the default, starts once nothing is left to wait for; `backlog` is an idea that starts nothing" }
                        },
                        "required": ["title", "bot"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["name", "instructions", "bots"],
            "additionalProperties": false
        }),
    )
}

/// The field of a plan with the bots it brings.
const NEW_BOTS: &str = "new_bots";

/// `spec` of [`propose_spec`] for a bot that may propose no bot: it isn't
/// told of the field. A call that has it all the same is refused.
pub fn without_new_bots(spec: &mut ToolSpec) {
    if let Some(fields) = spec.parameters["properties"].as_object_mut() {
        fields.remove(NEW_BOTS);
    }
}

/// What the model is told about `change_project`.
pub fn change_spec() -> (&'static str, Value) {
    (
        "Propose a change to a project that's there: what its bots are told, or which bots are \
         in it, each whole. The person sees it as it is and as it would be, and nothing changes \
         until they say yes. Its folder and its columns are theirs to change.",
        json!({
            "type": "object",
            "properties": {
                "project": { "type": "string", "description": "The project's name" },
                "instructions": { "type": "string", "description": "All that its bots are told, not only what's new in it, at most 2000 characters" },
                "bots": { "type": "array", "items": { "type": "string" }, "description": "The ids of all its bots" }
            },
            "required": ["project"],
            "additionalProperties": false
        }),
    )
}

/// What a call that isn't your own request is told.
pub const NOT_ASKED: &str = "Only a run the person started with their own message proposes or \
    changes a project. Say in your reply what you'd propose. Nothing was proposed.";

fn not_proposed(why: impl std::fmt::Display) -> String {
    format!("Nothing was proposed: {why}.")
}

/// The plan `a` asks for, its words checked: each is shown to you whole, so
/// none may hide anything or hold a secret. What comes of its cards is for
/// [`crate::plans::work_out`]. `tainted` says whether its run had read
/// something from outside. The error is what the model is told.
pub fn plan(a: &PlanArgs, by: &str, tainted: bool, secrets: &Redactor) -> Result<Proposed, String> {
    let cards = a.cards.iter().enumerate();
    let cards = cards.map(|(at, card)| planned(at + 1, card, secrets));
    let folder = a.folder.as_deref().map(|name| {
        let named = Slug::new(name.trim());
        named.map_err(|_no_slug| {
            let name = secrets.redact(name);
            not_proposed(format!("no folder `{name}` is linked on this Mac"))
        })
    });
    let new_bots = a.new_bots.iter().map(|bot| {
        let refused =
            |why| not_proposed(format!("the new bot `{}`: {why}", secrets.redact(&bot.id)));
        super::bots::new(bot, secrets).map_err(refused)
    });
    Ok(Proposed {
        by: by.to_string(),
        project: forge_core::project::name(a.name.trim(), None).map_err(not_proposed)?,
        instructions: instructions(&a.instructions, secrets)?,
        new_bots: new_bots.collect::<Result<_, _>>()?,
        bots: bots(&a.bots, secrets)?,
        folder: folder.transpose()?,
        cards: cards.collect::<Result<_, _>>()?,
        tainted,
    })
}

fn planned(number: usize, a: &CardArgs, secrets: &Redactor) -> Result<ProposedCard, String> {
    let refused = |why: String| not_proposed(format!("card {number}: {why}"));
    let title = board::title(&a.title).map_err(|why| refused(why.to_string()))?;
    let text = a.text.trim();
    if text.chars().count() > MAX_CARD_TEXT {
        return Err(refused(format!(
            "its text has more than {MAX_CARD_TEXT} characters"
        )));
    }
    board::check_text("its text", text).map_err(|why| refused(why.to_string()))?;
    if secrets.holds_secret(&title) || secrets.holds_secret(text) {
        return Err(refused("it holds what looks like a secret".into()));
    }
    let bot = bot(&a.bot, secrets)?;
    Ok(ProposedCard {
        title,
        text: text.to_string(),
        bot,
        placed: Placed {
            goes: a.column,
            after: a.after.clone(),
        },
    })
}

/// The change to one of `projects` that `a` asks for, if it changes
/// anything; `tainted` as in [`plan`]. The error is what the model is told.
pub fn change(
    a: &ChangeArgs,
    projects: &Projects,
    by: &str,
    tainted: bool,
    secrets: &Redactor,
) -> Result<ProjectChangeAsk, String> {
    let Some(project) = projects.get(a.project.trim()) else {
        let name = secrets.redact(a.project.trim());
        return Err(not_proposed(format!("there's no project called `{name}`")));
    };
    let told = a.instructions.as_deref();
    let told = told.map(|text| instructions(text, secrets)).transpose()?;
    let bots = a
        .bots
        .as_deref()
        .map(|ids| bots(ids, secrets))
        .transpose()?;
    let change = ProjectChangeAsk {
        by: by.to_string(),
        project: project.name.clone(),
        instructions: told.filter(|now| *now != project.about).map(|now| Was {
            was: project.about.clone(),
            now,
        }),
        bots: bots.filter(|now| *now != project.bots).map(|now| Was {
            was: project.bots.clone(),
            now,
        }),
        tainted,
    };
    if change.instructions.is_none() && change.bots.is_none() {
        return Err(not_proposed("that changes nothing of the project"));
    }
    // You say yes to what you see, so all of it has to show.
    let told = change.instructions.as_ref();
    let shown = told.map(|told| Change::between(&told.was, &told.now, secrets));
    if shown.is_some_and(|shown| shown.more() > 0) {
        return Err(not_proposed(
            "what changes in its instructions has more lines than the person can be shown",
        ));
    }
    Ok(change)
}

/// What a project's bots would be told: as yours is checked
/// (`forge_core::project::about`), and with no secret in it.
fn instructions(text: &str, secrets: &Redactor) -> Result<String, String> {
    let text = forge_core::project::about(text).map_err(not_proposed)?;
    if text.is_empty() {
        return Err(not_proposed("say what the project's bots are told"));
    }
    if secrets.holds_secret(text) {
        return Err(not_proposed(
            "what its bots are told holds what looks like a secret",
        ));
    }
    Ok(text.to_string())
}

/// Bots by their ids, each once. Whether the factory has them is for
/// [`crate::plans`].
fn bots(ids: &[String], secrets: &Redactor) -> Result<Vec<Slug>, String> {
    let mut bots = Vec::new();
    for id in ids {
        let bot = bot(id, secrets)?;
        if !bots.contains(&bot) {
            bots.push(bot);
        }
    }
    Ok(bots)
}

fn bot(id: &str, secrets: &Redactor) -> Result<Slug, String> {
    let bot = Slug::new(id.trim().trim_start_matches('@'));
    bot.map_err(|_no_slug| {
        let id = secrets.redact(id);
        not_proposed(format!("there's no bot called `{id}`"))
    })
}

/// A plan or a change, checked and worked out, to put in Waiting with the
/// call's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToAsk {
    pub what: Asking,
    pub by: Proposer,
}

/// What's proposed, as you're asked about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asking {
    Plan(PlanAsk),
    Change(ProjectChangeAsk),
    NewBot(NewBotAsk),
    BotChange(BotChangeAsk),
}

impl Asking {
    /// Whether its run had read something from outside; one that had
    /// proposes no bot.
    fn tainted(&self) -> bool {
        match self {
            Self::Plan(ask) => ask.tainted,
            Self::Change(ask) => ask.tainted,
            Self::NewBot(_) | Self::BotChange(_) => false,
        }
    }

    /// The bots a yes would make.
    fn new_bots(&self) -> &[NewBot] {
        match self {
            Self::Plan(ask) => &ask.new_bots,
            Self::NewBot(ask) => std::slice::from_ref(&ask.bot),
            Self::Change(_) | Self::BotChange(_) => &[],
        }
    }

    /// Whether it makes a bot, or has one told something else.
    fn is_about_a_bot(&self) -> bool {
        matches!(self, Self::BotChange(_)) || !self.new_bots().is_empty()
    }

    /// Why it isn't proposed, if one like it waits for you: two plans for
    /// one name, two bots of one, or two changes to one project or bot
    /// can't both be made.
    fn waits(&self, conn: &Connection) -> Result<Option<String>, StoreError> {
        let waiting = |kind| approvals::of_kind(conn, kind, ApprovalStatus::Pending);
        let same = match self {
            Self::Plan(new) => waiting(ApprovalKind::Plan)?
                .iter()
                .any(|a| matches!(&a.ask, Ask::Plan(ask) if ask.project == new.project))
                .then(|| {
                    format!(
                        "a plan for a project called `{}` already waits for the person; take \
                         another name, or wait for their answer",
                        new.project
                    )
                }),
            Self::Change(new) => waiting(ApprovalKind::ProjectChange)?
                .iter()
                .any(|a| matches!(&a.ask, Ask::ProjectChange(ask) if ask.project == new.project))
                .then(|| changes_wait(&new.project)),
            Self::BotChange(new) => waiting(ApprovalKind::BotChange)?
                .iter()
                .any(|a| matches!(&a.ask, Ask::BotChange(ask) if ask.bot == new.bot))
                .then(|| changes_wait(&new.bot)),
            Self::NewBot(_) => None,
        };
        if same.is_some() || self.new_bots().is_empty() {
            return Ok(same.map(not_proposed));
        }
        let asked = new_bots::waiting(conn)?;
        let mut new = self.new_bots().iter();
        let same = new.find(|bot| asked.iter().any(|other| other.is_called_as(bot)));
        Ok(same.map(|bot| {
            not_proposed(format!(
                "a new bot called `{}` already waits for the person; take another name, or wait \
                 for their answer",
                bot.id
            ))
        }))
    }

    /// What the model is told once it's in Waiting as approval `id`.
    fn told(&self, id: i64) -> String {
        match self {
            Self::Plan(ask) => format!(
                "Proposed the project `{}` (approval {id}). Nothing is made until the person says \
                 yes to all of it; go on with your work. {}",
                ask.project,
                what_yes_does(ask)
            ),
            Self::Change(ask) => format!(
                "Proposed the change to the project `{}` (approval {id}). Nothing changes until \
                 the person says yes; go on with your work.",
                ask.project
            ),
            Self::NewBot(ask) => format!(
                "Proposed the new bot `{}` (approval {id}). Nothing is made until the person says \
                 yes, and a yes starts nothing; go on with your work.",
                ask.bot.id
            ),
            Self::BotChange(ask) => format!(
                "Proposed the new instructions for `{}` (approval {id}). Nothing changes until the \
                 person says yes; go on with your work.",
                ask.bot
            ),
        }
    }
}

/// Why a second change to the project or bot `name` isn't proposed.
fn changes_wait(name: &Slug) -> String {
    format!(
        "a change to `{name}` already waits for the person; it can be proposed again once they \
         answer it"
    )
}

/// What your yes to `ask` would start, for the bot that proposed it: so it
/// tells you no other.
fn what_yes_does(ask: &PlanAsk) -> String {
    if ask.cards.is_empty() {
        return "It has no cards, so a yes starts nothing.".into();
    }
    let routines = ask.sets_off.iter().map(|set| {
        let numbers: Vec<String> = set.cards.iter().map(ToString::to_string).collect();
        let (routine, starts) = (&set.routine, &set.starts);
        format!(
            " The person's routine `{routine}` starts {starts} on: {}.",
            listed(&numbers)
        )
    });
    let routines: String = routines.collect();
    if ask.tainted {
        return format!(
            "This run read something from outside, so a yes starts none of the cards' bots: the \
             cards go to Backlog, marked.{routines}"
        );
    }
    let cards = |then: Then| {
        let numbered = ask.cards.iter().enumerate();
        let these = numbered.filter(|(_, card)| card.then == then);
        let numbers: Vec<String> = these.map(|(at, _)| (at + 1).to_string()).collect();
        listed(&numbers)
    };
    let mut said = vec![match cards(Then::Starts) {
        starts if starts.is_empty() => "A yes starts none of the cards' bots yet".to_string(),
        starts => format!("A yes starts at once: {starts}"),
    }];
    for (then, words) in [
        (Then::Waits, "waiting for the cards before them"),
        (Then::Backlog, "in Backlog"),
    ] {
        let these = cards(then);
        if !these.is_empty() {
            said.push(format!("{words}: {these}"));
        }
    }
    let how = match (ask.pace, &ask.folder) {
        (Pace::SideBySide, Some(_)) => {
            "Its cards work side by side, each in its own copy of the repository."
        }
        (Pace::SideBySide, None) => "Its cards work side by side, without files.",
        (Pace::OneByOne, _) => {
            "Its folder has no copies for cards, so they come one after another, each once the one \
             before it is done."
        }
    };
    format!("{}. {how}{routines}", said.join("; "))
}

/// The end of a notice that something about a project or a bot would change.
pub const CHANGES_NOTHING_YET: &str = "Nothing changes until you say yes.";

/// Put a plan or a change in Waiting, in the caller's transaction, with a
/// notice where the run writes: what the model is told, and whether it was
/// proposed. Whose request the run is and what it has read are looked at
/// again here.
pub fn put(tx: &mut Tx<'_>, w: &ToAsk) -> Result<(String, bool), StoreError> {
    let run_id = w.by.run_id.as_str();
    let run = runs::get(tx.conn(), run_id)?
        .ok_or_else(|| StoreError::NotFound(format!("there's no run {run_id}")))?;
    if !requester(tx.conn(), &run)?.you_asked() {
        return Ok((NOT_ASKED.into(), false));
    }
    if run.tainted && w.what.is_about_a_bot() {
        return Ok((TAINTED.into(), false));
    }
    if run.tainted != w.what.tainted() {
        let again = "this run read something from outside meanwhile; propose it again";
        return Ok((not_proposed(again), false));
    }
    if let Some(why) = w.what.waits(tx.conn())? {
        return Ok((why, false));
    }
    let (ask, what) = match w.what.clone() {
        Asking::Plan(plan) => {
            let what = plan.what();
            (Ask::Plan(Box::new(plan)), what)
        }
        Asking::Change(change) => {
            let what = change.what();
            (Ask::ProjectChange(Box::new(change)), what)
        }
        Asking::NewBot(new) => {
            let what = new.what();
            (Ask::NewBot(Box::new(new)), what)
        }
        Asking::BotChange(change) => {
            let what = change.what();
            (Ask::BotChange(Box::new(change)), what)
        }
    };
    let new = NewApproval {
        ask: &ask,
        run_id: Some(run_id),
        call_key: None,
        requested_by: &w.by.bot,
        channel: Some(&w.by.channel),
    };
    let id = approvals::ask(tx, new)?.id;
    let until = match &w.what {
        Asking::Plan(_) | Asking::NewBot(_) => "Nothing is made until you say yes.",
        Asking::Change(_) | Asking::BotChange(_) => CHANGES_NOTHING_YET,
    };
    let text = format!("{what}; it's in Waiting (approval {id}). {until}");
    let about = Notice::Asks { id, what };
    let (notice, channel) = (&w.by.notice_id, &w.by.channel);
    post_approval_notice(tx, notice, channel, &text, Some(run_id), "bot", &about)?;
    Ok((w.what.told(id), true))
}

#[cfg(test)]
mod tests;
