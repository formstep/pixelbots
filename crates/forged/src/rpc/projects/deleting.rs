//! `project.deletion` and `project.delete` (ADR 71): yours alone, at this
//! Mac. What would go is asked before you're asked whether it shall, and
//! what's in the way is looked for again as it goes.

use super::{look_again, missing};
use crate::copies;
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::rpc::{Failure, host};
use forge_core::Slug;
use forge_proto::{ProjectDeleteParams, ProjectDeletion, RpcError, code};
use forge_store::card_copies::Copy;
use forge_store::projects::deleting::{self, Contents, InTheWay};
use serde_json::json;

/// What a delete would take, or why there can be none now.
pub async fn deletion(daemon: &Daemon, p: ProjectDeleteParams) -> Result<ProjectDeletion, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let name = named(&host, &p.name)?;
    // First, as work may begin or come in while this waits for it.
    let _one_at_a_time = host.copies.lock().await;
    let goes = would_go(&host, &name).await?;
    // Only what couldn't be committed is tried again, as you may have seen to
    // it since: asking changes nothing else.
    let mut copies = copies::gone::of_project(&host, &name).await?;
    copies.retain(|copy| copy.problem.is_some());
    all_committed(daemon, &host, &name, copies).await?;
    Ok(goes)
}

/// Delete a project with all that's its. What it leaves on disk goes after
/// this has answered ([`crate::erasing`]).
pub async fn delete(daemon: &Daemon, p: ProjectDeleteParams) -> Result<ProjectDeletion, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let _one_at_a_time = host.places.lock().await;
    let name = named(&host, &p.name)?;
    // No copy is made or worked in from here on, so what's in the way is
    // asked after it.
    let _copies_stay = host.copies.lock().await;
    would_go(&host, &name).await?;
    let copies = copies::gone::of_project(&host, &name).await?;
    all_committed(daemon, &host, &name, copies).await?;
    let gone = name.clone();
    let went = host.write_projects(daemon.now_ms(), move |tx| deleting::delete(tx, &gone));
    let went = went.await?.map_err(|why| refusal(&name, why))?;
    daemon.deleted.notify_one();
    look_again(daemon, &host).await;
    Ok(info(&name, went))
}

fn named(host: &FactoryHost, name: &str) -> Result<Slug, Failure> {
    let all = host.projects();
    let project = all.get(name).ok_or_else(|| missing(name))?;
    Ok(project.name.clone())
}

async fn would_go(host: &FactoryHost, name: &Slug) -> Result<ProjectDeletion, Failure> {
    let of = name.clone();
    let read = move |c: &_| Ok((deleting::in_the_way(c, &of)?, deleting::contents(c, &of)?));
    match host.store.read(read).await? {
        (Some(why), _) => Err(refusal(name, why)),
        (None, contents) => Ok(info(name, contents)),
    }
}

/// Commits what's in `copies` of the project `name`, or says which card has
/// work that would be lost. The caller holds [`FactoryHost::copies`].
async fn all_committed(
    daemon: &Daemon,
    host: &FactoryHost,
    name: &Slug,
    copies: Vec<Copy>,
) -> Result<(), Failure> {
    match copies::gone::commit_all(daemon, host, copies).await? {
        Some(card) => Err(refusal(name, InTheWay::Uncommitted { card })),
        None => Ok(()),
    }
}

fn info(name: &Slug, contents: Contents) -> ProjectDeletion {
    let Contents { cards, open, files } = contents;
    ProjectDeletion {
        name: name.to_string(),
        cards,
        open,
        files,
    }
}

/// Why `name` stays: for the shell in words, with the command that ends what's
/// in the way, and in the error's data for an app, which has words of its own.
fn refusal(name: &Slug, why: InTheWay) -> Failure {
    let data = match why {
        InTheWay::Main => json!({ "in_the_way": "main" }),
        InTheWay::Workflow { number, .. } => json!({ "in_the_way": "workflow", "number": number }),
        InTheWay::Run { number, .. } => json!({ "in_the_way": "run", "number": number }),
        InTheWay::ComesIn { card } => json!({ "in_the_way": "comes_in", "card": card }),
        InTheWay::Asks { id } => json!({ "in_the_way": "asks", "id": id }),
        InTheWay::Uncommitted { card } => json!({ "in_the_way": "uncommitted", "card": card }),
    };
    let words = in_words(name, why);
    Failure::from(RpcError::new(code::CONFLICT, words).with_data(data))
}

