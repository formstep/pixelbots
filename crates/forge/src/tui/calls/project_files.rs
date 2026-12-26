//! The calls for a project's files. Why one failed goes to their page, as
//! its answer would.

use crate::tui::app::Msg;
use crate::tui::project_files::{ProjectFilesCall, ProjectFilesMsg};
use forge::Client;
use forge_proto::{FileListParams, FileParams, method};

pub async fn make(client: &Client, factory: Option<String>, call: ProjectFilesCall) -> Msg {
    Msg::ProjectFiles(match call {
        ProjectFilesCall::List(project) => {
            let params = FileListParams {
                factory,
                project: project.clone(),
                removed: false,
            };
            let answer = client.call(method::FILE_LIST, params).await;
            let answer = answer.map_err(|e| e.to_string());
            ProjectFilesMsg::Listed { project, answer }
        }
        ProjectFilesCall::Read {
            project,
            number,
            name,
        } => {
            let params = FileParams {
                factory,
                project,
                name,
                version: None,
            };
            let answer = client.call(method::FILE_GET, params).await;
            let answer = answer.map_err(|e| e.to_string());
            ProjectFilesMsg::Read { number, answer }
        }
    })
}

/// What the app hears of a `call` that never reached forged, and why.
pub fn refused(call: &ProjectFilesCall, why: String) -> Msg {
    Msg::ProjectFiles(match call {
        ProjectFilesCall::List(project) => ProjectFilesMsg::Listed {
            project: project.clone(),
            answer: Err(why),
        },
        ProjectFilesCall::Read { number, .. } => ProjectFilesMsg::Read {
            number: *number,
            answer: Err(why),
        },
    })
}
