//! Pull requests and their reviews (spec §9.1).
//!
//! forged looks at the GitHub repository of each project an automation
//! watches for them, about once a minute, and compares each pull request
//! GitHub says changed with what it wrote down when it last looked: what
//! happened in between is what starts automations. The first look only
//! writes down what is; a pull request opened before it was there all
//! along, whether that look read it or not: what happens to one it didn't
//! read is told only once it's merged or closed. A repository that can't be
//! looked at now is looked at again next time, all of it: nothing of that
//! look is written down.

use super::fire::Cause;
use crate::daemon::Daemon;
use crate::github::{Github, PullRequest, Seen as Since, fetch, token};
use crate::host::{FactoryHost, Loaded};
use crate::local::Project;
use forge_core::Slug;
use forge_core::automation::{Event, PullEvent, Trigger, What};
use forge_core::board::Who;
use forge_core::github::{PullState, Repo, Watched, happened};
use forge_store::pulls::{self, Cursor};
use forge_store::{StoreError, Tx};
use jiff::Timestamp;
use std::collections::HashMap;

/// Whether a look reads the reviews of what changed: only if an automation
/// starts on one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reviews {
    Read,
    Skipped,
}

/// A repository as it was looked at, before what it says is written down.
#[derive(Debug)]
pub(super) struct Pulls {
    project: Slug,
    repo: Repo,
    cursor: Cursor,
    /// Those GitHub says changed, oldest first, each as it is now.
    changed: Vec<(PullRequest, Watched)>,
    /// The run whose commit each of those that start something is at, by
    /// the pull request's number, if one made it.
    made: HashMap<u64, i64>,
    /// Whether there's anything to write down.
    news: bool,
}

/// The repositories an automation watches for pull requests, each as it
/// is now.
pub(super) async fn see(
    daemon: &Daemon,
    host: &FactoryHost,
    loaded: &Loaded,
) -> Result<Vec<Pulls>, StoreError> {
    let Some(api) = daemon.cfg.github.api.as_deref() else {
        return Ok(Vec::new());
    };
    let starts_on = |project: &Project, wanted: &dyn Fn(&[PullEvent]) -> bool| {
        loaded.factory.automations.values().any(|a| {
            let Trigger::PullRequest { on } = &a.trigger else {
                return false;
            };
            wanted(on) && a.project.as_ref().is_none_or(|p| *p == project.id)
        })
    };
    let mut all = Vec::new();
    for project in host.local.projects() {
        if !starts_on(&project, &|_| true) {
            continue;
        }
        let Some(repo) = host.local.github(&project.id) else {
            continue;
        };
        let token = match token::read(&daemon.cfg.secrets, host.id.as_str(), api) {
            Ok(Some(token)) => token,
            Ok(None) => {
                tracing::warn!(project = %project.id, "GitHub isn't connected on this Mac");
                continue;
            }
            Err(e) => {
                tracing::warn!(error = %e, "the GitHub token can't be read");
                continue;
            }
        };
        let reviews = if starts_on(&project, &|on| on.contains(&PullEvent::Reviewed)) {
            Reviews::Read
        } else {
            Reviews::Skipped
        };
        match look_at(daemon, host, api, token, &project, repo, reviews).await {
            Ok(pulls) => all.push(pulls),
            Err(e) => {
                tracing::warn!(project = %project.id, error = %e, "its pull requests can't be looked at");
            }
        }
    }
    Ok(all)
}

