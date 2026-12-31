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
use crate::host::{FactoryHost, Loaded};
use crate::local::Folder;
use crate::{new_bots, redaction, worktrees};
use forge_core::Slug;
use forge_core::approval::ProjectChangeAsk;
use forge_core::approval::plan::{
    self, Pace, Placed, PlanAsk, PlanCard, PlanFolder, PlanSetsOff, Proposed, Then,
};
use forge_core::board::Who;
use forge_core::config::Factory;
use forge_core::text::listed;
use forge_store::projects::NewProject;
use forge_store::{Connection, StoreError};
use std::path::Path;
use std::sync::Arc;

/// A plan as it would be made now, with the project it makes and what starts
/// its cards.
pub struct WorkedOut {
    pub plan: PlanAsk,
    pub project: NewProject,
    pub starter: Starter,
    /// The factory with the plan's new bots in it.
    pub loaded: Arc<Loaded>,
}

/// What `proposed` would make now, or why it can't be made, in a few words
/// that both its bot and you may be told.
pub async fn work_out(
    daemon: &Daemon,
    host: &FactoryHost,
    proposed: Proposed,
) -> Result<WorkedOut, String> {
    let loaded = in_use(host)?;
    let loaded = match proposed.new_bots.as_slice() {
        [] => loaded,
        new => new_bots::joined(daemon, host, &loaded, new)?,
    };
    let factory = &loaded.factory;
    let name = forge_core::project::name(proposed.project.as_str(), Some(factory))?;
    if host.projects().get(name.as_str()).is_some() {
        return Err(format!("there's a project called `{name}` already"));
    }
    has_bots(factory, &proposed.bots)?;
    let mut new = proposed.new_bots.iter();
    if let Some(other) = new.find(|bot| !proposed.bots.contains(&bot.id)) {
        return Err(format!(
            "the new bot `{}` isn't one of the project's bots",
            other.id
        ));
    }
    let folder = proposed.folder.as_ref().map(|name| {
        let linked = host.local.folder(name);
        linked.ok_or_else(|| format!("no folder `{name}` is linked on this Mac"))
    });
    let folder = folder.transpose()?;
    let pace = pace(daemon, host, folder.as_ref()).await?;
    let project = NewProject {
        name: proposed.project.clone(),
        about: proposed.instructions.clone(),
        folder: proposed.folder.clone(),
        columns: None,
        bots: proposed.bots.clone(),
    };
    let secrets = redaction::for_factory(daemon, host).await;
    let starter = Starter::with(daemon, host, Arc::clone(&loaded), secrets).with_project(&project);
    let cards = cards(&proposed, pace, &starter)?;
    let by = Slug::new(&proposed.by).map_err(|e| e.to_string())?;
    let named = proposed.project.clone();
    let read = move |conn: &Connection| {
        let sets_off = sets_off(conn, &starter, &named, &by, &cards)?;
        Ok((sets_off, cards, starter))
    };
    let read = host.store.read(read).await;
    let (sets_off, cards, starter) =
        read.map_err(|e| format!("which routines it sets off can't be read ({e})"))?;
    Ok(WorkedOut {
        plan: PlanAsk {
            by: proposed.by,
            project: proposed.project,
            instructions: proposed.instructions,
            new_bots: proposed.new_bots,
            bots: proposed.bots,
            folder: folder.map(|folder| PlanFolder {
                name: folder.name,
                path: folder.path,
            }),
            cards,
            pace,
            sets_off,
            tainted: proposed.tainted,
        },
        project,
        starter,
        loaded,
    })
}

/// The factory as it's in use, or why it isn't.
pub fn in_use(host: &FactoryHost) -> Result<Arc<Loaded>, String> {
    let loaded = host.loaded();
    loaded.map_err(|why| format!("the factory can't be used ({why})"))
}

/// The routines that making `cards` in `project` sets off, each with the
/// cards it starts on.
fn sets_off(
    conn: &Connection,
    starter: &Starter,
    project: &Slug,
    by: &Slug,
    cards: &[PlanCard],
) -> Result<Vec<PlanSetsOff>, StoreError> {
    let mut all: Vec<PlanSetsOff> = Vec::new();
    for (at, card) in cards.iter().enumerate() {
        let by = Who::Bot(by.clone());
        for set in starter.sets_off_new(conn, project.as_str(), by, card.then)? {
            match all.iter_mut().find(|known| known.routine == set.routine) {
                Some(known) => known.cards.push(at + 1),
                None => all.push(PlanSetsOff {
                    routine: set.routine,
                    starts: set.starts,
                    cards: vec![at + 1],
                }),
            }
        }
    }
    Ok(all)
}

