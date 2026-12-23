//! `forge project list`, `forge project link <id> <folder>`, `forge project
//! default <id>` and `forge project unlink <id>`.

use clap::Subcommand;
use forge::Client;
use forge::text::clean;
use forge_proto::{
    FactoryParams, ProjectDefaultParams, ProjectInfo, ProjectLinkParams, ProjectUnlinkParams,
    method,
};
use serde::Serialize;

#[derive(Subcommand)]
pub enum ProjectCommand {
    /// List the factory's projects and their folders on this Mac.
    List,
    /// Say where a project's checkout is on this Mac; bots work there.
    Link {
        /// A short name for the project, like `shop`.
        project: String,
        /// The folder with the project's code (`.` for this one). Not the
        /// factory's folder: bots never change files there.
        folder: String,
    },
    /// Make a linked project the default on this Mac: the board shows its
    /// cards, and new work that names no project goes to it. Runs already
    /// started and cards already made keep their project.
    Default {
        /// The project, by the name you linked it under.
        project: String,
    },
    /// Forget where a project is on this Mac: its board is no longer shown,
    /// and bots no longer work there. Its folder, cards and runs stay, and
    /// linking it again brings the board back.
    Unlink {
        /// The project, by the name you linked it under.
        project: String,
    },
}

pub async fn project(
    client: &Client,
    factory: Option<String>,
    command: ProjectCommand,
) -> anyhow::Result<()> {
    match command {
        ProjectCommand::List => {
            let projects: Vec<ProjectInfo> = client
                .call(method::PROJECT_LIST, FactoryParams { factory })
                .await?;
            if projects.is_empty() {
                println!("no projects yet; link one with `forge project link <id> <folder>`");
            }
            for p in projects {
                println!("{}", line(&p));
            }
        }
        ProjectCommand::Link { project, folder } => {
            let path = std::path::absolute(&folder)?;
            let p: ProjectInfo = client
                .call(
                    method::PROJECT_LINK,
                    ProjectLinkParams {
                        factory,
                        project,
                        path: path.display().to_string(),
                    },
                )
                .await?;
            println!("✓ {}", line(&p));
        }
        ProjectCommand::Default { project } => {
            let p = make_default(client, factory, project).await?;
            println!("✓ {}", line(&p));
        }
        ProjectCommand::Unlink { project } => {
            let p = unlink(client, factory, project).await?;
            println!("✓ {}", unlinked(&p));
        }
    }
    Ok(())
}

/// Make `project` the default on this Mac, as Settings does too.
pub async fn make_default(
    client: &Client,
    factory: Option<String>,
    project: String,
) -> anyhow::Result<ProjectInfo> {
    let params = ProjectDefaultParams { factory, project };
    let method = method::PROJECT_DEFAULT;
    changed(client, method, params, "change the default project").await
}

/// Forget where `project` is on this Mac.
async fn unlink(
    client: &Client,
    factory: Option<String>,
    project: String,
) -> anyhow::Result<ProjectInfo> {
    let params = ProjectUnlinkParams { factory, project };
    changed(client, method::PROJECT_UNLINK, params, "unlink a project").await
}

/// What a request that came after the first forged answers. One from before
/// it `can`not, and runs on until it's restarted with the forge installed:
/// it's said to be one, with how to replace it.
async fn changed(
    client: &Client,
    method: &str,
    params: impl Serialize,
    can: &str,
) -> anyhow::Result<ProjectInfo> {
    match client.call(method, params).await {
        Err(forge::ClientError::Rpc(e)) if e.code == forge_proto::code::METHOD_NOT_FOUND => {
            anyhow::bail!("this forged can't {can} yet; restart it with `forge daemon restart`")
        }
        reply => Ok(reply?),
    }
}

fn line(p: &ProjectInfo) -> String {
    let default = if p.default { " (default)" } else { "" };
    format!("{}{default} · {}", clean(&p.id), clean(&p.path))
}

/// What unlinking `p` came to, and what it left.
fn unlinked(p: &ProjectInfo) -> String {
    format!(
        "{} is unlinked; its cards, its runs and {} stay, but not a connection to GitHub",
        clean(&p.id),
        clean(&p.path)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged;
    use forge_proto::{Response, RpcError, code, encode};
    use serde_json::json;

    #[tokio::test]
    async fn the_default_is_asked_for_by_name_and_said_once_made() {
        let (client, forged) = fake_forged::start(|call| {
            let made = json!({ "id": "docs", "path": "/code/docs", "default": true });
            fake_forged::ok(call, made)
        })
        .await;
        let made = make_default(&client, Some("acme".into()), "docs".into())
            .await
            .unwrap();
        assert_eq!(line(&made), "docs (default) · /code/docs");
        drop(client);
        let asked = forged.calls().await.pop().expect("a call");
        assert_eq!(asked.method, method::PROJECT_DEFAULT);
        assert_eq!(
            serde_json::to_value(asked.params).unwrap(),
            json!({ "factory": "acme", "project": "docs" })
        );
    }

    #[tokio::test]
    async fn a_project_is_unlinked_by_name_and_what_stays_is_said() {
        let (client, forged) = fake_forged::start(|call| {
            let was = json!({ "id": "docs", "path": "/code/docs", "default": false });
            fake_forged::ok(call, was)
        })
        .await;
        let was = unlink(&client, Some("acme".into()), "docs".into())
            .await
            .unwrap();
        assert_eq!(
            unlinked(&was),
            "docs is unlinked; its cards, its runs and /code/docs stay, but not a connection to \
             GitHub"
        );
        drop(client);
        let asked = forged.calls().await.pop().expect("a call");
        assert_eq!(asked.method, method::PROJECT_UNLINK);
        assert_eq!(
            serde_json::to_value(asked.params).unwrap(),
            json!({ "factory": "acme", "project": "docs" })
        );
    }

    /// A folder's name may hold anything.
    #[test]
    fn a_project_is_printed_without_escapes() {
        let p = ProjectInfo {
            id: "docs\u{1b}[2J".into(),
            path: "/code/do\u{1b}]0;pwned\u{7}cs".into(),
            default: true,
        };
        assert_eq!(line(&p), "docs (default) · /code/docs");
        assert_eq!(
            unlinked(&p),
            "docs is unlinked; its cards, its runs and /code/docs stay, but not a connection to \
             GitHub"
        );
    }

    #[tokio::test]
    async fn an_older_forged_is_said_to_be_one_and_a_refusal_is_said_as_it_is() {
        let refusal = "no project `docs` is linked on this Mac";
        let older = |cant: &str| {
            format!("this forged can't {cant} yet; restart it with `forge daemon restart`")
        };
        for (refused_as, default_said, unlink_said) in [
            (
                code::METHOD_NOT_FOUND,
                older("change the default project"),
                older("unlink a project"),
            ),
            (code::NOT_FOUND, refusal.into(), refusal.into()),
        ] {
            let (client, _forged) = fake_forged::start(move |call| {
                encode(&Response::err(
                    Some(call.id),
                    RpcError::new(refused_as, refusal),
                ))
            })
            .await;
            let refused = make_default(&client, None, "docs".into()).await;
            assert_eq!(refused.unwrap_err().to_string(), default_said);
            let refused = unlink(&client, None, "docs".into()).await;
            assert_eq!(refused.unwrap_err().to_string(), unlink_said);
        }
    }
}
