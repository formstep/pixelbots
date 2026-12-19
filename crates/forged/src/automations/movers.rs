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

/// What a look knows of the runs that may have moved refs.
#[derive(Debug, Default)]
pub(super) struct Movers {
    suspects: Vec<Suspect>,
    /// Each linked project's repository, shared by its worktrees.
    repos: HashMap<Slug, PathBuf>,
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
    /// Read once the branches are listed: `under_way`, the runs with a
    /// command under way then, and every unsettled run. The repositories
    /// are read only if `moved`, or there's a mark to settle.
    pub(super) async fn read(
        daemon: &Daemon,
        host: &FactoryHost,
        under_way: Vec<String>,
        moved: bool,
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
        for project in host.local.projects() {
            let env = worktrees::git_env(daemon, &project.path).await;
            if let Some(repo) = crate::git::common_dir(&project.path, &env).await {
                repos.insert(project.id, repo);
            }
        }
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
        Ok(Self { suspects, repos })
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

    /// A look of this kind at `project` read it at `listed_at_ms`: what the
    /// runs of its repository marked before then moved, it took.
    pub(super) fn settle(
        &self,
        tx: &mut Tx<'_>,
        project: &Slug,
        listed_at_ms: i64,
        looked: Looked,
    ) -> Result<(), StoreError> {
        let Some(repo) = self.repos.get(project) else {
            return Ok(());
        };
        for suspect in &self.suspects {
            let Some(mark) = &suspect.mark else {
                continue;
            };
            if suspect.repo == *repo && mark.open_for(looked) && mark.at_ms < listed_at_ms {
                run_moves::settle(tx, &suspect.run.id, looked)?;
            }
        }
        Ok(())
    }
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
        });
        let by = |project, sha| commit_by(&store, &movers, project, sha);
        assert_eq!(by("web", "a").await.as_deref(), Some("maker"));
        assert_eq!(by("web", "b").await.as_deref(), Some("deep"));
        assert_eq!(by("other", "b").await, None);
    }

    /// An unsettled run counts for the kind of look still to take what it
    /// moved; a look settles the marks of its repository made before it
    /// listed, and no others.
    #[tokio::test]
    async fn a_mark_counts_until_a_look_of_its_kind_settles_it() {
        let (_dir, store) = store(&[
            ("early", "app", 1),
            ("late", "app", 0),
            ("away", "other", 0),
        ])
        .await;
        for (at, id) in [(1, "early"), (2, "away"), (10, "late")] {
            store
                .write(at, move |tx| run_moves::unsettle(tx, id))
                .await
                .expect("marked");
        }
        let suspects_of = |marks: Vec<Mark>| {
            let repos = repos();
            marks
                .into_iter()
                .map(|mark| Suspect {
                    run: mark.run.clone(),
                    repo: repos[&slug(mark.run.project.as_deref().expect("one"))].clone(),
                    mark: Some(mark),
                })
                .collect()
        };
        let marks = store.read(run_moves::marks).await.expect("read");
        let movers = std::sync::Arc::new(Movers {
            suspects: suspects_of(marks),
            repos: repos(),
        });
        assert_eq!(
            commit_by(&store, &movers, "web", "b").await.as_deref(),
            Some("early")
        );
        // A look at `web`'s branches listed at 5.
        let settling = std::sync::Arc::clone(&movers);
        let settle = move |tx: &mut Tx<'_>| settling.settle(tx, &slug("web"), 5, Looked::Branches);
        store.write(11, settle).await.expect("settled");
        let marks = store.read(run_moves::marks).await.expect("read");
        let open = |looked| {
            let open = marks.iter().filter(|m| m.open_for(looked));
            open.map(|m| m.run.id.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(open(Looked::Branches), ["away", "late"]);
        assert_eq!(open(Looked::PullRequests), ["early", "away", "late"]);
        let movers = std::sync::Arc::new(Movers {
            suspects: suspects_of(marks.clone()),
            repos: repos(),
        });
        assert_eq!(
            commit_by(&store, &movers, "app", "b").await.as_deref(),
            Some("late")
        );
        let head = std::sync::Arc::clone(&movers);
        let pull =
            move |tx: &mut Tx<'_>| Ok(head.of_pull(tx, &slug("app"), "b")?.map(|run| run.id));
        let by = store.write(12, pull).await.expect("read").0;
        assert_eq!(
            by.as_deref(),
            Some("early"),
            "the deepest, for pull requests"
        );
    }
}
