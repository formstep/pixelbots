//! A project a bot proposes, against the factory as it is now (ADR 50): what
//! your yes would make and start, or why it can't.
//!
//! It's worked out the same way three times: as the bot proposes it, each
//! time you're shown it, and as your yes makes it. The ask holds what came
//! of it first, and [`changed`] says what's different since, so a yes never
//! starts anything the ask didn't show.

use crate::board::Starter;
use crate::copies;
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::local::Folder;
use crate::{redaction, worktrees};
use forge_core::Slug;
use forge_core::approval::ProjectChangeAsk;
use forge_core::approval::plan::{self, Goes, Pace, Placed, PlanAsk, PlanCard, Then};
use forge_core::config::Factory;
use forge_store::projects::NewProject;

/// A plan as it would be made now, with what starts its cards.
pub struct WorkedOut {
    pub plan: PlanAsk,
    pub starter: Starter,
}

/// `plan` as it would be made now, or why it can't be, in a few words that
/// both its bot and you may be told.
pub async fn work_out(
    daemon: &Daemon,
    host: &FactoryHost,
    plan: &PlanAsk,
) -> Result<WorkedOut, String> {
    let loaded = host
        .loaded()
        .map_err(|why| format!("the factory can't be used ({why})"))?;
    let factory = &loaded.factory;
    let project = forge_core::project::name(plan.project.as_str(), Some(factory))?;
    if host.projects().get(project.as_str()).is_some() {
        return Err(format!("there's a project called `{project}` already"));
    }
    has_bots(factory, &plan.bots)?;
    let folder = plan.folder.as_ref().map(|name| {
        let linked = host.local.folder(name);
        linked.ok_or_else(|| format!("no folder `{name}` is linked on this Mac"))
    });
    let pace = pace(daemon, host, folder.transpose()?).await?;
    let secrets = redaction::for_factory(daemon, host).await;
    let starter = Starter::new(daemon, host, secrets)?.with_project(&project_of(plan));
    Ok(WorkedOut {
        plan: PlanAsk {
            cards: cards(plan, pace, &starter)?,
            pace,
            ..plan.clone()
        },
        starter,
    })
}

/// The project your yes to `plan` makes.
pub fn project_of(plan: &PlanAsk) -> NewProject {
    NewProject {
        name: plan.project.clone(),
        about: plan.instructions.clone(),
        folder: plan.folder.clone(),
        columns: None,
        bots: plan.bots.clone(),
    }
}

fn has_bots(factory: &Factory, bots: &[Slug]) -> Result<(), String> {
    match bots.iter().find(|bot| !factory.bots.contains_key(*bot)) {
        Some(gone) => Err(format!("there's no bot called `{gone}`")),
        None => Ok(()),
    }
}

/// Whether cards that work in `folder` may do so at the same time.
async fn pace(daemon: &Daemon, host: &FactoryHost, folder: Option<Folder>) -> Result<Pace, String> {
    let Some(folder) = folder else {
        return Ok(Pace::SideBySide);
    };
    let env = worktrees::git_env(daemon, &folder.path).await;
    Ok(match copies::why_not(host, &folder, &env).await? {
        Some(_) => Pace::OneByOne,
        None => Pace::SideBySide,
    })
}

/// The cards of `plan` with what each waits for, does and starts.
fn cards(plan: &PlanAsk, pace: Pace, starter: &Starter) -> Result<Vec<PlanCard>, String> {
    let placed = plan.cards.iter().map(|card| Placed {
        goes: match card.then {
            Then::Backlog => Goes::Backlog,
            Then::Starts | Then::Waits => Goes::Ready,
        },
        after: card.after.clone(),
    });
    let placed: Vec<Placed> = placed.collect();
    let done = plan::work_out(&placed, pace, plan.tainted).map_err(|e| e.to_string())?;
    let each = plan.cards.iter().zip(done).enumerate();
    each.map(|(at, (card, (after, then)))| {
        let (number, bot) = (at + 1, &card.bot);
        if !plan.bots.contains(bot) {
            return Err(format!(
                "card {number} is for `{bot}`, which isn't one of the project's bots"
            ));
        }
        let cant = |why: String| format!("card {number} can't start: {why}");
        if then == Then::Starts
            && let Some(at) = starter.holds_new(plan.project.as_str())
        {
            return Err(cant(format!("{at} is on no branch")));
        }
        let work = match then {
            Then::Backlog => String::new(),
            Then::Starts | Then::Waits => {
                starter.starts(plan.project.as_str(), bot).map_err(cant)?
            }
        };
        Ok(PlanCard {
            after,
            then,
            work,
            ..card.clone()
        })
    })
    .collect()
}

/// What a plan's cards would do now that you weren't `shown`, if anything.
pub fn changed(shown: &PlanAsk, now: &PlanAsk) -> Option<String> {
    let mut each = shown.cards.iter().zip(&now.cards).enumerate();
    let (at, (_, card)) = each.find(|(_, (was, is))| was != is)?;
    let number = at + 1;
    let slower = (shown.pace, now.pace) == (Pace::SideBySide, Pace::OneByOne);
    Some(if slower {
        "its cards can't be worked on side by side any more, as its folder has no copies now".into()
    } else {
        format!("card {number} would start {} now", card.work)
    })
}

/// Why a change to a project can't be made as you're shown it, if it can't:
/// what it would change isn't as it was, or a bot is gone.
pub fn change_refused(host: &FactoryHost, change: &ProjectChangeAsk) -> Option<String> {
    let name = &change.project;
    let projects = host.projects();
    let Some(project) = projects.get(name.as_str()) else {
        return Some(format!("there's no project called `{name}`"));
    };
    let told = change.instructions.as_ref();
    if told.is_some_and(|told| told.was != project.about) {
        return Some(format!("what the bots of `{name}` are told changed since"));
    }
    let Some(bots) = &change.bots else {
        return None;
    };
    if bots.was != project.bots {
        return Some(format!("the bots of `{name}` changed since"));
    }
    match host.loaded() {
        Ok(loaded) => has_bots(&loaded.factory, &bots.now).err(),
        Err(why) => Some(format!("the factory can't be used ({why})")),
    }
}
