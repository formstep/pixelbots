//! What a card's work would find on its way in, read now (spec §10.1): for
//! the ask whether the card is done, which says what a yes does, and for
//! whoever looks at the card. Nothing here changes anything, and what comes
//! in is decided anew as it does ([`super::arriving`]).

use crate::daemon::Daemon;
use crate::git::{copying, merging, step};
use crate::host::FactoryHost;
use crate::worktrees;
use forge_core::approval::{DoneAsk, DoneBranch, EditedFile};
use forge_core::arrival::YourFiles;
use forge_store::card_copies::{self, Copy};
use forge_store::{StoreError, card_arrivals};
use std::collections::HashSet;
use std::path::Path;

/// What a card's branch changed, and how a yes would bring it in.
#[derive(Debug, Default)]
pub struct Outlook {
    /// The files it changed; `None` if that can't be read.
    pub files: Option<Vec<Changed>>,
    /// Those that are other than when you last said yes.
    pub new: Vec<EditedFile>,
    /// `None` if Forge merges nothing, or it can't be told.
    pub way: Option<Way>,
}

/// A file a card's branch changed.
#[derive(Debug)]
pub struct Changed {
    pub file: EditedFile,
    /// The branch it goes back to changed it too since.
    pub both: bool,
}

/// The way into the branch.
#[derive(Debug)]
pub struct Way {
    pub checks: Vec<String>,
    /// The last card that comes in there before it.
    pub after: Option<i64>,
    /// How many commits the branch has that the card's hasn't.
    pub ahead: u32,
    /// Your checkout.
    pub folder: String,
    pub yours: YourFiles,
    /// Your files that aren't committed and that it changes.
    pub blocked_by: Vec<String>,
    pub place: Place,
}

/// Where it goes back to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    There,
    /// The branch is gone.
    Gone,
    /// The folder isn't linked any more.
    Unlinked,
}

/// What `ask` is about, as it is now; `None` if its card's work is on no
/// branch.
pub async fn of_ask(
    daemon: &Daemon,
    host: &FactoryHost,
    ask: &DoneAsk,
) -> Result<Option<Outlook>, StoreError> {
    let card = ask.card;
    let read = move |c: &forge_store::Connection| {
        let copy = card_copies::of_card(c, card)?;
        Ok((copy, card_arrivals::coming(c)?))
    };
    let (copy, coming) = host.store.read(read).await?;
    let (Some(branch), Some(copy)) = (&ask.branch, copy) else {
        return Ok(None);
    };
    let agreed = ask.agreed.as_ref().map(|agreed| agreed.tip.as_str());
    let mut seen = seen(daemon, host, &copy, branch, agreed).await;
    if let Some(way) = &mut seen.way {
        let before = coming
            .iter()
            .rfind(|other| other.repository == copy.repository && other.card != card);
        way.after = before.map(|other| other.card);
    }
    Ok(Some(seen))
}

async fn seen(
    daemon: &Daemon,
    host: &FactoryHost,
    copy: &Copy,
    branch: &DoneBranch,
    agreed: Option<&str>,
) -> Outlook {
    let dir = Path::new(&copy.repository);
    let env = worktrees::git_env(daemon, dir).await;
    let left = copying::left_at(dir, &env, (&branch.onto, &copy.base), &branch.tip).await;
    let files = copying::between(dir, &env, &left, &branch.tip).await;
    let files = files
        .inspect_err(|e| tracing::warn!(card = copy.card, error = %e, "what it changed is unread"))
        .ok();
    let new = match (agreed, &files) {
        (Some(agreed), Some(files)) => {
            let since = copying::between(dir, &env, agreed, &branch.tip).await;
            let mut since = since.unwrap_or_default();
            // What came with a merge of the branch it goes back to isn't the
            // card's.
            since.retain(|new| files.iter().any(|file| file.path == new.path));
            since
        }
        _ => Vec::new(),
    };
    let goes_to = copying::branch(dir, &env, &branch.onto).await;
    let mut theirs = HashSet::new();
    if let Ok(Some(onto)) = &goes_to {
        let changed = step::changed(dir, &env, &left, &onto.tip).await;
        theirs.extend(changed.unwrap_or_default());
    }
    let way = match goes_to {
        Ok(_) if branch.by_pull_request => None,
        Ok(onto) => {
            let paths = files.iter().flatten().map(|file| file.path.clone());
            way(daemon, host, copy, (&branch.tip, onto), paths.collect()).await
        }
        Err(_) => None,
    };
    let changed = files.map(|files| {
        let one = |file: EditedFile| Changed {
            both: theirs.contains(&file.path),
            file,
        };
        files.into_iter().map(one).collect()
    });
    Outlook {
        files: changed,
        new,
        way,
    }
}

/// The way of the commit `tip` into the branch `copy` goes back to, `onto`
/// as it is now, whose `paths` it changes.
async fn way(
    daemon: &Daemon,
    host: &FactoryHost,
    copy: &Copy,
    (tip, onto): (&str, Option<copying::Branch>),
    paths: HashSet<String>,
) -> Option<Way> {
    let dir = Path::new(&copy.repository);
    let env = worktrees::git_env(daemon, dir).await;
    let linked = host.local.folders().into_iter().find(|f| f.path == dir);
    let (mut ahead, mut blocked_by) = (0, Vec::new());
    if let Some(onto) = &onto {
        ahead = copying::ahead(dir, &env, &onto.tip, tip).await.ok()?;
        if let Some(on_it) = onto.checked_out.as_ref().filter(|at| at.is_dir()) {
            let env = worktrees::git_env(daemon, on_it).await;
            blocked_by = merging::yours_among(on_it, &env, &paths).await.ok()?;
        }
    }
    let place = match (&linked, &onto) {
        (None, _) => Place::Unlinked,
        (_, None) => Place::Gone,
        (Some(_), Some(_)) => Place::There,
    };
    Some(Way {
        checks: linked.map_or_else(Vec::new, |f| host.local.copying(&f.name).checks),
        after: None,
        ahead,
        folder: copy.repository.clone(),
        yours: yours(daemon, dir, &copy.onto).await,
        blocked_by,
        place,
    })
}

/// What becomes of the files in your checkout `dir` as the branch `onto`
/// moves.
pub async fn yours(daemon: &Daemon, dir: &Path, onto: &str) -> YourFiles {
    let env = worktrees::git_env(daemon, dir).await;
    match copying::on_branch(dir, &env).await {
        Some(branch) if branch == onto => YourFiles::Along,
        Some(branch) => YourFiles::OnBranch(branch),
        None => YourFiles::OnNone,
    }
}
