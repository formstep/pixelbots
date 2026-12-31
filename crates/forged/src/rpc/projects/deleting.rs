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
use forge_store::projects::deleting::{self, Contents, InTheWay};
use serde_json::json;

/// What a delete would take, or why there can be none now.
pub async fn deletion(daemon: &Daemon, p: ProjectDeleteParams) -> Result<ProjectDeletion, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let name = named(&host, &p.name)?;
    would_go(&host, &name).await
}

/// Delete a project with all that's its. What it leaves on disk goes after
/// this has answered ([`crate::erasing`]).
pub async fn delete(daemon: &Daemon, p: ProjectDeleteParams) -> Result<ProjectDeletion, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let _one_at_a_time = host.places.lock().await;
    let name = named(&host, &p.name)?;
    would_go(&host, &name).await?;
    // No copy is made or worked in from here on.
    let _copies_stay = host.copies.lock().await;
    copies::gone::commit_all_in(daemon, &host, &name).await?;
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
             with `forge workflow cancel {number}`"
        ),
        InTheWay::Run { number, status } => format!(
            "run #{number} ({status}) still works in it: let it end first, or end it with `forge \
             run cancel {number}`"
        ),
        InTheWay::ComesIn { card } => format!(
            "the work of card #{card} is coming in: let that end first, or take your yes back \
             with `forge card take-back {card}`"
        ),
        InTheWay::Asks { id } => format!(
            "ask #{id} waits for your answer: give it first; `forge approval show {id}` shows it"
        ),
    };
    format!("`{name}` can't be deleted yet: {why}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::run::RunStatus;
    use forge_core::workflow::WorkflowStatus;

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
        ] {
            assert_eq!(told(why), Some(data));
        }
    }
}
