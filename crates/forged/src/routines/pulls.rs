//! Pull requests and their reviews (spec §9.1).
//!
//! forged looks at the GitHub repository of each folder a routine
//! watches for them, about once a minute, and compares each pull request
//! GitHub says changed with what it wrote down when it last looked: what
//! happened in between is what starts routines. The first look only
//! writes down what is; a pull request opened before it was there all
//! along, whether that look read it or not: what happens to one it didn't
//! read is told only once it's merged or closed. A repository that can't be
//! looked at now is looked at again next time, all of it: nothing of that
//! look is written down.

use super::fire::Cause;
use super::movers::Listing;
use crate::daemon::Daemon;
use crate::github::{Github, PullRequest, Seen as Since, fetch, token};
use crate::host::{FactoryHost, Loaded};
use crate::local::Folder;
use forge_core::Slug;
use forge_core::github::{self as core, PullState, Repo, Watched, happened};
use forge_core::routine::{Event, PullEvent, Trigger, What};
use forge_store::pulls::{self, Cursor};
use forge_store::{StoreError, Tx};
use jiff::Timestamp;

/// Whether a look reads the reviews of what changed: only if a routine
/// starts on one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadsReviews {
    Read,
    Skipped,
}

/// A repository as it was looked at, before what it says is written down.
#[derive(Debug)]
pub(super) struct Pulls {
    folder: Slug,
    /// The projects that work in it, the oldest first.
    projects: Vec<Slug>,
    repo: Repo,
    cursor: Cursor,
    /// Those GitHub says changed, oldest first, each as it is now.
    changed: Vec<(PullRequest, Watched)>,
    /// Whether there's anything to write down.
    news: bool,
}

/// The repositories a routine watches for pull requests, each as it
/// is now.
pub(super) async fn see(
    daemon: &Daemon,
    host: &FactoryHost,
    loaded: &Loaded,
) -> Result<(Vec<Pulls>, Listing), StoreError> {
    let mut listing = Listing::at(daemon.now_ms());
    let Some(api) = daemon.cfg.github.api.as_deref() else {
        return Ok((Vec::new(), listing));
    };
    let starts_on = |projects: &[Slug], wanted: &dyn Fn(&[PullEvent]) -> bool| {
        loaded.factory.routines.values().any(|a| {
            let Trigger::PullRequest { on } = &a.trigger else {
                return false;
            };
            wanted(on) && a.project.as_ref().is_none_or(|p| projects.contains(p))
        })
    };
    let mut all = Vec::new();
    let places = host.workplaces();
    for (folder, projects) in places.in_use() {
        if !starts_on(&projects, &|_| true) {
            continue;
        }
        let Some(repo) = host.local.github(&folder.name) else {
            continue;
        };
        let token = match token::read(&daemon.cfg.secrets, host.id.as_str(), api) {
            Ok(Some(token)) => token,
            Ok(None) => {
                tracing::warn!(folder = %folder.name, "GitHub isn't connected on this Mac");
                listing.unread.push(folder.name.clone());
                continue;
            }
            Err(e) => {
                tracing::warn!(error = %e, "the GitHub token can't be read");
                listing.unread.push(folder.name.clone());
                continue;
            }
        };
        let reads = if starts_on(&projects, &|on| on.contains(&PullEvent::Reviewed)) {
            ReadsReviews::Read
        } else {
            ReadsReviews::Skipped
        };
        match look_at(daemon, host, api, token, (folder, projects), repo, reads).await {
            Ok(pulls) => all.push(pulls),
            Err(e) => {
                tracing::warn!(folder = %folder.name, error = %e, "its pull requests can't be looked at");
                listing.unread.push(folder.name.clone());
            }
        }
    }
    Ok((all, listing))
}

/// `repo` as it is now: those of its pull requests that changed since the
/// last look, with their reviews if they're read, and the commits of those
/// that start something fetched into its folder.
async fn look_at(
    daemon: &Daemon,
    host: &FactoryHost,
    api: &str,
    token: String,
    (folder, projects): (&Folder, Vec<Slug>),
    repo: Repo,
    reads: ReadsReviews,
) -> Result<Pulls, String> {
    let name = repo.to_string();
    let before = host
        .store
        .read(move |c| pulls::cursor(c, &name))
        .await
        .map_err(|e| e.to_string())?;
    let since = Since {
        etag: before.as_ref().and_then(|c| c.etag.clone()),
        newest: before
            .as_ref()
            .and_then(|c| c.newest.as_deref())
            .and_then(|n| n.parse().ok()),
    };
    let place = fetch::place(api, &repo);
    let github = Github::new(api, token.clone()).map_err(|e| e.to_string())?;
    let looked = github
        .look(&repo, &since)
        .await
        .map_err(|e| e.to_string())?;
    let newest = looked.seen.newest.map(|t| t.to_string());
    let mut cursor = Cursor {
        etag: looked.seen.etag,
        since: before.as_ref().map_or(newest.clone(), |c| c.since.clone()),
        newest,
    };
    let mut changed = Vec::new();
    let mut starting = Vec::new();
    let mut read = 0;
    for pull in looked.changed.into_iter().rev() {
        if crate::github::answer::check_sha(&pull.head.sha).is_err() {
            continue;
        }
        let (name, number) = (repo.to_string(), pull.number);
        let was = host
            .store
            .read(move |c| pulls::watched(c, &name, number))
            .await
            .map_err(|e| e.to_string())?;
        let updated = pull.updated_at.to_string();
        // Listed again, as the last look left it: one changed in the same
        // second as the newest it saw is. Its reviews are as they were
        // read, but what else changed in that second is new.
        let again = was.as_ref().and_then(|w| w.updated.as_deref()) == Some(updated.as_str());
        let mut reviews = was.as_ref().map_or(core::Reviews::Unread, |w| w.reviews);
        // On the first look what's there is only written down.
        if reads == ReadsReviews::Read && before.is_some() && !again {
            if read == daemon.cfg.github.reviews_a_look {
                // Looked at again from the last one read, which is seen
                // again as it was.
                let (last, _): &(PullRequest, Watched) = changed.last().ok_or("no pull request")?;
                cursor.etag = None;
                cursor.newest = Some(last.updated_at.to_string());
                break;
            }
            read += 1;
            let given = github
                .reviews(&repo, number)
                .await
                .map_err(|e| e.to_string())?;
            reviews = last_given(&given, reviews);
        }
        let state = if pull.merged_at.is_some() {
            PullState::Merged
        } else if pull.state == "closed" {
            PullState::Closed
        } else {
            PullState::Open
        };
        let head = pull.head.sha.clone();
        let now = Watched {
            head,
            state,
            reviews,
            updated: Some(updated),
        };
        if before.is_some()
            && !events(&pull, was.as_ref(), &now, cursor.since.as_deref()).is_empty()
        {
            starting.push((pull.number, now.head.clone()));
        }
        changed.push((pull, now));
    }
    match &place {
        Some(place) => fetch_heads(daemon, folder, place, &token, &starting).await,
        None => {
            tracing::warn!(folder = %folder.name, "GitHub's git address isn't known, so no pull request's commit is fetched");
        }
    }
    let news = !changed.is_empty() || before.as_ref() != Some(&cursor);
    Ok(Pulls {
        folder: folder.name.clone(),
        projects,
        repo,
        cursor,
        changed,
        news,
    })
}