/// `repo` as it is now: those of its pull requests that changed since the
/// last look, with their reviews if they're read, and the commits of those
/// that start something fetched.
async fn look_at(
    daemon: &Daemon,
    host: &FactoryHost,
    api: &str,
    token: String,
    project: &Project,
    repo: Repo,
    reviews: Reviews,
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
        // second as the newest it saw is.
        if was.as_ref().and_then(|w| w.updated.as_deref()) == Some(updated.as_str()) {
            continue;
        }
        let mut review = was.as_ref().and_then(|w| w.review);
        // On the first look what's there is only written down.
        if reviews == Reviews::Read && before.is_some() {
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
            let newest = given
                .iter()
                .filter(|r| r.state != "PENDING")
                .map(|r| r.id)
                .max();
            review = Some(newest.unwrap_or(0).max(review.unwrap_or(0)));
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
            review,
            updated: Some(updated),
        };
        if before.is_some()
            && !events(&pull, was.as_ref(), &now, cursor.since.as_deref()).is_empty()
        {
            starting.push((pull.number, now.head.clone()));
        }
        changed.push((pull, now));
    }
    let made = heads(daemon, project, place.as_ref(), &token, &starting).await;
    let news = !changed.is_empty() || before.as_ref() != Some(&cursor);
    Ok(Pulls {
        project: project.id.clone(),
        repo,
        cursor,
        changed,
        made,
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
        review: None,
        ..now.clone()
    };
    happened(Some(&was), now)
}

/// The commits the pull requests that start something are at, fetched
/// from GitHub at `place` if it's known, and the runs that made them, as
/// their `Forge-Run` trailers say. One that can't be read was made by none.
async fn heads(
    daemon: &Daemon,
    project: &Project,
    place: Option<&fetch::Place>,
    token: &str,
    starting: &[(u64, String)],
) -> HashMap<u64, i64> {
    match place {
        Some(place) => fetch_heads(daemon, project, place, token, starting).await,
        None => {
            tracing::warn!(project = %project.id, "GitHub's git address isn't known, so no pull request's commit is fetched");
        }
    }
    let mut made = HashMap::new();
    if starting.is_empty() {
        return made;
    }
    let env = crate::worktrees::git_env(daemon, &project.path).await;
    for (number, head) in starting {
        if let Ok(Some(run)) = crate::git::branches::made_by(&project.path, &env, head).await {
            made.insert(*number, run);
        }
    }
    made
}

/// Fetch the commits of the pull requests that start something, if they
/// aren't in the project yet, from GitHub at `place` with `token`, for their
/// runs to work on. One that can't be fetched is said, and its run fails
/// where it can't find it.
async fn fetch_heads(
    daemon: &Daemon,
    project: &Project,
    place: &fetch::Place,
    token: &str,
    starting: &[(u64, String)],
) {
    if starting.is_empty() {
        return;
    }
    let env = crate::worktrees::git_env(daemon, &project.path).await;
    let mut missing = Vec::new();
    for (number, head) in starting {
        if !crate::git::has_commit(&project.path, &env, head).await {
            missing.push(*number);
        }
    }
    if let Err(e) = fetch::pulls(&project.path, &env, place, token, &missing).await {
        tracing::warn!(project = %project.id, error = %e, "pull requests' commits can't be fetched");
    }
}

impl Pulls {
    /// Who caused `on`: a pull request opened or pushed to at a commit a
    /// bot's run made was the bot's doing. A review, a merge or a close
    /// is someone's on GitHub, whose commit it was or not.
    fn by(&self, tx: &Tx<'_>, number: u64, on: PullEvent) -> Result<Option<Who>, StoreError> {
        if !matches!(on, PullEvent::Opened | PullEvent::Updated) {
            return Ok(None);
        }
        let Some(&run) = self.made.get(&number) else {
            return Ok(None);
        };
        let run = forge_store::runs::by_number(tx.conn(), run)?;
        Ok(run.and_then(|r| Slug::new(&r.bot).ok()).map(Who::Bot))
    }

    pub(super) fn is_news(&self) -> bool {
        self.news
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
                        project: Some(self.project.clone()),
                        by: self.by(tx, pull.number, on)?,
                        what: What::PullRequest {
                            number: pull.number,
                            head: seen.head.clone(),
                            on,
                        },
                    };
                    causes.push((event, Cause::pull(&self.project, &self.repo, pull, on)));
                }
            }
            now.push((pull.number, seen.clone()));
        }
        pulls::looked(tx, &repo, &self.cursor, &now)?;
        Ok(causes)
    }
}
