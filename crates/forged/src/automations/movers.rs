//! Which run caused a commit or pull-request event (ADR 13): the one whose
//! command line left the ref there, as forged recorded it; else, for a move
//! no record explains, a run of that repository with a command under way
//! once the branches were listed, or one whose moves couldn't be known.
//! Over-taking a human's move for a run's errs toward fewer automated runs.

use crate::daemon::Daemon;
use crate::git::branches::Moved;
use crate::host::FactoryHost;
use crate::worktrees;
use forge_core::Slug;
use forge_store::run_moves::{self, Looked, Mark};
use forge_store::runs::Run;
use forge_store::{StoreError, Tx};
use std::collections::HashMap;
use std::path::PathBuf;

/// One kind of look: when it began listing, and the projects it couldn't
/// list, whose moves are still to be seen.
#[derive(Debug)]
pub(super) struct Listing {
    pub(super) at_ms: i64,
    pub(super) unread: Vec<Slug>,
}

impl Listing {
    pub(super) fn at(at_ms: i64) -> Self {
        Self {
            at_ms,
            unread: Vec::new(),
        }
    }
}

/// What a look knows of the runs that may have moved refs.
#[derive(Debug, Default)]
pub(super) struct Movers {
    suspects: Vec<Suspect>,
    /// Each linked project's repository, shared by its worktrees.
    repos: HashMap<Slug, PathBuf>,
    /// The marks this look ends, by run: what they hid, it has seen.
    settling: Vec<(String, Looked)>,
}

/// A run a move no record explains may be.
#[derive(Debug)]
struct Suspect {
    run: Run,
    /// Its project's repository.
    repo: PathBuf,
    /// Unsettled; none if its command is under way.
    mark: Option<Mark>,
}

impl Movers {
    /// Read once the branches, and the pull requests if they were, are
    /// listed: `under_way`, the runs with a command under way then, and
    /// every unsettled run. The repositories are read only if `moved`, or
    /// there's a mark.
    pub(super) async fn read(
        daemon: &Daemon,
        host: &FactoryHost,
        under_way: Vec<String>,
        moved: bool,
        listings: [(Looked, Option<Listing>); 2],
    ) -> Result<Self, StoreError> {
        let (running, marks) = host
            .store
            .read(move |c| {
                let mut running = Vec::new();
                for id in &under_way {
                    running.extend(forge_store::runs::get(c, id)?);
                }
                Ok((running, run_moves::marks(c)?))
            })
            .await?;
        if !moved && marks.is_empty() {
            return Ok(Self::default());
        }
        let mut repos = HashMap::new();
        let mut unrepoed = Vec::new();
        for project in host.local.projects() {
            let env = worktrees::git_env(daemon, &project.path).await;
            match crate::git::common_dir(&project.path, &env).await {
                Some(repo) => {
                    repos.insert(project.id, repo);
                }
                None => unrepoed.push(project.id),
            }
        }
        let settling = settling(&marks, &repos, &unrepoed, &listings);
        let suspected = running
            .into_iter()
            .map(|run| (run, None))
            .chain(marks.into_iter().map(|mark| (mark.run.clone(), Some(mark))));
        let suspects = suspected
            .filter_map(|(run, mark)| {
                let project = Slug::new(run.project.as_deref()?).ok()?;
                let repo = repos.get(&project)?.clone();
                Some(Suspect { run, repo, mark })
            })
            .collect();
        Ok(Self {
            suspects,
            repos,
            settling,
        })
    }

    /// The run that moved a branch of `project` to its new commit.
    pub(super) fn of_commit(
        &self,
        tx: &Tx<'_>,
        project: &Slug,
        moved: &Moved,
    ) -> Result<Option<Run>, StoreError> {
        let name = format!("refs/heads/{}", moved.branch);
        let left = run_moves::left(tx.conn(), &name, &moved.sha)?;
        Ok(left.or_else(|| self.suspected(project, Looked::Branches)))
    }

    /// The run that moved a ref to `head`, a pull request's of `project`.
    pub(super) fn of_pull(
        &self,
        tx: &Tx<'_>,
        project: &Slug,
        head: &str,
    ) -> Result<Option<Run>, StoreError> {
        let left = run_moves::left_anywhere(tx.conn(), head)?;
        Ok(left.or_else(|| self.suspected(project, Looked::PullRequests)))
    }

    /// The deepest suspect in `project`'s repository.
    fn suspected(&self, project: &Slug, looked: Looked) -> Option<Run> {
        let repo = self.repos.get(project)?;
        self.suspects
            .iter()
            .filter(|s| s.repo == *repo && s.mark.as_ref().is_none_or(|m| m.open_for(looked)))
            .map(|s| &s.run)
            .max_by_key(|run| run.depth)
            .cloned()
    }

