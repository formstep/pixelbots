//! `bot.deletion` and `bot.delete` (ADR 71): yours alone, at this Mac. As for
//! a project (`projects/deleting.rs`), what would go is asked before you're
//! asked whether it shall, and what's in the way is looked for again as it
//! goes.
//!
//! Its rows go in one transaction, in which its files are trusted no more, and
//! the files after it ([`crate::deleted_bots`]). They're left uncommitted, for
//! you to commit.

use super::factory_edit::{in_force, load, text_of};
use super::{Failure, host, loaded};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::{deleted_bots as files, git, worktrees};
use forge_core::Slug;
use forge_core::config::{Bot, Factory, NeededBy};
use forge_proto::{BotDeleteParams, BotDeletion, RpcError, code};
use forge_store::deleted_bots::{self, Contents, InTheWay};
use serde_json::json;
use std::fmt::Write;

/// Why a bot stays.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stays {
    /// The factory's files name it.
    Needed(NeededBy),
    /// All the files that need it, when more than one does.
    References(Vec<NeededBy>),
    /// Some work of it isn't over.
    Works(InTheWay),
}

/// What a delete would take, or why there can be none now.
pub async fn deletion(daemon: &Daemon, p: BotDeleteParams) -> Result<BotDeletion, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let bot = named(&loaded.factory, &p.bot)?;
    let (id, folder) = (bot.config.bot.id.clone(), bot.dir());
    not_needed(&loaded.factory, &id)?;
    let (of, its) = (id.clone(), folder.clone());
    let read = move |c: &_| {
        let why = deleted_bots::in_the_way(c, &of, &its)?;
        Ok((why, deleted_bots::contents(c, &of)?))
    };
    match host.store.read(read).await? {
        (Some(why), _) => Err(refusal(&id, &Stays::Works(why))),
        (None, contents) => Ok(info(daemon, &host, &id, folder, contents).await),
    }
}

/// Delete a bot. What the database's file and its older copies hold of its
/// memories goes after this has answered ([`crate::erasing`]).
pub async fn delete(daemon: &Daemon, p: BotDeleteParams) -> Result<BotDeletion, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let _projects_stay = host.places.lock().await;
    let _files_stay = host.factory_file.lock().await;
    let unusable = |why: &str| format!("the factory can't be used: {why}");
    // As its files are now: a routine that names it may be new.
    let loaded = load(daemon, &host, unusable).await?;
    let bot = named(&loaded.factory, &p.bot)?;
    let (id, folder, toml) = (bot.config.bot.id.clone(), bot.dir(), bot.toml_path());
    not_needed(&loaded.factory, &id)?;
    let on_disk = text_of(&host, &toml).await?;
    in_force(&host, &toml, on_disk.as_deref()).await?;
    let git = in_git(daemon, &host, &folder).await;

    let went = {
        // Or a load between the two steps would ask you about its files.
        let _no_loads = host.hold_loads().await;
        let (gone, its) = (id.clone(), folder.clone());
        let went = host.write_projects(daemon.now_ms(), move |tx| {
            deleted_bots::delete(tx, &gone, &its)
        });
        let went = went
            .await?
            .map_err(|why| refusal(&id, &Stays::Works(why)))?;
        daemon.deleted.notify_one();
        let taken = files::take_away(&host, &id, &folder).await;
        files::said_gone(&host, daemon.now_ms(), &id)
            .await
            .map_err(Failure::half_done)?;
        taken.map(|()| went)
    };
    // What stands in the way of a load now was there before, or is said with
    // the factory.
    let _ = host.reload(daemon).await;
    let went = went.map_err(|why| {
        Failure::internal(format!(
            "`{id}` is deleted, but not all of it: {why}. Forge doesn't try again"
        ))
    })?;
    Ok(said(&id, folder, &went, git))
}

fn named<'f>(factory: &'f Factory, id: &str) -> Result<&'f Bot, Failure> {
    let bot = factory.bots.get(id);
    bot.ok_or_else(|| Failure::not_found(format!("there's no bot `{id}`")))
}

fn not_needed(factory: &Factory, id: &Slug) -> Result<(), Failure> {
    let needed = factory.needs(id);
    let why = match needed.as_slice() {
        [] => return Ok(()),
        [by] => Stays::Needed(by.clone()),
        _ => Stays::References(needed),
    };
    Err(refusal(id, &why))
}

