//! Opening something in your Mac's text editor: forged says where the
//! folders are, and the rest is `opening::mac`'s. Nothing waits for it.

use crate::tui::app::Msg;
use crate::tui::opening::{Home, Opening, mac};
use crate::tui::{Input, Session};
use anyhow::Context;
use forge::Client;
use forge_proto::{DaemonStatus, FactoryParams, ProjectInfo, method};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::mpsc;

/// Open it, and tell the app what came of it.
pub async fn perform(opening: Opening, session: Arc<Session>, tx: mpsc::UnboundedSender<Input>) {
    let answer = open(&opening, &session).await;
    let answer = answer.map_err(|e| format!("{e:#}"));
    // The TUI may have quit meanwhile; then nobody needs the answer.
    let _ = tx.send(Input::App(Msg::Opened { opening, answer }));
}

async fn open(opening: &Opening, session: &Session) -> anyhow::Result<()> {
    let file = match opening {
        Opening::Document { home, path, .. } => {
            let client = session.client();
            let client = client.context("Forge's background service isn't connected yet")?;
            let root = root(&client, session.factory(), *home).await?;
            let path = path.clone();
            tokio::task::spawn_blocking(move || mac::document(&root, &path)).await??
        }
    };
    mac::as_text(Path::new(mac::OPEN), &file).await
}

/// Where `home` is on this Mac.
async fn root(client: &Client, factory: Option<String>, home: Home) -> anyhow::Result<PathBuf> {
    let path = match home {
        Home::Factory => {
            let status: DaemonStatus = client.call(method::DAEMON_STATUS, ()).await?;
            let mut all = status.factories.into_iter();
            let this = all.find(|f| Some(&f.id) == factory.as_ref());
            this.context("Forge doesn't have this factory any more")?
                .path
        }
        Home::MainProject => {
            let params = FactoryParams { factory };
            let all: Vec<ProjectInfo> = client.call(method::PROJECT_LIST, params).await?;
            let main = all.into_iter().find(|project| project.main);
            main.and_then(|main| main.path)
                .context("the main project has no folder on this Mac")?
        }
    };
    Ok(path.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged;
    use crate::tui::projects::tests::shop;
    use serde_json::json;

    /// Where forged says that `home` is, with the main project at `path`.
    async fn found(home: Home, path: Option<&str>) -> Result<PathBuf, String> {
        let main = ProjectInfo {
            path: path.map(String::from),
            main: true,
            ..shop(&[])
        };
        let another = ProjectInfo {
            path: Some("/code/another".into()),
            main: false,
            ..shop(&[])
        };
        let (client, _forged) = fake_forged::start(move |call| {
            if call.method == method::PROJECT_LIST {
                return fake_forged::ok(call, [&another, &main]);
            }
            let factory = |id: &str| {
                json!({ "id": id, "name": id, "path": format!("/factories/{id}"),
                "state": "ok", "bots": 4 })
            };
            let status = json!({ "version": "1", "protocol": 1, "pid": 1, "started_at_ms": 0,
                "data_dir": "/d", "socket": "/s", "active_runs": 0,
                "factories": [factory("other"), factory("acme")] });
            fake_forged::ok(call, status)
        })
        .await;
        let root = root(&client, Some("acme".into()), home).await;
        root.map_err(|e| e.to_string())
    }

    #[tokio::test]
    async fn a_document_is_in_this_factory_or_in_the_main_project() {
        let factory = found(Home::Factory, None).await;
        assert_eq!(factory, Ok("/factories/acme".into()));
        let project = found(Home::MainProject, Some("/code/shop")).await;
        assert_eq!(project, Ok("/code/shop".into()));
        let unlinked = found(Home::MainProject, None).await;
        let why = "the main project has no folder on this Mac";
        assert_eq!(unlinked, Err(why.into()));
    }
}