/// What happened to `pull` since the last look, which saw it as `before`.
/// One opened before the first look was there all along, though that look
/// may not have read it: when it's first seen, it was only merged or
/// closed, if that was after the first look.
fn events(
    pull: &PullRequest,
    before: Option<&Watched>,
    now: &Watched,
    since: Option<&str>,
) -> Vec<PullEvent> {
    let since: Option<Timestamp> = since.and_then(|s| s.parse().ok());
    let Some(since) = since.filter(|since| before.is_none() && pull.created_at <= *since) else {
        return happened(before, now);
    };
    let ended = [pull.merged_at, pull.closed_at];
    let ended_since = ended.into_iter().flatten().any(|at| at > since);
    let was = Watched {
        state: if ended_since {
            PullState::Open
        } else {
            now.state
        },
        reviews: core::Reviews::Unread,
        ..now.clone()
    };
    happened(Some(&was), now)
}

/// The review given last of `given`, or of what was read before.
fn last_given(given: &[crate::github::Review], before: core::Reviews) -> core::Reviews {
    let newest = given
        .iter()
        .filter_map(|r| r.submitted_at.map(|at| (at, r.id)))
        .max();
    match (newest, before) {
        (Some((at, _)), core::Reviews::Last { at: was, .. }) if at <= was => before,
        (Some((at, id)), _) => core::Reviews::Last { id, at },
        (None, core::Reviews::Last { .. }) => before,
        (None, _) => core::Reviews::None,
    }
}

/// Fetch the commits of the pull requests that start something, if they
/// aren't in the folder yet, from GitHub at `place` with `token`, for their
/// runs to work on. One that can't be fetched is said, and its run fails
/// where it can't find it.
async fn fetch_heads(
    daemon: &Daemon,
    folder: &Folder,
    place: &fetch::Place,
    token: &str,
    starting: &[(u64, String)],
) {
    if starting.is_empty() {
        return;
    }
    let env = crate::worktrees::git_env(daemon, &folder.path).await;
    let mut missing = Vec::new();
    for (number, head) in starting {
        if !crate::git::has_commit(&folder.path, &env, head).await {
            missing.push(*number);
        }
    }
    if let Err(e) = fetch::pulls(&folder.path, &env, place, token, &missing).await {
        tracing::warn!(folder = %folder.name, error = %e, "pull requests' commits can't be fetched");
    }
}

impl Pulls {
    pub(super) fn is_news(&self) -> bool {
        self.news
    }

    pub(super) fn folder(&self) -> &Slug {
        &self.folder
    }

    /// Write down what was seen; what happened since the last look, unless
    /// this is the first.
    pub(super) fn take(&self, tx: &mut Tx<'_>) -> Result<Vec<(Event, Cause)>, StoreError> {
        let repo = self.repo.to_string();
        let first = pulls::cursor(tx.conn(), &repo)?.is_none();
        let mut causes = Vec::new();
        let mut now = Vec::new();
        for (pull, seen) in &self.changed {
            let before = pulls::watched(tx.conn(), &repo, pull.number)?;
            if !first {
                let since = self.cursor.since.as_deref();
                for on in events(pull, before.as_ref(), seen, since) {
                    let event = Event {
                        projects: self.projects.clone(),
                        by: None,
                        workflow_of: None,
                        what: What::PullRequest {
                            folder: self.folder.clone(),
                            number: pull.number,
                            head: seen.head.clone(),
                            on,
                            review: match seen.reviews {
                                core::Reviews::Last { id, .. } if on == PullEvent::Reviewed => {
                                    Some(id)
                                }
                                _ => None,
                            },
                        },
                    };
                    causes.push((event, Cause::pull(&self.repo, pull, on)));
                }
            }
            now.push((pull.number, seen.clone()));
        }
        pulls::looked(tx, &repo, &self.cursor, &now)?;
        Ok(causes)
    }
}