async fn in_git(daemon: &Daemon, host: &FactoryHost, folder: &str) -> git::InHistory {
    let env = worktrees::git_env(daemon, &host.path).await;
    git::in_history(&host.path, &env, folder).await
}

async fn info(
    daemon: &Daemon,
    host: &FactoryHost,
    id: &Slug,
    folder: String,
    contents: Contents,
) -> BotDeletion {
    let git = in_git(daemon, host, &folder).await;
    said(id, folder, &contents, git)
}

fn said(id: &Slug, folder: String, contents: &Contents, git: git::InHistory) -> BotDeletion {
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    BotDeletion {
        bot: id.to_string(),
        folder,
        committed: git.committed,
        uncommitted: git.uncommitted,
        memories: count(contents.memories),
        backups: contents.words,
        cards: count(contents.cards.len()),
        projects: contents.projects.iter().map(ToString::to_string).collect(),
    }
}

/// Why `id` stays: for the shell in words, with what to do about it, and in
/// the error's data for an app, which has words of its own.
fn refusal(id: &Slug, why: &Stays) -> Failure {
    let data = match why {
        Stays::References(needed) => {
            let (routines, workflows, policies) = references(needed);
            json!({ "in_the_way": "references", "references": {
                "routines": routines, "workflows": workflows, "policies": policies
            } })
        }
        Stays::Needed(NeededBy::Lead) => json!({ "in_the_way": "lead" }),
        Stays::Needed(NeededBy::Routine(name)) => {
            json!({ "in_the_way": "routine", "name": name })
        }
        Stays::Needed(NeededBy::Workflow(name)) => {
            json!({ "in_the_way": "workflow_file", "name": name })
        }
        Stays::Needed(NeededBy::Policy(name)) => json!({ "in_the_way": "policy", "name": name }),
        Stays::Works(InTheWay::Run { number, .. }) => {
            json!({ "in_the_way": "run", "number": number })
        }
        Stays::Works(InTheWay::WorkflowRun { number, .. }) => {
            json!({ "in_the_way": "workflow", "number": number })
        }
        Stays::Works(InTheWay::Asks { id }) => json!({ "in_the_way": "asks", "id": id }),
    };
    let words = format!("`{id}` can't be deleted yet: {}", in_words(id, why));
    Failure::from(RpcError::new(code::CONFLICT, words).with_data(data))
}

fn in_words(bot: &Slug, why: &Stays) -> String {
    match why {
        Stays::References(needed) => {
            let (routines, workflows, policies) = references(needed);
            let groups = [
                ("routines", routines),
                ("workflows", workflows),
                ("policies", policies),
            ];
            let mut words = "change or remove these so they no longer name it:".to_string();
            for (kind, names) in groups {
                if !names.is_empty() {
                    let names = names
                        .iter()
                        .map(|name| format!("`{name}`"))
                        .collect::<Vec<_>>();
                    let _ = write!(words, "\n{kind}: {}", names.join(", "));
                }
            }
            if needed.iter().any(|by| matches!(by, NeededBy::Policy(_))) {
                words.push_str("\nremove a policy if this leaves its `bots` empty, or it would hold for every bot");
            }
            words
        }
        Stays::Needed(NeededBy::Lead) => "it leads the factory: make another bot the lead first, \
             as `default_bot` under `[chat]` in forge.toml"
            .into(),
        Stays::Needed(NeededBy::Routine(name)) => {
            format!("the routine `{name}` names it: change or remove that first")
        }
        Stays::Needed(NeededBy::Workflow(name)) => {
            format!("the workflow `{name}` has a step for it: change or remove that first")
        }
        Stays::Needed(NeededBy::Policy(name)) => format!(
            "the policy `{name}` names it: take `{bot}` out of its `bots` first, and if it's the \
             only one there, remove the policy, which would hold for every bot without"
        ),
        Stays::Works(InTheWay::Run { number, status }) => format!(
            "its run #{number} ({status}) isn't over: let it end first, or end it with `pixelbots run \
             cancel {number}`"
        ),
        Stays::Works(InTheWay::WorkflowRun { number, status }) => format!(
            "workflow run #{number} ({status}) has a step for it: let it end first, or end it \
             with `pixelbots workflow cancel {number}`"
        ),
        Stays::Works(InTheWay::Asks { id }) => format!(
            "ask #{id} waits for your answer: give it first; `pixelbots approval show {id}` shows it"
        ),
    }
}