    /// Whether this look ends a mark: it's written even if nothing else is.
    pub(super) fn settles(&self) -> bool {
        !self.settling.is_empty()
    }

    /// End the marks this look has seen past, once what it saw is taken.
    pub(super) fn settle(&self, tx: &mut Tx<'_>) -> Result<(), StoreError> {
        for (run_id, looked) in &self.settling {
            run_moves::settle(tx, run_id, *looked)?;
        }
        Ok(())
    }
}

/// The marks a look ends, for each kind it took: those made before it
/// listed, of a repository it read all of. A look reads all a repository's
/// refs if it read any of its projects, and none of its projects failed: one
/// it doesn't watch has no moves to see. A mark of a project unlinked since
/// has nothing to explain; one of a project whose repository can't be read
/// now waits.
fn settling(
    marks: &[Mark],
    repos: &HashMap<Slug, PathBuf>,
    unrepoed: &[Slug],
    listings: &[(Looked, Option<Listing>)],
) -> Vec<(String, Looked)> {
    let mut settling = Vec::new();
    for (looked, listing) in listings {
        let Some(listing) = listing else {
            continue;
        };
        if listing.unread.iter().any(|p| unrepoed.contains(p)) {
            // It may be any repository's.
            continue;
        }
        let unread: Vec<_> = listing.unread.iter().filter_map(|p| repos.get(p)).collect();
        for mark in marks {
            if !mark.open_for(*looked) || mark.at_ms >= listing.at_ms {
                continue;
            }
            let project = mark.run.project.as_deref().and_then(|p| Slug::new(p).ok());
            let read = match project
                .as_ref()
                .map(|p| (repos.get(p), unrepoed.contains(p)))
            {
                Some((Some(repo), _)) => !unread.contains(&repo),
                Some((None, true)) => false,
                Some((None, false)) | None => true,
            };
            if read {
                settling.push((mark.run.id.clone(), *looked));
            }
        }
    }
    settling
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::authz::Authorization;
    use forge_core::run::{RunMode, WorkspaceKind};
    use forge_store::Store;
    use forge_store::run_moves::Move;
    use forge_store::runs::NewRun;

    /// A store with runs, each an id, a project and a depth.
    async fn store(
        runs: &'static [(&'static str, &'static str, i64)],
    ) -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().expect("a folder");
        let store = Store::open(&dir.path().join("forge.db")).expect("a store");
        store
            .write(0, move |tx| {
                forge_store::channels::ensure(tx, "all", "factory")?;
                forge_store::snapshots::put(tx, "snap", "{}")?;
                for (id, project, depth) in runs {
                    forge_store::runs::insert(
                        tx,
                        NewRun {
                            id,
                            bot: "developer",
                            channel: "all",
                            authorization: Authorization::YouConfirmed,
                            mode: RunMode::Interactive,
                            workspace: WorkspaceKind::None,
                            parent: None,
                            trigger_message: None,
                            config_snapshot: "snap",
                            budget_tokens: 1000,
                            project: Some(project),
                            workspace_path: None,
                            budget: None,
                            card: None,
                            automation: None,
                            at_commit: None,
                            workflow: None,
                        },
                    )?;
                    let deeper = format!("UPDATE runs SET depth = {depth} WHERE id = ?1");
                    tx.conn().execute(&deeper, [id])?;
                }
                Ok(())
            })
            .await
            .expect("written");
        (dir, store)
    }

    async fn run(store: &Store, id: &'static str) -> Run {
        let read = move |c: &forge_store::Connection| forge_store::runs::get(c, id);
        store.read(read).await.expect("read").expect("there")
    }

    fn slug(s: &str) -> Slug {
        Slug::new(s).expect("a slug")
    }

    /// `app` and `web` share a repository; `other` has its own.
    fn repos() -> HashMap<Slug, PathBuf> {
        [("app", "/r/.git"), ("web", "/r/.git"), ("other", "/o/.git")]
            .into_iter()
            .map(|(p, r)| (slug(p), PathBuf::from(r)))
            .collect()
    }

    fn main_at(sha: &str) -> Moved {
        Moved {
            branch: "main".into(),
            sha: sha.into(),
        }
    }

    /// What `movers` says moved `project`'s `main` to `sha`.
    async fn commit_by(
        store: &Store,
        movers: &std::sync::Arc<Movers>,
        project: &'static str,
        sha: &'static str,
    ) -> Option<String> {
        let movers = std::sync::Arc::clone(movers);
        let found = move |tx: &mut Tx<'_>| {
            let by = movers.of_commit(tx, &slug(project), &main_at(sha))?;
            Ok(by.map(|run| run.id))
        };
        store.write(9, found).await.expect("read").0
    }

    /// A branch a run's line left at a commit is that run's, whatever else
    /// was under way; one no record explains is the deepest under way in
    /// its repository, from any project of it; in another, no run's.
    #[tokio::test]
    async fn a_branch_is_the_runs_that_left_it_else_one_under_way() {
        let (_dir, store) = store(&[
            ("maker", "app", 0),
            ("deep", "app", 2),
            ("shallow", "web", 1),
        ])
        .await;
        let moved = [Move {
            name: "refs/heads/main".into(),
            sha: "a".into(),
        }];
        store
            .write(1, move |tx| run_moves::put(tx, "maker", &moved))
            .await
            .expect("written");
        let mut suspects = Vec::new();
        for id in ["deep", "shallow"] {
            suspects.push(Suspect {
                run: run(&store, id).await,
                repo: PathBuf::from("/r/.git"),
                mark: None,
            });
        }
        let movers = std::sync::Arc::new(Movers {
            suspects,
            repos: repos(),
            settling: Vec::new(),
        });
        let by = |project, sha| commit_by(&store, &movers, project, sha);
        assert_eq!(by("web", "a").await.as_deref(), Some("maker"));
        assert_eq!(by("web", "b").await.as_deref(), Some("deep"));
        assert_eq!(by("other", "b").await, None);
    }

    /// An unsettled run counts for the kinds of look still to take what it
    /// moved.
    #[tokio::test]
    async fn a_mark_counts_for_the_looks_still_to_take_it() {
        let (_dir, store) = store(&[("early", "app", 1), ("late", "app", 0)]).await;
        for id in ["early", "late"] {
            store
                .write(1, move |tx| run_moves::unsettle(tx, id))
                .await
                .expect("marked");
        }
        let settle = move |tx: &mut Tx<'_>| run_moves::settle(tx, "early", Looked::Branches);
        store.write(2, settle).await.expect("settled");
        let marks = store.read(run_moves::marks).await.expect("read");
        let suspects = marks
            .into_iter()
            .map(|mark| Suspect {
                run: mark.run.clone(),
                repo: PathBuf::from("/r/.git"),
                mark: Some(mark),
            })
            .collect();
        let movers = std::sync::Arc::new(Movers {
            suspects,
            repos: repos(),
            settling: Vec::new(),
        });
        assert_eq!(
            commit_by(&store, &movers, "web", "b").await.as_deref(),
            Some("late")
        );
        let head = std::sync::Arc::clone(&movers);
        let pull =
            move |tx: &mut Tx<'_>| Ok(head.of_pull(tx, &slug("web"), "b")?.map(|run| run.id));
        let by = store.write(3, pull).await.expect("read").0;
        assert_eq!(
            by.as_deref(),
            Some("early"),
            "the deepest, for pull requests"
        );
    }

    /// A look ends the marks of each kind it took that were made before it
    /// listed: of a repository it read, or one it doesn't watch, or a
    /// project unlinked since; not of one it couldn't read, nor one whose
    /// repository can't be found.
    #[tokio::test]
    async fn a_look_ends_the_marks_it_has_seen_past() {
        let runs = &[
            ("seen", "app", 0),
            ("after", "app", 0),
            ("unread", "other", 0),
            ("gone", "unlinked", 0),
            ("lost", "lost", 0),
        ];
        let (_dir, store) = store(runs).await;
        for (at, id) in [
            (1, "seen"),
            (9, "after"),
            (1, "unread"),
            (1, "gone"),
            (1, "lost"),
        ] {
            store
                .write(at, move |tx| run_moves::unsettle(tx, id))
                .await
                .expect("marked");
        }
        let marks = store.read(run_moves::marks).await.expect("read");
        let unrepoed = [slug("lost")];
        let branches = Listing {
            at_ms: 5,
            unread: vec![slug("other")],
        };
        let listings = [
            (Looked::Branches, Some(branches)),
            (Looked::PullRequests, None),
        ];
        let ended = settling(&marks, &repos(), &unrepoed, &listings);
        let ended: Vec<_> = ended
            .iter()
            .map(|(id, looked)| (id.as_str(), *looked))
            .collect();
        assert_eq!(
            ended,
            [("seen", Looked::Branches), ("gone", Looked::Branches)]
        );

        let pulls = Listing {
            at_ms: 10,
            unread: vec![slug("lost")],
        };
        let listings = [
            (Looked::Branches, None),
            (Looked::PullRequests, Some(pulls)),
        ];
        let ended = settling(&marks, &repos(), &unrepoed, &listings);
        assert_eq!(ended, [], "a project of no known repository failed");
    }
}
