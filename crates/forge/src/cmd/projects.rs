//! `forge project list` and `forge project link <id> <folder>`.

use clap::Subcommand;
use forge::Client;
use forge_proto::{FactoryParams, ProjectInfo, ProjectLinkParams, method};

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
    }
    Ok(())
}

fn line(p: &ProjectInfo) -> String {
    let default = if p.default { " (default)" } else { "" };
    format!("{}{default} · {}", p.id, p.path)
}