/// The three groups in the same order for both clients. A lead refusal is
/// separate; it has no file names to list.
fn references(needed: &[NeededBy]) -> (Vec<&str>, Vec<&str>, Vec<&str>) {
    let (mut routines, mut workflows, mut policies) = (Vec::new(), Vec::new(), Vec::new());
    for by in needed {
        match by {
            NeededBy::Routine(name) => routines.push(name.as_str()),
            NeededBy::Workflow(name) => workflows.push(name.as_str()),
            NeededBy::Policy(name) => policies.push(name.as_str()),
            NeededBy::Lead => {}
        }
    }
    (routines, workflows, policies)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::run::RunStatus;
    use forge_core::workflow::WorkflowStatus;

    /// A caller can retain yesterday's Loaded while a deletion and its reload
    /// finish. Its planned start must still be refused at the store boundary.
    #[tokio::test]
    async fn a_planned_start_stays_refused_after_deletion_and_reload() {
        use crate::runs::{Planned, Start};
        use forge_core::authz::Authorization;
        use forge_core::run::RunMode;
        use forge_store::{StoreError, runs};

        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        let planned = Planned::new(
            &daemon,
            &host,
            Start {
                bot: "developer",
                mode: RunMode::Interactive,
                channel: "all",
                message: "before-delete",
                authorization: Authorization::YouConfirmed,
                approved: None,
            },
        )
        .expect("planned before deletion");
        delete(
            &daemon,
            BotDeleteParams {
                factory: Some(host.id.clone()),
                bot: "developer".into(),
            },
        )
        .await
        .expect("deleted and reloaded");
        host.loaded()
            .unwrap()
            .bot("developer")
            .expect_err("the reloaded factory has no developer");
        assert!(
            host.store
                .read(deleted_bots::leaving)
                .await
                .unwrap()
                .is_empty()
        );
        let started = host.write(10, move |tx| planned.start_in(tx, None)).await;
        assert!(matches!(started, Err(StoreError::Conflict(why)) if why.contains("deleted")));
        assert!(
            host.store
                .read(|c| runs::list(c, 10))
                .await
                .unwrap()
                .is_empty()
        );
    }

    /// An app reads these (`RpcError.InTheWay` in `ForgeWire`).
    #[test]
    fn an_app_is_told_why_a_bot_stays_in_a_shape_of_its_own() {
        let slug = |name| Slug::new(name).expect(name);
        let run = InTheWay::Run {
            number: 12,
            status: RunStatus::Waiting,
        };
        let workflow = InTheWay::WorkflowRun {
            number: 7,
            status: WorkflowStatus::Paused,
        };
        for (why, data) in [
            (
                Stays::Needed(NeededBy::Lead),
                json!({ "in_the_way": "lead" }),
            ),
            (
                Stays::Needed(NeededBy::Routine(slug("nightly"))),
                json!({ "in_the_way": "routine", "name": "nightly" }),
            ),
            (
                Stays::Needed(NeededBy::Workflow(slug("build"))),
                json!({ "in_the_way": "workflow_file", "name": "build" }),
            ),
            (
                Stays::Needed(NeededBy::Policy("caps".into())),
                json!({ "in_the_way": "policy", "name": "caps" }),
            ),
            (
                Stays::Works(run),
                json!({ "in_the_way": "run", "number": 12 }),
            ),
            (
                Stays::Works(workflow),
                json!({ "in_the_way": "workflow", "number": 7 }),
            ),
            (
                Stays::Works(InTheWay::Asks { id: 3 }),
                json!({ "in_the_way": "asks", "id": 3 }),
            ),
        ] {
            let refused = refusal(&slug("qa"), &why).into_rpc();
            assert_eq!(refused.code, code::CONFLICT);
            assert!(refused.message.starts_with("`qa` can't be deleted yet: "));
            assert_eq!(refused.data, Some(data));
        }
    }
}