fn in_words(name: &Slug, why: InTheWay) -> String {
    let why = match why {
        InTheWay::Main => {
            return format!(
                "`{name}` is the main project, which takes the work that names no other, so it \
                 can't be deleted"
            );
        }
        InTheWay::Workflow { number, status } => format!(
            "workflow run #{number} ({status}) still works in it: let it end first, or end it \
             with `pixelbots workflow cancel {number}`"
        ),
        InTheWay::Run { number, status } => format!(
            "run #{number} ({status}) still works in it: let it end first, or end it with `pixelbots \
             run cancel {number}`"
        ),
        InTheWay::ComesIn { card } => format!(
            "the work of card #{card} is coming in: let that end first, or take your yes back \
             with `pixelbots card take-back {card}`"
        ),
        InTheWay::Asks { id } => format!(
            "ask #{id} waits for your answer: give it first; `pixelbots approval show {id}` shows it"
        ),
        InTheWay::Uncommitted { card } => format!(
            "card #{card} has work that can't be committed, and it would be lost: `pixelbots card \
             show {card}` says why and where it is; commit it there first, or remove that folder"
        ),
    };
    format!("`{name}` can't be deleted yet: {why}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FACTORY, card, forged_with_factory, new_run, project};
    use forge_core::run::RunStatus;
    use forge_core::workflow::WorkflowStatus;
    use forge_store::card_copies::{self, Left, LeftOut, Making};
    use forge_store::runs::{self, NewRun};
    use std::time::Duration;

    /// What it does then may be half done, so nothing is committed for it.
    #[tokio::test]
    async fn a_run_that_began_while_a_delete_waited_is_in_the_way() {
        for deletes in [false, true] {
            let (home, daemon, host) = forged_with_factory().await;
            // Trying to commit what's in it would say that it can't be.
            let folder = home.path().join("no-repository");
            std::fs::create_dir(&folder).expect("a folder");
            let folder = folder.to_str().expect("a name").to_string();
            let made = host.write_projects(daemon.now_ms(), move |tx| {
                project(tx, "zoo")?;
                let card = card(tx)?.number;
                tx.conn()
                    .execute("UPDATE cards SET project = 'zoo' WHERE number = ?1", [card])?;
                let making = Making {
                    card,
                    repository: &folder,
                    path: &folder,
                    branch: "forge/card-1",
                    base: "aaa",
                    onto: "main",
                };
                card_copies::making(tx, making)?;
                card_copies::made(tx, card, "aaa", &LeftOut::default())?;
                let left = Left::Uncommitted("a merge isn't finished".into());
                card_copies::worked(tx, card, &left, None).map(drop)
            });
            made.await.expect("made");

            let held = host.copies.lock().await;
            let zoo = ProjectDeleteParams {
                factory: Some(FACTORY.into()),
                name: "zoo".into(),
            };
            let asked = async {
                if deletes {
                    delete(&daemon, zoo).await
                } else {
                    deletion(&daemon, zoo).await
                }
            };
            tokio::pin!(asked);
            let early = tokio::time::timeout(Duration::from_millis(200), &mut asked).await;
            assert!(early.is_err(), "it waits for the copies");
            let began = host.write(daemon.now_ms(), |tx| {
                let run = NewRun {
                    project: "zoo",
                    ..new_run("late", "developer", "zoo")
                };
                runs::insert(tx, run).map(drop)
            });
            began.await.expect("a run");
            drop(held);

            let refused = asked.await.expect_err("a run is in the way").into_rpc();
            let data = refused.data.expect("why");
            assert_eq!(data["in_the_way"], "run", "deletes: {deletes}");
        }
    }

    /// An app reads these (`RpcError.InTheWay` in `ForgeWire`).
    #[test]
    fn an_app_is_told_whats_in_the_way_in_a_shape_of_its_own() {
        let zoo = Slug::new("zoo").expect("a name");
        let told = |why| {
            let refused = refusal(&zoo, why).into_rpc();
            assert_eq!(refused.code, code::CONFLICT);
            refused.data
        };
        for (why, data) in [
            (InTheWay::Main, json!({ "in_the_way": "main" })),
            (
                InTheWay::Workflow {
                    number: 7,
                    status: WorkflowStatus::Running,
                },
                json!({ "in_the_way": "workflow", "number": 7 }),
            ),
            (
                InTheWay::Run {
                    number: 12,
                    status: RunStatus::Waiting,
                },
                json!({ "in_the_way": "run", "number": 12 }),
            ),
            (
                InTheWay::ComesIn { card: 80 },
                json!({ "in_the_way": "comes_in", "card": 80 }),
            ),
            (
                InTheWay::Asks { id: 3 },
                json!({ "in_the_way": "asks", "id": 3 }),
            ),
            (
                InTheWay::Uncommitted { card: 80 },
                json!({ "in_the_way": "uncommitted", "card": 80 }),
            ),
        ] {
            assert_eq!(told(why), Some(data));
        }
    }
}