fn has_bots(factory: &Factory, bots: &[Slug]) -> Result<(), String> {
    match bots.iter().find(|bot| !factory.bots.contains_key(*bot)) {
        Some(gone) => Err(format!("there's no bot called `{gone}`")),
        None => Ok(()),
    }
}

/// Whether cards that work in `folder` may do so at the same time.
async fn pace(
    daemon: &Daemon,
    host: &FactoryHost,
    folder: Option<&Folder>,
) -> Result<Pace, String> {
    let Some(folder) = folder else {
        return Ok(Pace::SideBySide);
    };
    let env = worktrees::git_env(daemon, &folder.path).await;
    Ok(match copies::why_not(host, folder, &env).await? {
        Some(_) => Pace::OneByOne,
        None => Pace::SideBySide,
    })
}

/// The cards of `proposed` with what each waits for, does and starts.
fn cards(proposed: &Proposed, pace: Pace, starter: &Starter) -> Result<Vec<PlanCard>, String> {
    let project = proposed.project.as_str();
    let placed: Vec<Placed> = proposed.cards.iter().map(|c| c.placed.clone()).collect();
    let done = plan::work_out(&placed, pace, proposed.tainted).map_err(|e| e.to_string())?;
    let each = proposed.cards.iter().zip(done).enumerate();
    each.map(|(at, (card, (after, then)))| {
        let (number, bot) = (at + 1, &card.bot);
        if !proposed.bots.contains(bot) {
            return Err(format!(
                "card {number} is for `{bot}`, which isn't one of the project's bots"
            ));
        }
        let cant = |why: String| format!("card {number} can't start: {why}");
        if then == Then::Starts
            && let Some(at) = starter.holds_new(project)
        {
            return Err(cant(format!("{at} is on no branch")));
        }
        let work = match then {
            Then::Backlog => String::new(),
            Then::Starts | Then::Waits => starter.starts(project, bot).map_err(cant)?,
        };
        Ok(PlanCard {
            title: card.title.clone(),
            text: card.text.clone(),
            bot: bot.clone(),
            after,
            then,
            work,
        })
    })
    .collect()
}

/// What a yes to a plan would do now that you weren't `shown`, if anything:
/// work in another folder, or start something else.
pub fn changed(shown: &PlanAsk, now: &PlanAsk) -> Option<String> {
    if let Some(folder) = now.folder.as_ref().filter(|_| shown.folder != now.folder) {
        return Some(format!(
            "the folder `{}` is somewhere else now: {}",
            folder.name,
            from_home(&folder.path)
        ));
    }
    let mut each = shown.cards.iter().zip(&now.cards).enumerate();
    if let Some((at, (_, card))) = each.find(|(_, (was, is))| was != is) {
        let number = at + 1;
        let slower = (shown.pace, now.pace) == (Pace::SideBySide, Pace::OneByOne);
        return Some(if slower {
            "its cards can't be worked on side by side any more, as its folder has no copies now"
                .into()
        } else {
            format!("card {number} would start {} now", card.work)
        });
    }
    routines_changed(&shown.sets_off, &now.sets_off)
}

/// Which routine a yes sets off otherwise than was `shown`, if one does.
fn routines_changed(shown: &[PlanSetsOff], now: &[PlanSetsOff]) -> Option<String> {
    if let Some(new) = now.iter().find(|set| !shown.contains(set)) {
        let numbers: Vec<String> = new.cards.iter().map(ToString::to_string).collect();
        let cards = if numbers.len() == 1 { "card" } else { "cards" };
        return Some(format!(
            "the routine `{}` would start {} on {cards} {} now",
            new.routine,
            new.starts,
            listed(&numbers)
        ));
    }
    let gone = shown.iter().find(|set| !now.contains(set))?;
    Some(format!(
        "the routine `{}` would start nothing now",
        gone.routine
    ))
}

/// `path` as you know it, with your home folder as `~`.
pub fn from_home(path: &Path) -> String {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty());
    let inside = home.and_then(|home| path.strip_prefix(home).ok());
    match inside {
        Some(inside) => Path::new("~").join(inside).display().to_string(),
        None => path.display().to_string(),
    }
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
    let in_use = in_use(host);
    in_use
        .and_then(|loaded| has_bots(&loaded.factory, &bots.now))
        .err()
}
