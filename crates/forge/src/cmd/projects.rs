//! `forge project list`, `forge project link <id> <folder>` and `forge
//! project default <id>`.

use clap::Subcommand;
use forge::Client;
use forge::text::clean;
use forge_proto::{FactoryParams, ProjectDefaultParams, ProjectInfo, ProjectLinkParams, method};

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
    }
    Ok(())
}

/// Make `project` the default on this Mac, as Settings does too. A forged
/// from before it could is said to be one, with how to replace it.
pub async fn make_default(
    client: &Client,
    factory: Option<String>,
    project: String,
) -> anyhow::Result<ProjectInfo> {
    let params = ProjectDefaultParams { factory, project };
    match client.call(method::PROJECT_DEFAULT, params).await {
        Err(forge::ClientError::Rpc(e)) if e.code == forge_proto::code::METHOD_NOT_FOUND => {
            anyhow::bail!(OLDER_FORGED)
        }
        reply => Ok(reply?),
    }
}

/// What a forged from before the default could be changed is said to have
/// answered: it runs on until it's restarted with the forge installed.
const OLDER_FORGED: &str =
    "this forged can't change the default project yet; restart it with `forge daemon restart`";

fn line(p: &ProjectInfo) -> String {
    let default = if p.default { " (default)" } else { "" };
    format!("{}{default} · {}", clean(&p.id), clean(&p.path))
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

    /// A folder's name may hold anything.
    #[test]
    fn a_project_is_printed_without_escapes() {
        let p = ProjectInfo {
            id: "docs\u{1b}[2J".into(),
            path: "/code/do\u{1b}]0;pwned\u{7}cs".into(),
            default: true,
        };
        assert_eq!(line(&p), "docs (default) · /code/docs");
    }

    #[tokio::test]
    async fn an_older_forged_is_said_to_be_one_and_a_refusal_is_said_as_it_is() {
        for (refused_as, message, said) in [
            (
                code::METHOD_NOT_FOUND,
                "there's no method `project.default`",
                OLDER_FORGED,
            ),
            (
                code::NOT_FOUND,
                "no project `docs` is linked on this Mac",
                "no project `docs` is linked on this Mac",
            ),
        ] {
            let (client, _forged) = fake_forged::start(move |call| {
                encode(&Response::err(
                    Some(call.id),
                    RpcError::new(refused_as, message),
                ))
            })
            .await;
            let refused = make_default(&client, None, "docs".into()).await;
            assert_eq!(refused.unwrap_err().to_string(), said);
        }
    }
}
